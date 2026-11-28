use serde_json::json;

use super::validate_window_action::validate_window_action;

#[test]
fn window_action_validation_preserves_supported_ids_and_errors() {
    assert_eq!(
        validate_window_action(&json!({ "id": "42", "action": "maximize" }), false).unwrap(),
        ("42".to_string(), "maximize".to_string())
    );
    assert_eq!(
        validate_window_action(&json!({ "id": "0", "action": "focus" }), true).unwrap_err(),
        "A valid hidden-window id is required"
    );
    assert_eq!(
        validate_window_action(&json!({ "id": "42", "action": "move" }), false).unwrap_err(),
        "Unsupported native-window action"
    );
}
