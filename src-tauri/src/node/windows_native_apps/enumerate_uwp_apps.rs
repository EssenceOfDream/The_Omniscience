use serde_json::{Value, json};
use windows::{
    ApplicationModel::Package,
    Management::Deployment::PackageManager,
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::HSTRING,
};

use super::{
    get_current_user_sid::get_current_user_sid, resolve_uwp_icon_path::resolve_uwp_icon_path,
};

pub(super) fn enumerate_uwp_apps() -> Result<Vec<Value>, String> {
    let sid = get_current_user_sid()?;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED).map_err(|error| {
            format!("Could not initialize WinRT for packaged app discovery: {error}")
        })?;
    }

    let result = (|| {
        let package_manager = PackageManager::new()
            .map_err(|error| format!("Could not create the packaged app manager: {error}"))?;
        let packages = package_manager
            .FindPackagesByUserSecurityId(&HSTRING::from(sid))
            .map_err(|error| format!("Could not enumerate installed packaged apps: {error}"))?;
        let package_iterator = packages
            .First()
            .map_err(|error| format!("Could not begin packaged app enumeration: {error}"))?;
        let mut seen = std::collections::HashSet::new();
        let mut apps = Vec::new();

        while package_iterator
            .HasCurrent()
            .map_err(|error| format!("Could not read packaged app enumeration state: {error}"))?
        {
            let package: Package = package_iterator
                .Current()
                .map_err(|error| format!("Could not read an installed package: {error}"))?;
            let entries = package
                .GetAppListEntriesAsync()
                .map_err(|error| format!("Could not enumerate package applications: {error}"))?
                .join()
                .map_err(|error| format!("Could not load package application entries: {error}"))?;
            let entry_iterator = entries.First().map_err(|error| {
                format!("Could not begin package application enumeration: {error}")
            })?;
            let installed_location = package
                .InstalledLocation()
                .and_then(|location| location.Path())
                .map(|path| path.to_string())
                .map_err(|error| {
                    eprintln!("[native-apps] Could not resolve a package icon directory: {error}");
                    error
                })
                .ok();

            while entry_iterator
                .HasCurrent()
                .map_err(|error| format!("Could not read package application state: {error}"))?
            {
                let entry = entry_iterator
                    .Current()
                    .map_err(|error| format!("Could not read a package application: {error}"))?;
                let app_user_model_id = entry
                    .AppUserModelId()
                    .map_err(|error| format!("Could not read a packaged app ID: {error}"))?
                    .to_string();
                if !crate::node::windows_uwp::is_valid_app_user_model_id(&app_user_model_id) {
                    entry_iterator.MoveNext().map_err(|error| {
                        format!("Could not advance package app enumeration: {error}")
                    })?;
                    continue;
                }

                let key = app_user_model_id.to_lowercase();
                if !seen.insert(key.clone()) {
                    entry_iterator.MoveNext().map_err(|error| {
                        format!("Could not advance package app enumeration: {error}")
                    })?;
                    continue;
                }

                let display_name = entry
                    .DisplayInfo()
                    .and_then(|display_info| display_info.DisplayName())
                    .map(|name| name.to_string())
                    .map_err(|error| format!("Could not read a packaged app name: {error}"))?;
                let title = if display_name.trim().is_empty() {
                    app_user_model_id.clone()
                } else {
                    display_name.trim().to_string()
                };
                let application_id = app_user_model_id
                    .split_once('!')
                    .map(|(_, application_id)| application_id)
                    .unwrap_or_default();
                let icon_path = installed_location.as_deref().and_then(|location| {
                    resolve_uwp_icon_path(std::path::Path::new(location), application_id)
                        .map(|path| path.to_string_lossy().into_owned())
                });

                apps.push(json!({
                    "id": format!("native:uwp:{key}"),
                    "name": title,
                    "launchType": "uwp",
                    "launchTarget": app_user_model_id,
                    "iconPath": icon_path,
                }));
                entry_iterator.MoveNext().map_err(|error| {
                    format!("Could not advance package app enumeration: {error}")
                })?;
            }

            package_iterator
                .MoveNext()
                .map_err(|error| format!("Could not advance package enumeration: {error}"))?;
        }
        Ok(apps)
    })();

    unsafe {
        RoUninitialize();
    }
    result
}
