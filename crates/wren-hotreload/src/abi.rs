use serde::{Deserialize, Serialize};
use wren_sim::{InputFrame, WorldSnapshot, WrenWorld};

pub const WREN_PLUGIN_API_VERSION: u32 = 1;

#[derive(Serialize)]
pub struct PluginStepInput<'a> {
    pub snapshot: &'a WorldSnapshot,
    pub input: Option<&'a InputFrame>,
}

#[derive(Serialize, Deserialize)]
pub struct PluginStepInputOwned {
    pub snapshot: WorldSnapshot,
    pub input: Option<InputFrame>,
}

/// Executes a pure-Rust game step function over serialized `WorldSnapshot` bytes across the C ABI.
/// Used internally by `export_game_plugin!`.
///
/// # Safety
/// `snapshot_ptr` must be valid for `snapshot_len` bytes, and `out_ptr`/`out_len` must be non-null writable pointers.
pub unsafe fn abi_dispatch_step(
    step_fn: fn(&mut WrenWorld, Option<&InputFrame>),
    payload_ptr: *const u8,
    payload_len: usize,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    if payload_ptr.is_null() || out_ptr.is_null() || out_len.is_null() {
        return -1;
    }

    let bytes = unsafe { std::slice::from_raw_parts(payload_ptr, payload_len) };
    let Ok(payload) = serde_json::from_slice::<PluginStepInputOwned>(bytes) else {
        return -2;
    };

    let mut world = WrenWorld::new(payload.snapshot.rng.seed, payload.snapshot.dt);
    if world.restore(&payload.snapshot).is_err() {
        return -3;
    }

    let input_ref = payload.input.as_ref();
    world.step_with_rule(input_ref, step_fn);

    let Ok(out_bytes) = serde_json::to_vec(&world.snapshot()) else {
        return -4;
    };

    let boxed = out_bytes.into_boxed_slice();
    let len = boxed.len();
    let raw = Box::into_raw(boxed) as *mut u8;
    unsafe {
        *out_ptr = raw;
        *out_len = len;
    }
    0
}

/// Frees a byte buffer previously allocated by `abi_dispatch_step`.
///
/// # Safety
/// `ptr` and `len` must match the slice returned by `abi_dispatch_step`.
pub unsafe fn abi_free_buffer(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        let slice_ptr = std::ptr::slice_from_raw_parts_mut(ptr, len);
        unsafe {
            drop(Box::from_raw(slice_ptr));
        }
    }
}

/// Exports a pure-Rust gameplay tick function `fn(&mut WrenWorld, Option<&InputFrame>)` as a `cdylib` plugin.
#[macro_export]
macro_rules! export_game_plugin {
    ($step_fn:path) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn wren_plugin_api_version() -> u32 {
            $crate::WREN_PLUGIN_API_VERSION
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn wren_plugin_step(
            payload_ptr: *const u8,
            payload_len: usize,
            out_ptr: *mut *mut u8,
            out_len: *mut usize,
        ) -> i32 {
            unsafe {
                $crate::abi_dispatch_step($step_fn, payload_ptr, payload_len, out_ptr, out_len)
            }
        }

        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn wren_plugin_free(ptr: *mut u8, len: usize) {
            unsafe { $crate::abi_free_buffer(ptr, len) }
        }
    };
}
