use std::{
    collections::HashSet,
    env,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use serde_json::Value;

use crate::node::NodeRuntime;

use super::{
    collect_start_menu_shortcuts::collect_start_menu_shortcuts,
    enumerate_uwp_apps::enumerate_uwp_apps, request_icons::request_icons,
    sort_native_apps::sort_native_apps,
};

pub(super) async fn load_native_apps(runtime: Arc<Mutex<NodeRuntime>>) -> Result<Value, String> {
    if let Some(apps) = runtime
        .lock()
        .map_err(|_| "Node.js sidecar lock is unavailable".to_string())?
        .native_apps
        .clone()
    {
        return Ok(apps);
    }

    let apps = tauri::async_runtime::spawn_blocking(|| -> Result<Vec<Value>, String> {
        let home = env::var_os("USERPROFILE")
            .or_else(|| {
                let drive = env::var_os("HOMEDRIVE")?;
                let path = env::var_os("HOMEPATH")?;
                Some(format!("{}{}", drive.to_string_lossy(), path.to_string_lossy()).into())
            })
            .ok_or_else(|| "Could not resolve the current user's home directory".to_string())?;
        let home = PathBuf::from(home);
        let programs_relative = PathBuf::from("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs");
        let app_data = env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"));
        let program_data = env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        let mut apps = Vec::new();
        let mut seen = HashSet::new();

        collect_start_menu_shortcuts(&app_data.join(&programs_relative), &mut apps, &mut seen)?;
        collect_start_menu_shortcuts(&program_data.join(&programs_relative), &mut apps, &mut seen)?;
        apps.extend(enumerate_uwp_apps()?);
        sort_native_apps(&mut apps)?;
        Ok(apps)
    })
    .await
    .map_err(|error| format!("Native app discovery task failed: {error}"))??;

    let icons = request_icons(Arc::clone(&runtime), &apps).await?;
    let mut apps = apps;
    for app in &mut apps {
        let icon = app
            .get("iconPath")
            .and_then(Value::as_str)
            .and_then(|id| icons.get(id))
            .cloned()
            .unwrap_or(Value::Null);
        if let Some(fields) = app.as_object_mut() {
            fields.remove("iconPath");
            fields.insert("icon".to_string(), icon);
        }
    }
    let apps = Value::Array(apps);
    runtime
        .lock()
        .map_err(|_| "Node.js sidecar lock is unavailable".to_string())?
        .native_apps = Some(apps.clone());
    Ok(apps)
}
