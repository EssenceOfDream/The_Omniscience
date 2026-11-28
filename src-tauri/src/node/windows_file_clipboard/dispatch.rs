use std::sync::{Arc, Mutex};

use serde_json::Value;

use crate::node::NodeRuntime;

use super::{
    dispatch_sync::dispatch_sync, paste_files::paste_files,
    set_desktop_clipboard::set_desktop_clipboard,
};

pub(in crate::node) async fn dispatch(
    method: &str,
    payload: &Value,
    runtime: Arc<Mutex<NodeRuntime>>,
) -> Result<Option<Value>, String> {
    if method == "paste-files" {
        return paste_files(runtime, payload.clone()).await.map(Some);
    }
    if matches!(method, "copy-files" | "cut-files") {
        return set_desktop_clipboard(runtime, method.to_string(), payload.clone())
            .await
            .map(Some);
    }
    if !matches!(method, "get-cut-paths" | "clear-cut") {
        return Ok(None);
    }

    let method = method.to_string();
    tauri::async_runtime::spawn_blocking(move || dispatch_sync(&method))
        .await
        .map_err(|error| format!("Windows file clipboard task failed: {error}"))?
        .map(Some)
}
