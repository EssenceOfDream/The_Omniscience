use serde_json::{Value, json};
use windows::Win32::Foundation::HWND;

use crate::node::filesystem::{drop_paths, resolve_absolute_path};

use super::{
    clear_file_clipboard::clear_file_clipboard, read_file_clipboard::read_file_clipboard,
    set_file_clipboard::set_file_clipboard, validate_clipboard_paths::validate_clipboard_paths,
    validate_paste_destination::validate_paste_destination,
};

pub(super) fn paste_files(owner: HWND, payload: &Value) -> Result<Value, String> {
    let directory = validate_paste_destination(payload)?;
    let clipboard = read_file_clipboard(owner)?;
    let sources = clipboard
        .paths
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect::<Vec<_>>();
    if sources.is_empty() {
        return Ok(json!({
            "success": false,
            "error": "The Windows clipboard does not contain file paths (CF_HDROP)",
            "results": [],
        }));
    }

    let results = sources
        .iter()
        .map(|source| {
            let source_path =
                resolve_absolute_path(Some(source), "An absolute file path is required")?;
            let destination = source_path
                .file_name()
                .map(|name| directory.join(name))
                .unwrap_or_else(|| directory.clone());
            let result = drop_paths(&json!({
                "paths": [source],
                "dir": directory,
                "isMove": clipboard.is_cut,
            }));
            let result = match result {
                Ok(result) => result
                    .get("results")
                    .and_then(Value::as_array)
                    .and_then(|results| results.first())
                    .cloned()
                    .ok_or_else(|| "Rust file transfer returned invalid results".to_string())?,
                Err(error) => json!({
                    "source": source,
                    "destination": destination.to_string_lossy(),
                    "success": false,
                    "error": error,
                }),
            };
            Ok(result)
        })
        .collect::<Result<Vec<_>, String>>()?;
    let any_succeeded = results
        .iter()
        .any(|result| result.get("success").and_then(Value::as_bool) == Some(true));
    let cut_paths = if clipboard.is_cut && any_succeeded {
        let remaining = results
            .iter()
            .filter(|result| result.get("success").and_then(Value::as_bool) != Some(true))
            .filter_map(|result| result.get("source").and_then(Value::as_str))
            .map(str::to_string)
            .collect::<Vec<_>>();
        if remaining.is_empty() {
            clear_file_clipboard(owner)?;
        } else {
            let paths = validate_clipboard_paths(&json!({ "paths": remaining }))?;
            set_file_clipboard(owner, &paths, true)?;
        }
        remaining
    } else if clipboard.is_cut {
        sources
    } else {
        Vec::new()
    };

    Ok(json!({
        "success": results
            .iter()
            .all(|result| result.get("success").and_then(Value::as_bool) == Some(true)),
        "results": results,
        "cutPaths": cut_paths,
    }))
}
