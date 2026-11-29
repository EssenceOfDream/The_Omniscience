use std::{collections::HashSet, fs, path::Path};

use serde_json::{Value, json};

pub(super) fn collect_start_menu_shortcuts(
    directory: &Path,
    apps: &mut Vec<Value>,
    seen: &mut HashSet<String>,
) -> Result<(), String> {
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(());
        }
        Err(error) => {
            return Err(format!(
                "Could not read Start Menu directory {}: {error}",
                directory.display()
            ));
        }
    };

    for entry in entries {
        let entry = entry.map_err(|error| {
            format!(
                "Could not read an entry in Start Menu directory {}: {error}",
                directory.display()
            )
        })?;
        let file_type = entry.file_type().map_err(|error| {
            format!(
                "Could not inspect Start Menu entry {}: {error}",
                entry.path().display()
            )
        })?;
        let path = entry.path();
        if file_type.is_dir() {
            collect_start_menu_shortcuts(&path, apps, seen)?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }

        let extension = path
            .extension()
            .map(|extension| extension.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if extension != "lnk" && extension != "url" {
            continue;
        }

        let launch_target = path.to_string_lossy().into_owned();
        let id = format!("native:{}", launch_target.to_lowercase());
        if !seen.insert(id.clone()) {
            continue;
        }
        let name = path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        apps.push(json!({
            "id": id,
            "name": name,
            "launchType": "shortcut",
            "launchTarget": launch_target,
            "iconPath": launch_target,
        }));
    }

    Ok(())
}

#[cfg(test)]
#[path = "collect_start_menu_shortcuts_tests.rs"]
mod tests;
