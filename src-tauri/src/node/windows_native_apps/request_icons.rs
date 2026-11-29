use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::node::{NodeRuntime, call_node};

pub(super) async fn request_icons(
    runtime: Arc<Mutex<NodeRuntime>>,
    apps: &[Value],
) -> Result<Value, String> {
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
    call_node(
        runtime,
        "get-windows-file-icons".to_string(),
        json!({ "requests": requests }),
    )
    .await
}
