use std::{fs, path::PathBuf};

use serde_json::Value;

pub(super) fn validate_clipboard_paths(payload: &Value) -> Result<Vec<PathBuf>, String> {
    let paths = payload
        .get("paths")
        .and_then(Value::as_array)
        .filter(|paths| !paths.is_empty())
        .ok_or_else(|| "At least one file path is required".to_string())?;
    paths
        .iter()
        .map(|value| {
            let path = crate::node::filesystem::resolve_absolute_path(
                value.as_str(),
                "An absolute file path is required",
            )?;
            fs::metadata(&path)
                .map_err(|_| format!("A clipboard file no longer exists: {}", path.display()))?;
            Ok(path)
        })
        .collect()
}
