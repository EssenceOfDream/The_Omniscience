use serde_json::{Value, json};
use windows::Win32::Foundation::HWND;

use super::{
    clipboard_lock::CLIPBOARD_LOCK, paste_files::paste_files,
    read_file_clipboard::read_file_clipboard, set_desktop_clipboard::set_desktop_clipboard,
    set_file_clipboard::set_file_clipboard, validate_clipboard_paths::validate_clipboard_paths,
};

pub(super) fn dispatch_sync(method: &str, payload: &Value, owner: HWND) -> Result<Value, String> {
    let _clipboard_guard = CLIPBOARD_LOCK
        .lock()
        .map_err(|_| "Windows file clipboard lock is unavailable".to_string())?;
    match method {
        "copy-files" | "cut-files" => set_desktop_clipboard(owner, method, payload),
        "paste-files" => paste_files(owner, payload),
        "get-cut-paths" => {
            let clipboard = read_file_clipboard(owner)?;
            let cut_paths = if clipboard.is_cut {
                clipboard
                    .paths
                    .iter()
                    .map(|path| path.to_string_lossy().to_string())
                    .collect()
            } else {
                Vec::<String>::new()
            };
            Ok(json!(cut_paths))
        }
        "clear-cut" => {
            let clipboard = read_file_clipboard(owner)?;
            if !clipboard.paths.is_empty() {
                let paths = validate_clipboard_paths(&json!({
                    "paths": clipboard.paths.iter()
                        .map(|path| path.to_string_lossy().to_string())
                        .collect::<Vec<_>>(),
                }))?;
                set_file_clipboard(owner, &paths, false)?;
            }
            Ok(json!({ "success": true }))
        }
        _ => Err(format!(
            "Unsupported Windows file clipboard method: {method}"
        )),
    }
}
