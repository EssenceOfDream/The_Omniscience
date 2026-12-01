use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
};

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::{
    componentapp::component_app_init_script,
    node::{call_node, runtime_root},
    programs::{encode_uri_component, find_program, list_programs, program_icon},
    state::{ProgramWindowIcons, ProgramWindowRestoreBounds, WorkspaceGeometry},
    theme::{current_theme_settings, window_chrome_initialization_script},
    workspace::below_panel_bounds,
};

use super::{
    super::{
        build_decoration_window, build_root_window, build_underlay_window, close_decoration,
        close_underlay, configure_overlay_builder, root_label, sync_decoration_bounds,
    },
    popup_window_handler,
    program_window_id::PROGRAM_WINDOW_ID,
};

#[cfg(target_os = "windows")]
use super::super::program_taskbar;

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
    let result = if category == "extensions" && params["popup"] == true {
        crate::extensions::extension_popup_launch_data(
            &app.state::<crate::extensions::ExtensionRuntime>().0,
            name,
        )?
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
                program_taskbar::taskbar_icon_initialization_script(&label, icon.as_deref())?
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
        let webview_url = if is_extension_popup {
            let app_path = result
                .get("appPath")
                .and_then(Value::as_str)
                .ok_or_else(|| "Node.js sidecar returned no extension popup path".to_string())?;
            WebviewUrl::App(PathBuf::from(app_path))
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
        } else {
            format!("program-{window_id}")
        };
        let theme_settings = current_theme_settings(&app)?;
        let target = if is_extension_popup {
            "extensions"
        } else {
            "webapps"
        };
        let initialization_script = window_chrome_initialization_script(&theme_settings, target)?;
        #[cfg(target_os = "windows")]
        let initialization_script = format!(
            "{initialization_script}\n{}",
            program_taskbar::taskbar_icon_initialization_script(&label, icon.as_deref())?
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

    // The root owns the acrylic underlay and the content window directly.
    let root = if need_decoration {
        let root_lbl = root_label(&label);
        let root = build_root_window(&app, &root_lbl)
            .map_err(|error| format!("Could not create root for {label}: {error}"))?;
        root.set_title(name)
            .map_err(|error| format!("Could not set taskbar title for {label}: {error}"))?;

        Some(root)
    } else {
        None
    };

    let underlay = if let Some(root) = root.as_ref() {
        match build_underlay_window(&app, &label, root, (0.0, 0.0, 1.0, 1.0)) {
            Ok(underlay) => Some(underlay),
            Err(error) => {
                eprintln!("[underlay] could not create underlay for {label}: {error}");
                None
            }
        }
    } else {
        None
    };
    let builder = if let Some(root) = root.as_ref() {
        match builder.parent(root) {
            Ok(builder) => builder,
            Err(error) => {
                close_underlay(&app, &label);
                let _ = root.close();
                return Err(format!("Could not attach {label} to its owner: {error}"));
            }
        }
    } else {
        builder
    };

    let window = match builder.build() {
        Ok(window) => window,
        Err(error) => {
            close_underlay(&app, &label);
            if let Some(root) = root.as_ref() {
                let _ = root.close();
            }
            return Err(format!("Could not open {label}: {error}"));
        }
    };

    #[cfg(target_os = "windows")]
    if need_decoration {
        let taskbar_window = root
            .as_ref()
            .ok_or_else(|| format!("Taskbar root for {label} is unavailable"))?;
        if let Err(error) = program_taskbar::configure_program_window_taskbar(
            &app,
            taskbar_window,
            &window,
            &label,
            icon.as_deref(),
        ) {
            let _ = window.close();
            close_underlay(&app, &label);
            let _ = taskbar_window.close();
            return Err(error);
        }
        if let Err(error) = taskbar_window.set_skip_taskbar(false) {
            let _ = window.close();
            close_underlay(&app, &label);
            let _ = taskbar_window.close();
            return Err(format!(
                "Could not add {label} to the Explorer taskbar: {error}"
            ));
        }
        if let Err(error) = taskbar_window.show() {
            let _ = window.close();
            close_underlay(&app, &label);
            let _ = taskbar_window.close();
            return Err(format!("Could not show taskbar root for {label}: {error}"));
        }
        if let Err(error) = window.show() {
            let _ = window.close();
            close_underlay(&app, &label);
            let _ = taskbar_window.close();
            return Err(format!("Could not show {label}: {error}"));
        }
        if let Err(error) = window.set_focus() {
            let _ = window.close();
            close_underlay(&app, &label);
            if let Some(root) = root.as_ref() {
                let _ = root.close();
            }
            return Err(format!("Could not focus {label}: {error}"));
        }
    }

    if let Some(icon) = icon {
        app.state::<ProgramWindowIcons>()
            .0
            .lock()
            .map_err(|_| "Program window icon state is unavailable".to_string())?
            .insert(label.clone(), icon);
    }

    // The title window is owned by the content window.
    if need_decoration {
        if let Err(error) = build_decoration_window(&app, &label) {
            eprintln!("[decoration] could not create decoration for {label}: {error}");
        }
    }
    if underlay.is_some() {
        if let Err(error) = super::super::underlay_bounds_monitor::start(app.clone(), label.clone())
        {
            eprintln!("[underlay] could not monitor bounds for {label}: {error}");
        }
    }

    let app_handle = app.clone();
    let window_label = label.clone();
    let has_decoration = need_decoration;
    let root_label_for_event = if need_decoration {
        Some(root_label(&label))
    } else {
        None
    };
    window.on_window_event(move |event| match event {
        WindowEvent::Destroyed => {
            if let Some(icons) = app_handle.try_state::<ProgramWindowIcons>() {
                if let Ok(mut icons) = icons.0.lock() {
                    icons.remove(&window_label);
                }
            }
            if let Some(bounds) = app_handle.try_state::<ProgramWindowRestoreBounds>() {
                if let Ok(mut bounds) = bounds.0.lock() {
                    bounds.remove(&window_label);
                }
            }
            if has_decoration {
                close_decoration(&app_handle, &window_label);
                close_underlay(&app_handle, &window_label);
                if let Some(ref label) = root_label_for_event {
                    if let Some(root) = app_handle.get_webview_window(label) {
                        let _ = root.close();
                    }
                }
            }
            let _ = app_handle.emit("managed-windows-changed", ());
        }
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            if has_decoration {
                if let Err(error) = sync_decoration_bounds(&app_handle, &window_label) {
                    eprintln!("[decoration] sync failed for {window_label}: {error}");
                }
            }
        }
        WindowEvent::Focused(_) => {
            if has_decoration {
                let _ = sync_decoration_bounds(&app_handle, &window_label);
            }
            let _ = app_handle.emit("managed-windows-changed", ());
        }
        _ => {}
    });

    app.emit("managed-windows-changed", ())
        .map_err(|error| format!("Could not notify the workspace: {error}"))?;
    Ok(())
}
