use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::node::{NodeRuntime, call_node};

use super::{
    perform_window_action::perform_window_action, validate_window_action::validate_window_action,
};

pub(in crate::node) async fn manage_window(
    runtime: Arc<Mutex<NodeRuntime>>,
    payload: &Value,
    is_hidden: bool,
) -> Result<Value, String> {
    let (id, action) = validate_window_action(payload, is_hidden)?;
    let list_method = if is_hidden {
        "list-hidden-windows"
    } else {
        "list-native-windows"
    };
    let windows = call_node(runtime, list_method.to_string(), json!({})).await?;
    let target = windows
        .as_array()
        .and_then(|windows| {
            windows
                .iter()
                .find(|window| window.get("id").and_then(Value::as_str) == Some(&id))
        })
        .ok_or_else(|| {
            format!(
                "The {} window is no longer available",
                if is_hidden { "hidden" } else { "native" }
            )
        })?;
    let hwnd = id.parse::<isize>().map_err(|_| {
        format!(
            "Could not {action} {} window {id}",
            if is_hidden { "hidden" } else { "native" }
        )
    })?;
    let maximize =
        action == "maximize" && target.get("maximized").and_then(Value::as_bool) != Some(true);
    if !perform_window_action(hwnd, &action, maximize) {
        return Err(format!(
            "Could not {action} {} window {id}",
            if is_hidden { "hidden" } else { "native" }
        ));
    }
    Ok(json!({ "success": true }))
}
