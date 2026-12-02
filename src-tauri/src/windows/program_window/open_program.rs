use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
};

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

use crate::{
    componentapp::component_app_init_script,
    extensions::extension_background_window_label,
    node::{call_node, runtime_root},
    programs::{encode_uri_component, find_program, list_programs, program_icon},
    state::WorkspaceGeometry,
    theme::{current_theme_settings, window_chrome_initialization_script},
    workspace::below_panel_bounds,
};

use super::{
    super::build_managed_program_window, super::configure_overlay_builder, popup_window_handler,
    program_window_id::PROGRAM_WINDOW_ID,
};

#[cfg(target_os = "windows")]
use super::super::program_taskbar;

pub(crate) fn open_extension_tab_window(
    app: &AppHandle,
    tab_id: u64,
    url: tauri::Url,
    active: bool,
    icon: Option<String>,
) -> Result<(), String> {
    let label = format!("program-{tab_id}");
    let title = url.host_str().unwrap_or("Extension tab").to_string();
    let theme_settings = current_theme_settings(app)?;
    let initialization_script = window_chrome_initialization_script(&theme_settings, "webapps")?;
    #[cfg(target_os = "windows")]
    let initialization_script = format!(
        "{initialization_script}\n{}",
        program_taskbar::taskbar_icon_initialization_script(icon.as_deref())?
    );

    let builder = WebviewWindowBuilder::new(app, label.clone(), WebviewUrl::External(url))
        .title(title.clone())
        .devtools(true)
        .inner_size(1000.0, 720.0)
        .center()
        .decorations(false)
        .resizable(false)
        .transparent(true)
        .focused(active)
        .initialization_script(initialization_script)
        .on_new_window(popup_window_handler(app.clone(), icon.clone()))
        .on_document_title_changed(|window, title| {
            if let Err(error) = window.set_title(&title) {
                eprintln!("[extension-tab] could not update window title: {error}");
            }
        });
    #[cfg(target_os = "windows")]
    let builder = builder.visible(false);

    build_managed_program_window(app, label, builder, &title, icon, true, active)?;
    Ok(())
}

#[tauri::command]
pub(crate) async fn open_program(
    app: AppHandle,
    state: State<'_, crate::node::NodeBridge>,
    geometry: State<'_, WorkspaceGeometry>,
    program_id: String,
    params: Value,
) -> Result<(), String> {
    let project_root = runtime_root(&app)?;
    let platform = if cfg!(target_os = "windows") {
        "win32"
    } else if cfg!(target_os = "macos") {
        "darwin"
    } else {
        "linux"
    };
    let programs = list_programs(&project_root, platform)?;
    let program =
        find_program(&programs, &program_id).ok_or_else(|| "Program not found".to_string())?;
    let name = program["name"]
        .as_str()
        .ok_or_else(|| "Program name is missing".to_string())?;
    let category = program["category"]
        .as_str()
        .ok_or_else(|| "Program category is missing".to_string())?;
    if category == "extensions" && params["popup"] == true {
        let extension_runtime = app.state::<crate::extensions::ExtensionRuntime>();
        let extension = extension_runtime
            .0
            .as_array()
            .and_then(|extensions| {
                extensions
                    .iter()
                    .find(|extension| extension.get("id").and_then(Value::as_str) == Some(name))
            })
            .ok_or_else(|| format!("Extension {name} is unavailable"))?;
        if extension.get("popup").and_then(Value::as_str).is_none() {
            if extension.get("hasAction").and_then(Value::as_bool) != Some(true)
                || extension
                    .get("background")
                    .map(Value::is_null)
                    .unwrap_or(true)
            {
                return Err(format!(
                    "Extension {name} has no action popup or background action"
                ));
            }
            app.emit_to(
                &extension_background_window_label(name),
                "extension-action-clicked",
                json!({ "extensionId": name, "tab": null }),
            )
            .map_err(|error| format!("Could not activate extension {name}: {error}"))?;
            return Ok(());
        }
    }
    let result = if category == "extensions" && params["popup"] == true {
        crate::extensions::extension_popup_launch_data(
            &app.state::<crate::extensions::ExtensionRuntime>().0,
            name,
        )?
    } else if category == "componentextensions" {
        let runtime = &app.state::<crate::extensions::ExtensionRuntime>().0;
        let id = runtime
            .as_array()
            .and_then(|extensions| {
                extensions.iter().find(|extension| {
                    extension.get("kind").and_then(Value::as_str) == Some("componentextension")
                        && extension.get("directoryName").and_then(Value::as_str) == Some(name)
                })
            })
            .and_then(|extension| extension.get("id").and_then(Value::as_str))
            .ok_or_else(|| format!("Componentextension {name} is unavailable"))?;
        crate::extensions::extension_popup_launch_data(runtime, id)?
    } else {
        if program["launchable"] != true {
            return Err("This program is not migrated to Tauri yet".to_string());
        }
        let icon = program_icon(&project_root, category, name)?;
        if category == "componentapps" {
            json!({
                "kind": "componentapp",
                "name": name,
                "icon": icon,
                "appPath": PathBuf::from("omniscience")
                    .join(category)
                    .join(name)
                    .join("index.html"),
                "themeSettings": current_theme_settings(&app)?,
            })
        } else if category == "webapps" {
            let health = call_node(Arc::clone(&state.0), "health".to_string(), json!({})).await?;
            let file_server_url = health
                .get("fileServerUrl")
                .and_then(Value::as_str)
                .ok_or_else(|| "Local app server is unavailable".to_string())?;
            json!({
                "kind": "webapp",
                "name": name,
                "url": format!(
                    "{}/{}/{}/index.html",
                    file_server_url.trim_end_matches('/'),
                    category,
                    encode_uri_component(name),
                ),
                "icon": icon,
            })
        } else {
            return Err("This program cannot be opened as a window".to_string());
        }
    };
    let name = result
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "Program launch data has no program name".to_string())?;
    let icon = result
        .get("icon")
        .and_then(Value::as_str)
        .map(str::to_string);
    let window_id = PROGRAM_WINDOW_ID.fetch_add(1, Ordering::Relaxed);
    let kind = result
        .get("kind")
        .and_then(Value::as_str)
        .ok_or_else(|| "Program launch data has no program type".to_string())?;

    let need_decoration = !(kind == "componentapp" && name == "power-menu");

    let (label, builder) = if kind == "componentapp" {
        let app_path = result
            .get("appPath")
            .and_then(Value::as_str)
            .ok_or_else(|| "Program launch data has no componentapp path".to_string())?;
        let theme_settings = result
            .get("themeSettings")
            .ok_or_else(|| "Node.js sidecar returned no theme settings".to_string())?;
        let script =
            component_app_init_script(name, &params, theme_settings, name == "windows-settings")?;
        let is_power_menu = name == "power-menu";
        let label = format!("component-{window_id}");
        #[cfg(target_os = "windows")]
        let script = if is_power_menu {
            script
        } else {
            format!(
                "{script}\n{}",
                program_taskbar::taskbar_icon_initialization_script(icon.as_deref())?
            )
        };

        let builder = WebviewWindowBuilder::new(
            &app,
            label.clone(),
            WebviewUrl::App(PathBuf::from(app_path)),
        )
        .title(name)
        .devtools(true)
        .initialization_script(script)
        .on_new_window(popup_window_handler(app.clone(), icon.clone()));

        #[cfg(target_os = "windows")]
        let builder = if is_power_menu {
            builder
        } else {
            builder.visible(false)
        };

        let builder = if is_power_menu {
            configure_overlay_builder(builder, below_panel_bounds(*geometry)).focused(true)
        } else {
            let (width, height) = match name {
                "windows-settings" => (1120.0, 800.0),
                "settings" => (800.0, 640.0),
                "open-windows" => (1000.0, 720.0),
                _ => (400.0, 190.0),
            };
            builder
                .inner_size(width, height)
                .center()
                .decorations(false)
                .transparent(true)
        };
        (label, builder)
    } else {
        let is_extension_popup = kind == "extension_popup";
        let is_componentextension = kind == "componentextension";
        let webview_url = if is_extension_popup {
            let url = result
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| "Node.js sidecar returned no extension popup URL".to_string())?;
            WebviewUrl::External(
                url.parse()
                    .map_err(|error| format!("Extension popup has an invalid URL: {error}"))?,
            )
        } else {
            let url = result
                .get("url")
                .and_then(Value::as_str)
                .ok_or_else(|| "Program launch data has no program URL".to_string())?
                .parse()
                .map_err(|error| format!("Program launch data has an invalid URL: {error}"))?;
            WebviewUrl::External(url)
        };
        let label = if is_extension_popup {
            format!("program-extension-{window_id}")
        } else if is_componentextension {
            format!("program-componentextension-{window_id}")
        } else {
            format!("program-{window_id}")
        };
        let theme_settings = current_theme_settings(&app)?;
        let target = if is_extension_popup {
            "extensions"
        } else if is_componentextension {
            "componentextensions"
        } else {
            "webapps"
        };
        let initialization_script = window_chrome_initialization_script(&theme_settings, target)?;
        #[cfg(target_os = "windows")]
        let initialization_script = format!(
            "{initialization_script}\n{}",
            program_taskbar::taskbar_icon_initialization_script(icon.as_deref())?
        );
        let width = result
            .get("width")
            .and_then(Value::as_f64)
            .unwrap_or(1000.0);
        let height = result
            .get("height")
            .and_then(Value::as_f64)
            .unwrap_or(720.0);
        let builder = WebviewWindowBuilder::new(&app, label.clone(), webview_url)
            .title(name)
            .devtools(true)
            .inner_size(width, height)
            .center()
            .decorations(false)
            .resizable(false)
            .transparent(true)
            .initialization_script(initialization_script)
            .on_new_window(popup_window_handler(app.clone(), icon.clone()));
        #[cfg(target_os = "windows")]
        let builder = builder.visible(false);
        (label, builder)
    };

    build_managed_program_window(&app, label, builder, name, icon, need_decoration, true)?;
    Ok(())
}
