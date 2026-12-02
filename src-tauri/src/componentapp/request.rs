use std::sync::Arc;

use serde_json::{Value, json};
use tauri::{State, WebviewWindow};

use crate::node::{NodeBridge, call_node};

#[tauri::command]
pub(crate) async fn componentapp_request(
    window: WebviewWindow,
    state: State<'_, NodeBridge>,
    app_id: String,
    method: String,
    payload: Value,
) -> Result<Value, String> {
    if !window.label().starts_with("component-") {
        return Err("Componentapp IPC is unavailable to this window".to_string());
    }
    if app_id == "power-menu" && method == "power-menu:execute" {
        return crate::componentapp_power::perform_power_action(&payload).await;
    }
    if crate::componentapp_backends::has_backend(&app_id) {
        return crate::componentapp_backends::dispatch(&app_id, &method, payload);
    }

    call_node(
        Arc::clone(&state.0),
        "componentapp-ipc".to_string(),
        json!({
            "appId": app_id,
            "channel": method,
            "args": payload,
            "windowId": window.label(),
        }),
    )
    .await
}
