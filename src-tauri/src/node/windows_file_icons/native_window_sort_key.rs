use serde_json::Value;

pub(super) fn native_window_sort_key(window: &Value) -> &str {
    window
        .get("processName")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .or_else(|| window.get("title").and_then(Value::as_str))
        .unwrap_or_default()
}
