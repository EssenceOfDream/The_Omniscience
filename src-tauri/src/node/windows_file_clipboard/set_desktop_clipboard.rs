use serde_json::{Value, json};
use windows::Win32::Foundation::HWND;

use super::{
    set_file_clipboard::set_file_clipboard, validate_clipboard_paths::validate_clipboard_paths,
};

pub(super) fn set_desktop_clipboard(
    owner: HWND,
    method: &str,
    payload: &Value,
) -> Result<Value, String> {
    let paths = validate_clipboard_paths(payload)?;
    let is_cut = method == "cut-files";
    set_file_clipboard(owner, &paths, is_cut)?;
    let cut_paths = if is_cut {
        paths
            .iter()
            .map(|path| path.to_string_lossy().to_string())
            .collect()
    } else {
        Vec::<String>::new()
    };
    Ok(json!({
        "success": true,
        "count": paths.len(),
        "cutPaths": cut_paths,
    }))
}
