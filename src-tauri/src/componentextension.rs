use serde_json::Value;
use tauri::{State, WebviewWindow};

use crate::extensions::ExtensionRuntime;

mod shared;

pub(crate) fn is_componentextension_window(
    window: &WebviewWindow,
    runtime: &ExtensionRuntime,
) -> bool {
    if !window.label().starts_with("program-componentextension-") {
        return false;
    }
    let Ok(url) = window.url() else {
        return false;
    };
    if url.host_str() != Some("127.0.0.1") {
        return false;
    }
    runtime.0.as_array().is_some_and(|extensions| {
        extensions.iter().any(|extension| {
            if extension.get("kind").and_then(Value::as_str) != Some("componentextension") {
                return false;
            }
            let Some(directory_name) = extension.get("directoryName").and_then(Value::as_str)
            else {
                return false;
            };
            url.path().starts_with(&format!(
                "/componentextensions/{}/",
                crate::programs::encode_uri_component(directory_name)
            ))
        })
    })
}

#[tauri::command]
pub(crate) async fn componentextension_request(
    window: WebviewWindow,
    runtime: State<'_, ExtensionRuntime>,
    componentextension_id: String,
    method: String,
    payload: Value,
) -> Result<Value, String> {
    if !is_componentextension_window(&window, &runtime) {
        return Err("Rust componentextension access is unavailable to this window".to_string());
    }
    let is_componentextension = runtime.0.as_array().is_some_and(|extensions| {
        extensions.iter().any(|extension| {
            extension.get("kind").and_then(Value::as_str) == Some("componentextension")
                && extension.get("directoryName").and_then(Value::as_str)
                    == Some(componentextension_id.as_str())
        })
    });
    if !is_componentextension {
        return Err(format!(
            "Componentextension {componentextension_id} is unavailable"
        ));
    }
    if crate::componentextension_backends::has_backend(&componentextension_id) {
        return crate::componentextension_backends::dispatch(
            &componentextension_id,
            &method,
            payload,
        );
    }
    if method == "status" {
        return shared::invoke(&method, payload);
    }
    Err(format!(
        "No Rust backend is registered for componentextension {componentextension_id}"
    ))
}
