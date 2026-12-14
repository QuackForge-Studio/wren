use crate::abi::{PluginStepInput, WREN_PLUGIN_API_VERSION};
use crate::diagnostics::{BuildReport, CompilerDiagnostic, build_cdylib};
use libloading::{Library, Symbol};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use thiserror::Error;
use wren_sim::{InputFrame, WorldSnapshot, WrenWorld};

type FnApiVersion = unsafe extern "C" fn() -> u32;
type FnStep = unsafe extern "C" fn(*const u8, usize, *mut *mut u8, *mut usize) -> i32;
type FnFree = unsafe extern "C" fn(*mut u8, usize);

#[derive(Debug, Error)]
pub enum HotReloadError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("failed to load shared library: {0}")]
    Load(#[from] libloading::Error),
    #[error("plugin API version mismatch: expected {expected}, found {found}")]
    AbiMismatch { expected: u32, found: u32 },
    #[error("no plugin loaded")]
    NoPluginLoaded,
    #[error("plugin step failed with code {0}")]
    PluginStepFailed(i32),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
    #[error("world restore failed: {0}")]
    Sim(#[from] wren_sim::SimError),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReloadResult {
    pub reloaded: bool,
    pub generation: u64,
    pub loaded_path: Option<PathBuf>,
    pub build: BuildReport,
    pub errors: Vec<CompilerDiagnostic>,
}

struct LoadedPlugin {
    _library: Library,
    copied_path: PathBuf,
    step_fn: FnStep,
    free_fn: FnFree,
}

/// Manages building, temp-copying (to bypass Linux `dlopen` path caching), and hot-reloading a gameplay `cdylib`.
pub struct HotReloadHost {
    manifest_path: PathBuf,
    package: Option<String>,
    target_dir: Option<PathBuf>,
    temp_dir: TempDir,
    generation: u64,
    active: Option<LoadedPlugin>,
}

impl HotReloadHost {
    pub fn new(manifest_path: impl Into<PathBuf>, package: Option<String>) -> Result<Self, HotReloadError> {
        Ok(Self {
            manifest_path: manifest_path.into(),
            package,
            target_dir: None,
            temp_dir: TempDir::new()?,
            generation: 0,
            active: None,
        })
    }

    pub fn with_target_dir(mut self, target_dir: impl Into<PathBuf>) -> Self {
        self.target_dir = Some(target_dir.into());
        self
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn is_loaded(&self) -> bool {
        self.active.is_some()
    }

    pub fn loaded_path(&self) -> Option<&Path> {
        self.active.as_ref().map(|p| p.copied_path.as_path())
    }

    /// Loads an already-compiled `.so`/`.dylib`/`.dll` by copying it to a unique generation path first.
    pub fn load_artifact(&mut self, artifact: &Path) -> Result<PathBuf, HotReloadError> {
        self.generation += 1;
        let ext = artifact
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("so");
        let stem = artifact
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("wren_game");
        let unique_name = format!("{stem}_gen{}_{}.{ext}", self.generation, std::process::id());
        let temp_path = self.temp_dir.path().join(unique_name);
        fs::copy(artifact, &temp_path)?;

        let loaded = unsafe {
            let lib = Library::new(&temp_path)?;
            let api_ver_sym: Symbol<'_, FnApiVersion> = lib.get(b"wren_plugin_api_version")?;
            let found = api_ver_sym();
            if found != WREN_PLUGIN_API_VERSION {
                return Err(HotReloadError::AbiMismatch {
                    expected: WREN_PLUGIN_API_VERSION,
                    found,
                });
            }
            let step_sym: Symbol<'_, FnStep> = lib.get(b"wren_plugin_step")?;
            let free_sym: Symbol<'_, FnFree> = lib.get(b"wren_plugin_free")?;
            let step_fn: FnStep = *step_sym;
            let free_fn: FnFree = *free_sym;
            LoadedPlugin {
                _library: lib,
                copied_path: temp_path.clone(),
                step_fn,
                free_fn,
            }
        };

        self.active = Some(loaded);
        Ok(temp_path)
    }

    /// Compiles the gameplay crate and hot-reloads on success. On compile failure, keeps the previous plugin active!
    pub fn build_and_reload(&mut self) -> Result<ReloadResult, HotReloadError> {
        let build = build_cdylib(
            &self.manifest_path,
            self.package.as_deref(),
            self.target_dir.as_deref(),
        )?;

        let errors: Vec<CompilerDiagnostic> = build
            .diagnostics
            .iter()
            .filter(|d| d.level == "error")
            .cloned()
            .collect();

        if !build.success {
            return Ok(ReloadResult {
                reloaded: false,
                generation: self.generation,
                loaded_path: self.loaded_path().map(Path::to_path_buf),
                build,
                errors,
            });
        }

        let artifact = build
            .artifact_path
            .clone()
            .ok_or(HotReloadError::NoPluginLoaded)?;
        let loaded_path = self.load_artifact(&artifact)?;

        Ok(ReloadResult {
            reloaded: true,
            generation: self.generation,
            loaded_path: Some(loaded_path),
            build,
            errors,
        })
    }

    /// Executes 1 deterministic tick inside the loaded `cdylib` using Snapshot-on-Reload serialization.
    pub fn step_world(
        &self,
        world: &mut WrenWorld,
        input: Option<&InputFrame>,
    ) -> Result<(), HotReloadError> {
        let plugin = self.active.as_ref().ok_or(HotReloadError::NoPluginLoaded)?;
        let snapshot = world.snapshot();
        let payload = PluginStepInput {
            snapshot: &snapshot,
            input,
        };
        let bytes = serde_json::to_vec(&payload)?;

        let mut out_ptr: *mut u8 = std::ptr::null_mut();
        let mut out_len: usize = 0;

        let rc = unsafe { (plugin.step_fn)(bytes.as_ptr(), bytes.len(), &mut out_ptr, &mut out_len) };
        if rc != 0 {
            return Err(HotReloadError::PluginStepFailed(rc));
        }

        let out_slice = unsafe { std::slice::from_raw_parts(out_ptr, out_len) };
        let parsed = serde_json::from_slice::<WorldSnapshot>(out_slice);
        unsafe { (plugin.free_fn)(out_ptr, out_len) };

        let next_snapshot = parsed?;
        world.restore(&next_snapshot)?;
        Ok(())
    }
}
