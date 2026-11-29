mod compare_native_window_names;
mod decode_wide_path;
mod encode_hicon_png;
mod expand_environment_variables;
mod extract_file_icon;
mod extract_raw_file_icon;
mod extract_shell_icon;
mod format_native_windows;
mod get_user_default_locale_name;
mod inspect_link;
mod load_link_candidates;
mod load_shortcut_candidates;
mod load_url_candidates;
mod native_window_sort_key;
mod resolve_candidate_path;
mod types;

use std::{
    collections::HashMap,
    path::Path,
    sync::{Mutex, OnceLock},
};

use serde_json::{Map, Value};

use extract_file_icon::extract_file_icon;
pub(crate) use format_native_windows::format_native_windows;

static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

pub(crate) fn get_file_icons(payload: &Value) -> Result<Value, String> {
    let requests = payload
        .get("requests")
        .and_then(Value::as_array)
        .ok_or_else(|| "Windows icon requests must contain an array".to_string())?;
    let mut cache = ICON_CACHE
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| "Windows icon cache is unavailable".to_string())?;
    let mut icons = Map::new();

    for request in requests {
        let id = request
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "Windows icon requests must contain string ids".to_string())?;
        let path = request
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| "Windows icon requests must contain string paths".to_string())?;
        if id != path || !Path::new(path).is_absolute() {
            return Err("Windows icon requests must contain matching absolute paths".to_string());
        }

        let key = path.to_lowercase();
        let icon = if let Some(icon) = cache.get(&key) {
            icon.clone()
        } else {
            let icon = match extract_file_icon(Path::new(path)) {
                Ok(icon) => icon,
                Err(error) => {
                    eprintln!("[tauri-icons] could not extract icon for {path}: {error}");
                    None
                }
            };
            cache.insert(key, icon.clone());
            icon
        };
        icons.insert(id.to_string(), icon.map_or(Value::Null, Value::String));
    }

    Ok(Value::Object(icons))
}
