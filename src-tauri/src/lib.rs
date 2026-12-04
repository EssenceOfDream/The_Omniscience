pub(crate) mod componentapp;
pub(crate) mod componentapp_power;
pub(crate) mod componentextension;
pub(crate) mod desktop;
pub(crate) mod extensions;
pub(crate) mod node;
pub(crate) mod programs;
pub(crate) mod state;
pub(crate) mod theme;
pub(crate) mod windows;
pub(crate) mod workspace;

#[cfg(not(debug_assertions))]
pub(crate) mod embedded_runtime {
    include!(concat!(env!("OUT_DIR"), "/embedded_runtime.rs"));
}

pub(crate) mod componentapp_backends {
    include!(concat!(env!("OUT_DIR"), "/componentapp_backends.rs"));
}

pub(crate) mod componentextension_backends {
    include!(concat!(env!("OUT_DIR"), "/componentextension_backends.rs"));
}

#[cfg(target_os = "windows")]
pub(crate) mod windows_drag;

use serde_json::json;
use tauri::{
    Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, Wry, webview::PageLoadEvent,
};

use crate::{
    componentapp::componentapp_request,
    componentextension::componentextension_request,
    desktop::{get_file_icons, show_desktop_context_menu, start_file_drag, trash_path},
    extensions::{
        EXTENSION_INIT_SCRIPT, ExtensionApiToken, ExtensionRuntime,
        build_extension_initialization_script, extension_background_window_label,
        extension_context_menus_create, extension_context_menus_remove, extension_runtime_connect,
        extension_runtime_background_ready, extension_runtime_disconnect, extension_runtime_port_message,
        extension_runtime_respond_message, extension_runtime_send_message,
        extension_scripting_execute, extension_scripting_insert_css,
        extension_scripting_register_content_scripts,
        extension_scripting_unregister_content_scripts, extension_storage_get,
        extension_storage_set, extension_tabs_create, extension_tabs_query,
        extension_tabs_send_message, extension_tabs_update, extension_target_for_webview,
        new_extension_context_menus, new_extension_ports, read_extension_storage_for_app,
    },
    node::{NodeBridge, node_request, request_node, start_node_bridge},
    state::{
        ControlsCrossMode, DesktopContextMenuState, ProgramWindowDecorationsReady,
        ProgramWindowIcons, ProgramWindowRestoreBounds, ProgramWindowTaskbarIcons,
        ThemeSettingsState, WorkspaceGeometry,
    },
    theme::{
        current_theme_settings, default_theme_settings, normalize_theme_settings, update_theme,
        window_chrome_initialization_script,
    },
    windows::{
        close_overview, decoration_close, decoration_go_back, decoration_go_forward,
        decoration_minimize, decoration_navigate, decoration_ready, decoration_reload,
        decoration_start_move, decoration_start_resize, decoration_state,
        decoration_toggle_maximize, get_program_window_settings, list_program_windows,
        manage_program_window, open_overview, open_program, open_program_devtools,
        open_window_settings, prepare_native_window_drag, prepare_program_window_drag,
        reload_program_window, set_program_taskbar_icon, set_program_window_bounds,
        set_program_window_layer, toggle_overview,
    },
    workspace::{
        configure_workspace_windows, set_controls_cross_mode, start_native_workspace_window_setup,
        start_workspace_position_watchdog,
    },
};

#[cfg(target_os = "windows")]
fn configure_webview2_devtools_protocol() -> Result<(u16, String), String> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))
        .map_err(|error| format!("Could not reserve a local WebView2 DevTools port: {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("Could not read the WebView2 DevTools port: {error}"))?
        .port();
    drop(listener);

    let dev_port = std::env::var("OMNISCIENCE_DEV_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|port| *port != 0)
        .unwrap_or(1420);
    let allowed_origins = format!("http://tauri.localhost,http://127.0.0.1:{dev_port}");
    let arguments = format!(
        "--autoplay-policy=no-user-gesture-required \
         --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
         --remote-debugging-address=127.0.0.1 \
         --remote-debugging-port={port} \
         --remote-allow-origins={allowed_origins}"
    );
    let existing = std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default();
    let combined = if existing.trim().is_empty() {
        arguments
    } else {
        format!("{} {arguments}", existing.trim())
    };
    unsafe {
        std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", &combined);
    }
    Ok((port, combined))
}

pub(crate) fn webview_window_builder<'a, M>(
    manager: &'a M,
    label: impl Into<String>,
    url: WebviewUrl,
) -> WebviewWindowBuilder<'a, Wry, M>
where
    M: Manager<Wry> + 'a,
{
    let builder = WebviewWindowBuilder::new(manager, label, url).devtools(false);
    #[cfg(target_os = "windows")]
    let builder = builder.additional_browser_args(
        &std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").unwrap_or_default(),
    );
    builder
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "windows")]
    let (devtools_protocol_port, webview2_browser_arguments) =
        match configure_webview2_devtools_protocol() {
            Ok(configuration) => configuration,
            Err(error) => {
                eprintln!("[devtools] {error}");
                (0, String::new())
            }
        };
    #[cfg(not(target_os = "windows"))]
    let devtools_protocol_port = 0;
    let mut context = tauri::generate_context!();
    #[cfg(target_os = "windows")]
    for window in &mut context.config_mut().app.windows {
        window.additional_browser_args = Some(webview2_browser_arguments.clone());
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .setup(move |app| {
            app.manage(crate::state::DevToolsProtocolPort(
                devtools_protocol_port,
            ));
            let mut runtime = start_node_bridge(app.handle()).map_err(std::io::Error::other)?;
            let extension_data = request_node(&mut runtime, "get-extension-runtime", json!({}))
                .map_err(std::io::Error::other)?;
            let extension_api_token = uuid::Uuid::new_v4().to_string();
            let extension_script = build_extension_initialization_script(
                &extension_data,
                &extension_api_token,
            )
                .map_err(std::io::Error::other)?;
            app.manage(ExtensionApiToken(extension_api_token));
            app.manage(crate::extensions::ExtensionRuntime(extension_data.clone()));
            app.manage(NodeBridge(std::sync::Arc::new(std::sync::Mutex::new(
                runtime,
            ))));
            app.manage(new_extension_context_menus());
            app.manage(new_extension_ports());
            let has_omni_theme = extension_data
                .as_array()
                .map(|extensions| {
                    extensions.iter().any(|extension| {
                        extension.get("id").and_then(serde_json::Value::as_str)
                            == Some("omni-theme")
                    })
                })
                .unwrap_or(false);
            EXTENSION_INIT_SCRIPT
                .set(extension_script.clone())
                .map_err(|_| {
                std::io::Error::other("Chromium extensions were already initialized")
            })?;
            let theme_settings = if has_omni_theme {
                let stored_settings = read_extension_storage_for_app(app.handle(), "omni-theme")
                    .map_err(std::io::Error::other)?;
                normalize_theme_settings(&stored_settings).map_err(std::io::Error::other)?
            } else {
                default_theme_settings()
            };
            app.manage(ThemeSettingsState(std::sync::Mutex::new(theme_settings)));
            if let Some(extensions) = extension_data.as_array() {
                for extension in extensions {
                    let Some(id) = extension.get("id").and_then(serde_json::Value::as_str) else {
                        continue;
                    };
                    let Some(resource_base) = extension
                        .get("resourceBaseUrl")
                        .and_then(serde_json::Value::as_str)
                    else {
                        continue;
                    };
                    if extension
                        .get("background")
                        .map(serde_json::Value::is_null)
                        .unwrap_or(true)
                    {
                        continue;
                    }
                    let mut background_url = tauri::Url::parse(&format!(
                        "{}/extension-background.html",
                        resource_base.trim_end_matches('/'),
                    ))
                    .map_err(|error| {
                        std::io::Error::other(format!(
                            "Extension {id} has an invalid background host URL: {error}"
                        ))
                    })?;
                    background_url
                        .query_pairs_mut()
                        .append_pair("extension", id);
                    let label = extension_background_window_label(id);
                    webview_window_builder(
                        app,
                        label,
                        WebviewUrl::External(background_url),
                    )
                    .title(format!("Extension background: {id}"))
                    .visible(false)
                    .skip_taskbar(true)
                    .initialization_script(
                        extension_script.replace("__OMNI_TARGET__", "\"background\""),
                    )
                    .build()
                    .map_err(|error| {
                        std::io::Error::other(format!(
                            "Could not start background for extension {id}: {error}"
                        ))
                    })?;
                }
            }
            app.manage(ProgramWindowIcons(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )));
            app.manage(ProgramWindowRestoreBounds(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )));
            app.manage(ProgramWindowTaskbarIcons(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )));
            app.manage(ProgramWindowDecorationsReady(std::sync::Mutex::new(
                std::collections::HashSet::new(),
            )));
            app.manage(DesktopContextMenuState(std::sync::Mutex::new(
                serde_json::Value::Null,
            )));
            app.manage(ControlsCrossMode(std::sync::Mutex::new(false)));
            let geometry = configure_workspace_windows(app).map_err(std::io::Error::other)?;
            app.manage(geometry);
            #[cfg(target_os = "windows")]
            for (label, window) in app.webview_windows() {
                if label.starts_with("root-")
                    || label.starts_with("underlay-")
                    || label.starts_with("program-devtools-")
                    || label.starts_with("extension-background-")
                {
                    continue;
                }
                if let Err(error) =
                    crate::windows::extension_context_menu::attach(&app.handle(), &window)
                {
                    eprintln!(
                        "[devtools] could not attach context menu to {label}: {error}"
                    );
                }
            }
            Ok(())
        })
        .on_page_load(|webview, payload| {
            if payload.event() != PageLoadEvent::Finished {
                return;
            }

            let target = extension_target_for_webview(webview.label());
            let theme_settings = match current_theme_settings(webview.app_handle()) {
                Ok(settings) => settings,
                Err(error) => {
                    eprintln!(
                        "[extensions] could not load page settings for {}: {error}",
                        webview.label()
                    );
                    return;
                }
            };
            let script = match window_chrome_initialization_script(&theme_settings, target) {
                Ok(script) => script,
                Err(error) => {
                    eprintln!(
                        "[extensions] could not prepare page initialization for {}: {error}",
                        webview.label()
                    );
                    return;
                }
            };
            if let Err(error) = webview.eval(script) {
                eprintln!(
                    "[extensions] could not initialize webview {}: {error}",
                    webview.label()
                );
            }
            if let Some(tab_id) = webview
                .label()
                .strip_prefix("program-")
                .and_then(|value| value.parse::<u64>().ok())
            {
                if let Some(runtime) = webview.app_handle().try_state::<ExtensionRuntime>() {
                    if let Some(extensions) = runtime.0.as_array() {
                        let tab_url = webview.url().map(|url| url.to_string()).unwrap_or_default();
                        for extension in extensions {
                            let Some(extension_id) =
                                extension.get("id").and_then(serde_json::Value::as_str)
                            else {
                                continue;
                            };
                            if extension
                                .get("background")
                                .map(serde_json::Value::is_null)
                                .unwrap_or(true)
                            {
                                continue;
                            }
                            let background = extension_background_window_label(extension_id);
                            if let Err(error) = webview.app_handle().emit_to(
                                &background,
                                "extension-tabs-updated",
                                json!({
                                    "extensionId": extension_id,
                                    "tabId": tab_id,
                                    "changeInfo": { "status": "complete" },
                                    "tab": { "id": tab_id, "url": tab_url },
                                }),
                            ) {
                                eprintln!(
                                    "[extensions] could not notify {extension_id} about tab load: {error}"
                                );
                            }
                            if let Err(error) = webview.app_handle().emit_to(
                                &background,
                                "extension-tabs-activated",
                                json!({
                                    "extensionId": extension_id,
                                    "tabId": tab_id,
                                    "windowId": 1,
                                }),
                            ) {
                                eprintln!(
                                    "[extensions] could not notify {extension_id} about tab activation: {error}"
                                );
                            }
                        }
                    }
                }
            }
        })
        .on_menu_event(|app, event| {
            let Some(action) = event.id().as_ref().strip_prefix("desktop-context:") else {
                return;
            };
            let Some(state) = app.try_state::<DesktopContextMenuState>() else {
                eprintln!("[desktop] context menu state is unavailable");
                return;
            };
            let context = match state.0.lock() {
                Ok(mut context) => std::mem::replace(&mut *context, serde_json::Value::Null),
                Err(_) => {
                    eprintln!("[desktop] context menu state lock is unavailable");
                    return;
                }
            };
            if let Err(error) = app.emit_to(
                "desktop",
                "desktop-context-menu-action",
                json!({ "action": action, "context": context }),
            ) {
                eprintln!("[desktop] could not dispatch context menu action: {error}");
            }
        })
        .invoke_handler(tauri::generate_handler![
            node_request,
            extension_storage_get,
            extension_storage_set,
            extension_runtime_send_message,
            extension_runtime_background_ready,
            extension_runtime_connect,
            extension_runtime_port_message,
            extension_runtime_respond_message,
            extension_runtime_disconnect,
            extension_tabs_create,
            extension_tabs_update,
            extension_tabs_query,
            extension_tabs_send_message,
            extension_scripting_execute,
            extension_scripting_register_content_scripts,
            extension_scripting_unregister_content_scripts,
            extension_scripting_insert_css,
            extension_context_menus_create,
            extension_context_menus_remove,
            set_controls_cross_mode,
            start_file_drag,
            get_file_icons,
            trash_path,
            show_desktop_context_menu,
            componentapp_request,
            componentextension_request,
            toggle_overview,
            open_overview,
            close_overview,
            open_program,
            update_theme,
            list_program_windows,
            manage_program_window,
            set_program_taskbar_icon,
            set_program_window_bounds,
            prepare_native_window_drag,
            prepare_program_window_drag,
            open_window_settings,
            get_program_window_settings,
            set_program_window_layer,
            reload_program_window,
            open_program_devtools,
            decoration_minimize,
            decoration_toggle_maximize,
            decoration_close,
            decoration_go_back,
            decoration_go_forward,
            decoration_reload,
            decoration_navigate,
            decoration_start_move,
            decoration_start_resize,
            decoration_state,
            decoration_ready,
        ])
        .build(context)
        .expect("error while building tauri application");

    app.run(|app, event| {
        #[cfg(target_os = "windows")]
        if matches!(&event, RunEvent::Exit) {
            if let Err(error) = windows::reset_panel_docks() {
                eprintln!("[workspace] failed to reset Windows panel work area: {error}");
            }
        }
        if matches!(&event, RunEvent::Ready) {
            let geometry = *app.state::<WorkspaceGeometry>();
            start_native_workspace_window_setup(app.clone());
            start_workspace_position_watchdog(app.clone(), geometry.taskbar_height);
        }
    });
}
