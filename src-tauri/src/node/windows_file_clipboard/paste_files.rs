use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::node::{NodeRuntime, request_node};

use super::{
    clear_file_clipboard::clear_file_clipboard, clipboard_lock::CLIPBOARD_LOCK,
    read_file_clipboard::read_file_clipboard, set_file_clipboard::set_file_clipboard,
    validate_clipboard_paths::validate_clipboard_paths,
};

pub(super) async fn paste_files(
    runtime: Arc<Mutex<NodeRuntime>>,
    payload: Value,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _clipboard_guard = CLIPBOARD_LOCK
            .lock()
            .map_err(|_| "Windows file clipboard lock is unavailable".to_string())?;
        let mut node_runtime = runtime
            .lock()
            .map_err(|_| "Node.js sidecar lock is unavailable".to_string())?;
        request_node(
            &mut node_runtime,
            "validate-paste-destination",
            json!({ "dir": payload.get("dir").cloned().unwrap_or(Value::Null) }),
        )?;
        drop(node_runtime);

        let clipboard = read_file_clipboard()?;

        let clipboard_payload = json!({
            "dir": payload.get("dir").cloned().unwrap_or(Value::Null),
            "clipboard": {
                "paths": clipboard.paths.iter()
                    .map(|path| path.to_string_lossy().to_string())
                    .collect::<Vec<_>>(),
                "isCut": clipboard.is_cut,
            },
        });
        let mut node_runtime = runtime
            .lock()
            .map_err(|_| "Node.js sidecar lock is unavailable".to_string())?;
        let result = request_node(
            &mut node_runtime,
            "paste-files-with-clipboard",
            clipboard_payload,
        )?;
        drop(node_runtime);

        let results = result
            .get("results")
            .and_then(Value::as_array)
            .ok_or_else(|| "Node.js sidecar returned invalid file paste results".to_string())?;
        let any_succeeded = results
            .iter()
            .any(|entry| entry.get("success").and_then(Value::as_bool) == Some(true));
        if clipboard.is_cut && any_succeeded {
            let remaining = result
                .get("cutPaths")
                .and_then(Value::as_array)
                .ok_or_else(|| "Node.js sidecar omitted remaining cut paths".to_string())?;
            if remaining.is_empty() {
                clear_file_clipboard()?;
            } else {
                let paths = validate_clipboard_paths(&json!({
                    "paths": remaining,
                }))?;
                set_file_clipboard(&paths, true)?;
            }
        }
        Ok(result)
    })
    .await
    .map_err(|error| format!("Windows file paste task failed: {error}"))?
}
