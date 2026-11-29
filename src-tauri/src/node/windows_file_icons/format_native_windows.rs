use std::path::Path;

use serde_json::{Value, json};

use super::{
    compare_native_window_names::compare_native_window_names, get_file_icons,
    get_user_default_locale_name::get_user_default_locale_name,
    native_window_sort_key::native_window_sort_key,
};

#[cfg(test)]
#[path = "format_native_windows_tests.rs"]
mod tests;

pub(crate) fn format_native_windows(windows: &[Value], hidden: bool) -> Result<Value, String> {
    let selected = windows
        .iter()
        .filter(|window| {
            if hidden {
                window.get("taskbarHidden").and_then(Value::as_bool) == Some(true)
            } else {
                window.get("visible").and_then(Value::as_bool) == Some(true)
                    && window.get("taskbarHidden").and_then(Value::as_bool) != Some(true)
            }
        })
        .collect::<Vec<_>>();
    let requests = selected
        .iter()
        .filter_map(|window| {
            let path = window.get("imagePath")?.as_str()?;
            (!path.is_empty() && Path::new(path).is_absolute())
                .then(|| json!({ "id": path, "path": path }))
        })
        .collect::<Vec<_>>();
    let icons = get_file_icons(&json!({ "requests": requests }))?;
    let mut formatted = selected
        .into_iter()
        .map(|window| {
            let id = window
                .get("id")
                .map(|id| match id {
                    Value::String(value) => value.clone(),
                    Value::Number(value) => value.to_string(),
                    Value::Bool(value) => value.to_string(),
                    Value::Null => "null".to_string(),
                    _ => "[object Object]".to_string(),
                })
                .unwrap_or_else(|| "undefined".to_string());
            let image_path = window.get("imagePath").and_then(Value::as_str);
            let process_name = image_path
                .and_then(|path| Path::new(path).file_stem())
                .map(|name| name.to_string_lossy().into_owned())
                .filter(|name| !name.is_empty());
            let title = window
                .get("title")
                .and_then(Value::as_str)
                .filter(|title| !title.is_empty())
                .or_else(|| {
                    window
                        .get("processName")
                        .and_then(Value::as_str)
                        .filter(|name| !name.is_empty())
                })
                .unwrap_or("Окно");
            let icon = image_path
                .and_then(|path| icons.get(path))
                .cloned()
                .unwrap_or(Value::Null);
            let pid = window
                .get("pid")
                .and_then(|pid| {
                    pid.as_i64()
                        .or_else(|| pid.as_str().and_then(|pid| pid.parse().ok()))
                })
                .filter(|pid| *pid != 0)
                .map_or(Value::Null, |pid| json!(pid));
            let mut mapped = json!({
                "id": id,
                "title": title,
                "processName": process_name,
                "icon": icon,
                "pid": pid,
                "minimized": window.get("minimized").and_then(Value::as_bool).unwrap_or(false),
                "maximized": window.get("maximized").and_then(Value::as_bool).unwrap_or(false),
                "focused": window.get("focused").and_then(Value::as_bool).unwrap_or(false),
            });
            if !hidden && let Some(mapped) = mapped.as_object_mut() {
                for key in ["x", "y", "width", "height"] {
                    if let Some(value) = window.get(key) {
                        mapped.insert(key.to_string(), value.clone());
                    }
                }
            }
            mapped
        })
        .collect::<Vec<_>>();
    if formatted.len() < 2 {
        return Ok(Value::Array(formatted));
    }
    let locale_name = get_user_default_locale_name()?;
    let mut comparison_failed = false;
    formatted.sort_by(|left, right| {
        if !hidden {
            let focused_order = right["focused"]
                .as_bool()
                .unwrap_or(false)
                .cmp(&left["focused"].as_bool().unwrap_or(false));
            if focused_order != std::cmp::Ordering::Equal {
                return focused_order;
            }
        }
        let process_order = compare_native_window_names(
            &locale_name,
            native_window_sort_key(left),
            native_window_sort_key(right),
            &mut comparison_failed,
        );
        if process_order != std::cmp::Ordering::Equal {
            return process_order;
        }
        compare_native_window_names(
            &locale_name,
            left["title"].as_str().unwrap_or_default(),
            right["title"].as_str().unwrap_or_default(),
            &mut comparison_failed,
        )
    });
    if comparison_failed {
        return Err("Could not sort native windows using the Windows user locale".to_string());
    }
    Ok(Value::Array(formatted))
}
