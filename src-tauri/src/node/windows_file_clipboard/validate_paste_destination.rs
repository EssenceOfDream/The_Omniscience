use std::{fs, path::PathBuf};

use serde_json::Value;

use crate::node::filesystem::resolve_absolute_path;

pub(super) fn validate_paste_destination(payload: &Value) -> Result<PathBuf, String> {
    let directory = resolve_absolute_path(
        payload.get("dir").and_then(Value::as_str),
        "An absolute directory path is required",
    )?;
    let metadata = fs::metadata(&directory)
        .map_err(|error| format!("Could not inspect paste destination: {error}"))?;
    if !metadata.is_dir() {
        return Err("Paste destination is not a directory".to_string());
    }
    Ok(directory)
}
