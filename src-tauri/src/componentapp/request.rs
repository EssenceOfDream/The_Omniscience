use std::sync::Arc;

use serde_json::{Value, json};
use tauri::{State, WebviewWindow};

use crate::node::{NodeBridge, call_node};

fn legacy_componentapp_channel<'a>(app_id: &str, method: &'a str) -> &'a str {
    if app_id == "omni-archiver" {
        method.strip_prefix("omni-archiver:").unwrap_or(method)
    } else {
        method
    }
}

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
    if app_id == "NetworkManager" {
        if let Some(result) = super::network_manager::dispatch(&method, &payload).await? {
            return Ok(result);
        }
    }
    if app_id == "omni-archiver" {
        let result = match method.as_str() {
            "omni-archiver:resolve-output-path" | "resolve-output-path" => {
                Some(super::archiver::resolve_output_path(&payload))
            }
            "omni-archiver:save-text-to-temp" | "save-text-to-temp" => {
                Some(super::archiver::save_text_to_temp(&payload))
            }
            "omni-archiver:enumerate" | "enumerate" => {
                Some(super::archiver::enumerate_paths(&payload))
            }
            _ => None,
        };
        if let Some(result) = result {
            return Ok(result);
        }
    }
    if crate::componentapp_backends::has_backend(&app_id) {
        return crate::componentapp_backends::dispatch(&app_id, &method, payload);
    }

    call_node(
        Arc::clone(&state.0),
        "componentapp-ipc".to_string(),
        json!({
            "appId": app_id,
            "channel": legacy_componentapp_channel(&app_id, &method),
            "args": payload,
            "windowId": window.label(),
        }),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::legacy_componentapp_channel;

    #[test]
    fn strips_only_the_archiver_namespace_for_legacy_channels() {
        assert_eq!(
            legacy_componentapp_channel("omni-archiver", "omni-archiver:unpack-vhd"),
            "unpack-vhd"
        );
        assert_eq!(
            legacy_componentapp_channel("NetworkManager", "wifi:scan"),
            "wifi:scan"
        );
    }
}
