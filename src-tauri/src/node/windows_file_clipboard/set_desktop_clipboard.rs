use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::node::{NodeRuntime, request_node};

use super::{
    clipboard_lock::CLIPBOARD_LOCK, set_file_clipboard::set_file_clipboard,
    validate_clipboard_paths::validate_clipboard_paths,
};

pub(super) async fn set_desktop_clipboard(
    runtime: Arc<Mutex<NodeRuntime>>,
    method: String,
    payload: Value,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _clipboard_guard = CLIPBOARD_LOCK
            .lock()
            .map_err(|_| "Windows file clipboard lock is unavailable".to_string())?;
        let mut node_runtime = runtime
            .lock()
            .map_err(|_| "Node.js sidecar lock is unavailable".to_string())?;
        let validated_paths =
            request_node(&mut node_runtime, "validate-file-clipboard-paths", payload)?;
        drop(node_runtime);

        let paths = validate_clipboard_paths(&json!({ "paths": validated_paths }))?;
        let is_cut = method == "cut-files";
        set_file_clipboard(&paths, is_cut)?;
        let cut_paths = if is_cut {
            paths
                .iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect()
        } else {
            Vec::<String>::new()
        };
        Ok(json!({
            "success": true,
            "count": paths.len(),
            "cutPaths": cut_paths,
        }))
    })
    .await
    .map_err(|error| format!("Windows file clipboard task failed: {error}"))?
}
