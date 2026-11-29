use std::{
    env,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};

use serde_json::{Value, json};
use windows::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS};

use crate::node::{NodeRuntime, windows_uwp::activate_app_user_model_id};

use super::load_native_apps::load_native_apps;

pub(in crate::node) async fn launch_native_app(
    runtime: Arc<Mutex<NodeRuntime>>,
    id: String,
) -> Result<Value, String> {
    let apps = load_native_apps(runtime).await?;
    let app = apps
        .as_array()
        .and_then(|apps| {
            apps.iter()
                .find(|app| app.get("id").and_then(Value::as_str) == Some(id.as_str()))
        })
        .ok_or_else(|| "Windows app is no longer available".to_string())?;
    let launch_type = app
        .get("launchType")
        .and_then(Value::as_str)
        .ok_or_else(|| "Windows app is no longer available".to_string())?;
    let launch_target = app
        .get("launchTarget")
        .and_then(Value::as_str)
        .ok_or_else(|| "Windows app is no longer available".to_string())?
        .to_string();

    if launch_type == "uwp" {
        activate_app_user_model_id(launch_target).await?;
    } else if launch_type == "shortcut" {
        let explorer =
            PathBuf::from(env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
                .join("explorer.exe");
        Command::new(explorer)
            .arg(launch_target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(DETACHED_PROCESS.0 | CREATE_NEW_PROCESS_GROUP.0)
            .spawn()
            .map_err(|error| format!("Could not launch Windows shortcut: {error}"))?;
    } else {
        return Err("Windows app is no longer available".to_string());
    }

    Ok(json!({ "opened": true }))
}
