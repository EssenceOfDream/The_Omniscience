use serde_json::{Value, json};

use super::{
    perform_window_action::perform_window_action, validate_window_action::validate_window_action,
};
use crate::windows::is_native_window_listed;

pub(in crate::node) fn manage_window(payload: &Value, is_hidden: bool) -> Result<Value, String> {
    let (id, action) = validate_window_action(payload, is_hidden)?;
    let hwnd = id.parse::<isize>().map_err(|_| {
        format!(
            "Could not {action} {} window {id}",
            if is_hidden { "hidden" } else { "native" }
        )
    })?;
    if !is_native_window_listed(hwnd, is_hidden) {
        return Err(format!(
            "The {} window is no longer available",
            if is_hidden { "hidden" } else { "native" }
        ));
    }
    if !perform_window_action(hwnd, &action) {
        return Err(format!(
            "Could not {action} {} window {id}",
            if is_hidden { "hidden" } else { "native" }
        ));
    }
    Ok(json!({ "success": true }))
}
