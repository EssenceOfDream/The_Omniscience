use serde_json::{Value, json};

pub(super) fn format_native_apps(apps: &Value) -> Result<Value, String> {
    let apps = apps
        .as_array()
        .ok_or_else(|| "Native app cache is invalid".to_string())?
        .iter()
        .map(|app| {
            let id = app.get("id").cloned().unwrap_or(Value::Null);
            let name = app.get("name").cloned().unwrap_or(Value::Null);
            json!({
                "id": id,
                "name": name,
                "title": name,
                "category": "native",
                "entryPoint": null,
                "launchable": true,
                "launchType": app.get("launchType").cloned().unwrap_or(Value::Null),
                "icon": app.get("icon").cloned().unwrap_or(Value::Null),
            })
        })
        .collect::<Vec<_>>();
    Ok(Value::Array(apps))
}

#[cfg(test)]
#[path = "format_native_apps_tests.rs"]
mod tests;
