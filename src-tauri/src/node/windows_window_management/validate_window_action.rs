use serde_json::Value;

pub(super) fn validate_window_action(
    payload: &Value,
    is_hidden: bool,
) -> Result<(String, String), String> {
    let subject = if is_hidden {
        "hidden-window"
    } else {
        "native-window"
    };
    let id = payload
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("A valid {subject} id is required"))?;
    let mut digits = id.bytes();
    if !matches!(digits.next(), Some(b'1'..=b'9')) || !digits.all(|digit| digit.is_ascii_digit()) {
        return Err(format!("A valid {subject} id is required"));
    }
    let action = payload
        .get("action")
        .and_then(Value::as_str)
        .filter(|action| ["focus", "minimize", "maximize", "close"].contains(action))
        .ok_or_else(|| {
            format!(
                "Unsupported {} action",
                if is_hidden {
                    "hidden-window"
                } else {
                    "native-window"
                }
            )
        })?;
    Ok((id.to_string(), action.to_string()))
}
