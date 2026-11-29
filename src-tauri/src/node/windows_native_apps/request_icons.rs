use serde_json::{Value, json};

use crate::node::windows_file_icons;

pub(super) async fn request_icons(apps: &[Value]) -> Result<Value, String> {
    let requests = apps
        .iter()
        .filter_map(|app| {
            let icon_path = app.get("iconPath")?.as_str()?;
            Some(json!({
                "id": icon_path,
                "path": icon_path,
            }))
        })
        .collect::<Vec<_>>();
    if requests.is_empty() {
        return Ok(json!({}));
    }
    tauri::async_runtime::spawn_blocking(move || {
        windows_file_icons::get_file_icons(&json!({ "requests": requests }))
    })
    .await
    .map_err(|error| format!("Native app icon task failed: {error}"))?
}
