use std::sync::atomic::Ordering;

use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent,
    webview::{NewWindowFeatures, NewWindowResponse},
};
use tauri_plugin_opener::OpenerExt;

use crate::state::{ProgramWindowIcons, ProgramWindowRestoreBounds};
use crate::theme::{current_theme_settings, window_chrome_initialization_script};

use super::{
    super::{
        build_decoration_window, build_root_window, build_underlay_window, close_decoration,
        close_underlay, root_label, sync_decoration_bounds,
    },
    is_supported_popup_url,
    popup_window_id::POPUP_WINDOW_ID,
};

#[cfg(target_os = "windows")]
use super::super::program_taskbar;

pub(super) fn popup_window_handler(
    app: AppHandle,
    fallback_icon: Option<String>,
) -> impl Fn(tauri::Url, NewWindowFeatures) -> NewWindowResponse<tauri::Wry> + Send + 'static {
    move |url, features| {
        if matches!(url.scheme(), "mailto" | "tel") {
            if let Err(error) = app.opener().open_url(url.as_str(), None::<&str>) {
                eprintln!("[popup] could not open external URI {url}: {error}");
            }
            return NewWindowResponse::Deny;
        }

        if !is_supported_popup_url(&url) {
            eprintln!("[popup] blocked unsupported URL: {url}");
            return NewWindowResponse::Deny;
        }

        let theme_settings = match current_theme_settings(&app) {
            Ok(settings) => settings,
            Err(error) => {
                eprintln!("[popup] could not read Omni Theme settings: {error}");
                return NewWindowResponse::Deny;
            }
        };
        let target = if url.path().starts_with("/extensions/") {
            "extensions"
        } else {
            "webapps"
        };
        let initialization_script =
            match window_chrome_initialization_script(&theme_settings, target) {
                Ok(script) => script,
                Err(error) => {
                    eprintln!("[popup] could not prepare Omni Theme: {error}");
                    return NewWindowResponse::Deny;
                }
            };

        let id = POPUP_WINDOW_ID.fetch_add(1, Ordering::Relaxed);
        let label = format!("program-popup-{id}");
        let title = url.host_str().unwrap_or("Popup").to_string();
        let app_handle = app.clone();
        #[cfg(target_os = "windows")]
        let initialization_script =
            match program_taskbar::taskbar_icon_initialization_script(fallback_icon.as_deref()) {
                Ok(icon_script) => format!("{initialization_script}\n{icon_script}"),
                Err(error) => {
                    eprintln!("[popup] could not prepare the taskbar icon: {error}");
                    return NewWindowResponse::Deny;
                }
            };

        // Root для попапа.
        let popup_root_label = root_label(&label);
        let root = match build_root_window(&app, &popup_root_label) {
            Ok(root) => root,
            Err(error) => {
                eprintln!("[popup] could not create root for {label}: {error}");
                return NewWindowResponse::Deny;
            }
        };
        if let Err(error) = root.set_title(&title) {
            eprintln!("[popup] could not set taskbar title for {label}: {error}");
            let _ = root.close();
            return NewWindowResponse::Deny;
        }

        // Подложка создаётся по ссылке на root — root ещё жив.
        let underlay = match build_underlay_window(&app, &label, &root, (0.0, 0.0, 1.0, 1.0)) {
            Ok(underlay) => Some(underlay),
            Err(error) => {
                eprintln!("[popup] could not create underlay for {label}: {error}");
                None
            }
        };

        let builder =
            WebviewWindowBuilder::new(&app, label.clone(), WebviewUrl::External(url.clone()))
                .window_features(features)
                .center()
                .title(title)
                .devtools(true)
                .decorations(false)
                .resizable(true)
                .transparent(true)
                .initialization_script(initialization_script)
                .on_new_window(popup_window_handler(app.clone(), fallback_icon.clone()))
                .on_document_title_changed(|window, title| {
                    if let Err(error) = window.set_title(&title) {
                        eprintln!("[popup] could not update window title: {error}");
                    }
                })
                .parent(&root);

        let builder = match builder {
            Ok(builder) => builder,
            Err(error) => {
                eprintln!("[popup] could not attach popup {label} to its owner: {error}");
                close_underlay(&app, &label);
                let _ = root.close();
                return NewWindowResponse::Deny;
            }
        };

        #[cfg(target_os = "windows")]
        let builder = builder.visible(false);

        match builder.build() {
            Ok(window) => {
                #[cfg(target_os = "windows")]
                if let Err(error) =
                    crate::windows::attach_devtools_shortcut(&app_handle, &window)
                {
                    eprintln!(
                        "[devtools] could not attach popup Ctrl+Shift+I for {label}: {error}"
                    );
                }

                #[cfg(target_os = "windows")]
                if target == "webapps" {
                    if let Err(error) =
                        super::super::extension_context_menu::attach(&app_handle, &window)
                    {
                        eprintln!(
                            "[extensions] could not initialize native context menu for {label}: \
                             {error}"
                        );
                    }
                }

                #[cfg(target_os = "windows")]
                if let Err(error) = program_taskbar::configure_program_window_taskbar(
                    &app_handle,
                    &root,
                    &label,
                    fallback_icon.as_deref(),
                ) {
                    eprintln!("[popup] could not expose {label} in Explorer: {error}");
                    let _ = window.close();
                    close_underlay(&app_handle, &label);
                    let _ = root.close();
                    return NewWindowResponse::Deny;
                }
                #[cfg(target_os = "windows")]
                if let Err(error) = root.set_skip_taskbar(false) {
                    eprintln!("[popup] could not add {label} to the Explorer taskbar: {error}");
                    let _ = window.close();
                    close_underlay(&app_handle, &label);
                    let _ = root.close();
                    return NewWindowResponse::Deny;
                }
                #[cfg(not(target_os = "windows"))]
                if let Err(error) = window.set_skip_taskbar(false) {
                    eprintln!("[popup] could not add {label} to the taskbar: {error}");
                    let _ = window.close();
                    close_underlay(&app_handle, &label);
                    let _ = root.close();
                    return NewWindowResponse::Deny;
                }
                #[cfg(target_os = "windows")]
                if let Err(error) = root.show() {
                    eprintln!("[popup] could not show taskbar root for {label}: {error}");
                    let _ = window.close();
                    close_underlay(&app_handle, &label);
                    let _ = root.close();
                    return NewWindowResponse::Deny;
                }
                #[cfg(target_os = "windows")]
                if let Err(error) = window.show() {
                    eprintln!("[popup] could not show {label}: {error}");
                    let _ = window.close();
                    close_underlay(&app_handle, &label);
                    let _ = root.close();
                    return NewWindowResponse::Deny;
                }
                if let Err(error) = window.set_focus() {
                    eprintln!("[popup] could not focus {label}: {error}");
                    let _ = window.close();
                    close_underlay(&app_handle, &label);
                    let _ = root.close();
                    return NewWindowResponse::Deny;
                }
                if let Some(icon) = fallback_icon.as_ref() {
                    let icons = app_handle.state::<ProgramWindowIcons>();
                    match icons.0.lock() {
                        Ok(mut icons) => {
                            icons.entry(label.clone()).or_insert_with(|| icon.clone());
                        }
                        Err(error) => {
                            eprintln!("[popup] could not store the icon for {label}: {error}");
                            let _ = window.close();
                            close_underlay(&app_handle, &label);
                            let _ = root.close();
                            return NewWindowResponse::Deny;
                        }
                    }
                }

                let event_app = app_handle.clone();
                let window_label = label.clone();
                let root_label_for_event = popup_root_label.clone();
                window.on_window_event(move |event| match event {
                    WindowEvent::Destroyed => {
                        if let Some(icons) = event_app.try_state::<ProgramWindowIcons>() {
                            if let Ok(mut icons) = icons.0.lock() {
                                icons.remove(&window_label);
                            }
                        }
                        if let Some(bounds) = event_app.try_state::<ProgramWindowRestoreBounds>() {
                            if let Ok(mut bounds) = bounds.0.lock() {
                                bounds.remove(&window_label);
                            }
                        }
                        close_decoration(&event_app, &window_label);
                        close_underlay(&event_app, &window_label);
                        if let Some(root_win) = event_app.get_webview_window(&root_label_for_event)
                        {
                            let _ = root_win.close();
                        }
                        if let Err(error) = event_app.emit("managed-windows-changed", ()) {
                            eprintln!(
                                "[popup] could not notify workspace about window changes: {error}"
                            );
                        }
                    }
                    WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                        if let Err(error) = sync_decoration_bounds(&event_app, &window_label) {
                            eprintln!("[popup] decoration sync failed for {window_label}: {error}");
                        }
                    }
                    WindowEvent::Focused(_) => {
                        let _ = sync_decoration_bounds(&event_app, &window_label);
                        if let Err(error) = event_app.emit("managed-windows-changed", ()) {
                            eprintln!(
                                "[popup] could not notify workspace about window changes: {error}"
                            );
                        }
                    }
                    _ => {}
                });

                // Ручка-декорация для попапа.
                if let Err(error) = build_decoration_window(&app_handle, &label) {
                    eprintln!("[popup] could not create decoration for {label}: {error}");
                }
                if underlay.is_some() {
                    if let Err(error) = super::super::underlay_bounds_monitor::start(
                        app_handle.clone(),
                        label.clone(),
                    ) {
                        eprintln!("[popup] could not monitor underlay bounds for {label}: {error}");
                    }
                }

                if let Err(error) = app_handle.emit("managed-windows-changed", ()) {
                    eprintln!("[popup] could not notify workspace about the new window: {error}");
                }
                NewWindowResponse::Create { window }
            }
            Err(error) => {
                eprintln!("[popup] could not create window for {url}: {error}");
                close_underlay(&app_handle, &label);
                let _ = root.close();
                NewWindowResponse::Deny
            }
        }
    }
}
