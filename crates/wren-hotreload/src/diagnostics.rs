use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

/// Structured Rust compiler diagnostic extracted from `cargo build --message-format=json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompilerDiagnostic {
    pub level: String,
    pub code: Option<String>,
    pub message: String,
    pub file: Option<String>,
    pub line_start: Option<u32>,
    pub line_end: Option<u32>,
    pub column_start: Option<u32>,
    pub suggested_replacement: Option<String>,
    pub rendered: Option<String>,
}

/// Result of compiling a gameplay `cdylib` crate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BuildReport {
    pub success: bool,
    pub artifact_path: Option<PathBuf>,
    pub diagnostics: Vec<CompilerDiagnostic>,
    pub duration_ms: u64,
    pub stderr_tail: String,
}

/// Builds a `cdylib` crate via `cargo build --message-format=json` and returns structured errors/artifacts.
pub fn build_cdylib(
    manifest_path: &Path,
    package: Option<&str>,
    target_dir: Option<&Path>,
) -> Result<BuildReport, std::io::Error> {
    let start = Instant::now();
    let mut cmd = Command::new("cargo");
    cmd.arg("build")
        .arg("--manifest-path")
        .arg(manifest_path)
        .arg("--message-format=json");

    if let Some(pkg) = package {
        cmd.arg("-p").arg(pkg);
    }
    if let Some(td) = target_dir {
        cmd.env("CARGO_TARGET_DIR", td);
    }

    let output = cmd.output()?;
    let duration_ms = start.elapsed().as_millis() as u64;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);

    let mut report = parse_cargo_json_messages(&stdout);
    report.success = output.status.success() && report.artifact_path.is_some();
    report.duration_ms = duration_ms;
    report.stderr_tail = stderr
        .lines()
        .rev()
        .take(20)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");

    Ok(report)
}

pub fn parse_cargo_json_messages(stdout: &str) -> BuildReport {
    let mut diagnostics = Vec::new();
    let mut artifact_path: Option<PathBuf> = None;

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let reason = val.get("reason").and_then(Value::as_str).unwrap_or("");
        match reason {
            "compiler-message" => {
                if let Some(msg) = val.get("message") {
                    let level = msg
                        .get("level")
                        .and_then(Value::as_str)
                        .unwrap_or("note")
                        .to_string();
                    if level == "error" || level == "warning" {
                        let code = msg
                            .get("code")
                            .and_then(|c| c.get("code"))
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        let text = msg
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let rendered = msg
                            .get("rendered")
                            .and_then(Value::as_str)
                            .map(str::to_string);

                        let primary_span = msg
                            .get("spans")
                            .and_then(Value::as_array)
                            .and_then(|spans| {
                                spans
                                    .iter()
                                    .find(|s| {
                                        s.get("is_primary")
                                            .and_then(Value::as_bool)
                                            .unwrap_or(false)
                                    })
                                    .or_else(|| spans.first())
                            });

                        let file = primary_span
                            .and_then(|s| s.get("file_name"))
                            .and_then(Value::as_str)
                            .map(str::to_string);
                        let line_start = primary_span
                            .and_then(|s| s.get("line_start"))
                            .and_then(Value::as_u64)
                            .map(|n| n as u32);
                        let line_end = primary_span
                            .and_then(|s| s.get("line_end"))
                            .and_then(Value::as_u64)
                            .map(|n| n as u32);
                        let column_start = primary_span
                            .and_then(|s| s.get("column_start"))
                            .and_then(Value::as_u64)
                            .map(|n| n as u32);
                        let suggested_replacement = primary_span
                            .and_then(|s| s.get("suggested_replacement"))
                            .and_then(Value::as_str)
                            .map(str::to_string);

                        diagnostics.push(CompilerDiagnostic {
                            level,
                            code,
                            message: text,
                            file,
                            line_start,
                            line_end,
                            column_start,
                            suggested_replacement,
                            rendered,
                        });
                    }
                }
            }
            "compiler-artifact" => {
                let is_cdylib = val
                    .get("target")
                    .and_then(|t| t.get("kind"))
                    .and_then(Value::as_array)
                    .map(|kinds| {
                        kinds
                            .iter()
                            .any(|k| k.as_str() == Some("cdylib"))
                    })
                    .unwrap_or(false);

                if is_cdylib
                    && let Some(files) = val.get("filenames").and_then(Value::as_array)
                {
                    for f in files {
                        if let Some(p) = f.as_str()
                            && (p.ends_with(".so") || p.ends_with(".dylib") || p.ends_with(".dll"))
                        {
                            artifact_path = Some(PathBuf::from(p));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    BuildReport {
        success: artifact_path.is_some(),
        artifact_path,
        diagnostics,
        duration_ms: 0,
        stderr_tail: String::new(),
    }
}
