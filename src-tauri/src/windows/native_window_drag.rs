mod validate;

#[cfg(target_os = "windows")]
use std::sync::Arc;

use serde_json::Value;
#[cfg(target_os = "windows")]
use serde_json::json;
use tauri::AppHandle;
#[cfg(target_os = "windows")]
use tauri::Manager;

#[cfg(target_os = "windows")]
use crate::node::{NodeBridge, call_node};

#[cfg(target_os = "windows")]
use super::program_window_drag;

#[tauri::command]
pub(crate) async fn prepare_native_window_drag(
    app: AppHandle,
    id: String,
    mode: String,
    direction: Option<String>,
) -> Result<Value, String> {
    #[cfg(target_os = "windows")]
    {
        let hwnd = validate::validate(&id, &mode, direction.as_deref())?;
        let runtime = app
            .try_state::<NodeBridge>()
            .ok_or_else(|| "Node.js sidecar is unavailable".to_string())?;
        let windows = call_node(
            Arc::clone(&runtime.0),
            "list-native-windows".to_string(),
            json!({}),
        )
        .await?;
        let is_listed = windows.as_array().is_some_and(|windows| {
            windows
                .iter()
                .any(|window| window.get("id").and_then(Value::as_str) == Some(id.as_str()))
        });
        if !is_listed {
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
        let _ = (app, id, mode, direction);
        Err("Native window dragging is only supported on Windows".to_string())
    }
}
