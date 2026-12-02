use serde_json::{Value, json};

pub fn invoke(method: &str, _payload: Value) -> Result<Value, String> {
    match method {
        "status" => Ok(json!({ "available": true })),
        _ => Err(format!(
            "Unsupported shared componentextension method: {method}"
        )),
    }
}
