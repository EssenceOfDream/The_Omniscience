mod validate;

use serde_json::Value;
#[cfg(target_os = "windows")]
use serde_json::json;

#[cfg(target_os = "windows")]
use super::{is_native_window_listed, program_window_drag};

#[tauri::command]
pub(crate) fn prepare_native_window_drag(
    id: String,
    mode: String,
    direction: Option<String>,
) -> Result<Value, String> {
    #[cfg(target_os = "windows")]
    {
        let hwnd = validate::validate(&id, &mode, direction.as_deref())?;
        if !is_native_window_listed(hwnd as isize, false) {
            return Ok(json!({
                "ok": false,
                "abort": true,
                "abortReason": "window-not-listed"
            }));
        }

        return program_window_drag::prepare(None, hwnd, &mode, direction.as_deref().unwrap_or(""));
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (id, mode, direction);
        Err("Native window dragging is only supported on Windows".to_string())
    }
}
