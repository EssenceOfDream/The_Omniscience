use serde_json::Value;
use windows::Win32::Foundation::HWND;

use super::dispatch_sync::dispatch_sync;

pub(in crate::node) async fn dispatch(
    method: &str,
    payload: &Value,
    owner: usize,
) -> Result<Option<Value>, String> {
    if !matches!(
        method,
        "copy-files" | "cut-files" | "paste-files" | "get-cut-paths" | "clear-cut"
    ) {
        return Ok(None);
    }

    let method = method.to_string();
    let payload = payload.clone();
    tauri::async_runtime::spawn_blocking(move || {
        dispatch_sync(&method, &payload, HWND(owner as *mut std::ffi::c_void))
    })
    .await
    .map_err(|error| format!("Windows file clipboard task failed: {error}"))?
    .map(Some)
}
