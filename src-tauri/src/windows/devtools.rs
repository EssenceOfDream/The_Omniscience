use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
};

use serde_json::{json, Value};
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, CallDevToolsProtocolMethodCompletedHandler,
    DevToolsProtocolEventReceivedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    },
};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_I, VK_MENU, VK_SHIFT},
};

use crate::theme::{current_theme_settings, window_chrome_initialization_script};

type Subscriptions = HashMap<(String, String), i64>;

static SUBSCRIPTIONS: OnceLock<Mutex<Subscriptions>> = OnceLock::new();

fn subscriptions() -> &'static Mutex<Subscriptions> {
    SUBSCRIPTIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn inspector_label(target_label: &str) -> Result<String, String> {
    let safe_target = target_label
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '-'
            }
        })
        .collect::<String>();
    let label = format!("program-devtools-{safe_target}");
    if label.len() > 200 {
        return Err("The inspected window label is too long".to_string());
    }
    Ok(label)
}

fn validate_inspector_target(window: &WebviewWindow, target_label: &str) -> Result<(), String> {
    let expected_label = inspector_label(target_label)?;
    if window.label() != expected_label {
        return Err("CDP access is limited to the matching Omni DevTools window".to_string());
    }
    Ok(())
}

fn is_inspectable_target_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 200
        && !label.starts_with("root-")
        && !label.starts_with("underlay-")
        && !label.starts_with("decoration-")
        && !label.starts_with("program-extension-background-")
        && !label.starts_with("program-componentextension-background-")
}

fn get_inspectable_target(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    if !is_inspectable_target_label(label) {
        return Err(format!("Window {label} cannot be inspected"));
    }
    app.get_webview_window(label)
        .ok_or_else(|| format!("Window {label} is no longer open"))
}

fn wide_string(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn attach_shortcut(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    let app = app.clone();
    let target_label = window.label().to_string();
    let access_error_label = target_label.clone();
    window
        .with_webview(move |webview| {
            let event_app = app.clone();
            let event_target_label = target_label.clone();
            let opening = Arc::new(AtomicBool::new(false));
            let event_opening = opening.clone();
            let handler =
                AcceleratorKeyPressedEventHandler::create(Box::new(move |_controller, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let mut event_kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                    let mut virtual_key = 0;
                    unsafe {
                        args.KeyEventKind(&mut event_kind)?;
                        args.VirtualKey(&mut virtual_key)?;
                    }
                    let is_inspect_shortcut = matches!(
                        event_kind,
                        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                            | COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                    ) && virtual_key == u32::from(VK_I.0)
                        && unsafe { GetKeyState(VK_CONTROL.0.into()) } < 0
                        && unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0
                        && unsafe { GetKeyState(VK_MENU.0.into()) } >= 0;
                    if !is_inspect_shortcut {
                        return Ok(());
                    }

                    unsafe { args.SetHandled(true)? };
                    if event_opening.swap(true, Ordering::AcqRel) {
                        return Ok(());
                    }
                    let app = event_app.clone();
                    let target_label = event_target_label.clone();
                    let opening = event_opening.clone();
                    tauri::async_runtime::spawn(async move {
                        let result = open_program_devtools(app, target_label.clone()).await;
                        opening.store(false, Ordering::Release);
                        if let Err(error) = result {
                            eprintln!(
                                "[devtools] could not open inspector for {target_label}: {error}"
                            );
                        }
                    });
                    Ok(())
                }));
            let mut token = 0;
            if let Err(error) = unsafe {
                webview
                    .controller()
                    .add_AcceleratorKeyPressed(&handler, &mut token)
            } {
                eprintln!("[devtools] could not attach Ctrl+Shift+I to {target_label}: {error}");
            }
        })
        .map_err(|error| format!("Could not access WebView2 for {access_error_label}: {error}"))
}

fn emit_cdp_response(
    app: &AppHandle,
    target_label: &str,
    request_id: &str,
    result: Result<Value, String>,
) {
    let inspector_label = match inspector_label(target_label) {
        Ok(label) => label,
        Err(error) => {
            eprintln!("[devtools] could not resolve inspector window: {error}");
            return;
        }
    };
    let payload = match result {
        Ok(result) => json!({ "requestId": request_id, "result": result }),
        Err(error) => json!({ "requestId": request_id, "error": error }),
    };
    if let Err(error) = app.emit_to(inspector_label, "omni-devtools:cdp-response", payload) {
        eprintln!("[devtools] could not deliver CDP response: {error}");
    }
}

fn emit_cdp_error(app: &AppHandle, target_label: &str, event_name: &str, error: &str) {
    let inspector_label = match inspector_label(target_label) {
        Ok(label) => label,
        Err(label_error) => {
            eprintln!("[devtools] could not resolve inspector window: {label_error}");
            return;
        }
    };
    if let Err(emit_error) = app.emit_to(
        inspector_label,
        "omni-devtools:cdp-error",
        json!({ "method": event_name, "error": error }),
    ) {
        eprintln!("[devtools] could not deliver CDP subscription error: {emit_error}");
    }
}

fn validate_event_name(event_name: &str) -> Result<(), String> {
    let mut parts = event_name.split('.');
    let domain = parts.next().unwrap_or_default();
    let event = parts.next().unwrap_or_default();
    if parts.next().is_some()
        || domain.is_empty()
        || event.is_empty()
        || !domain
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
        || !event
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err("Invalid CDP event name".to_string());
    }
    Ok(())
}

fn register_subscription(
    app: AppHandle,
    target_label: String,
    event_name: String,
    webview: tauri::webview::PlatformWebview,
) -> Result<(), String> {
    let key = (target_label.clone(), event_name.clone());
    if subscriptions()
        .lock()
        .map_err(|_| "CDP subscription state is unavailable".to_string())?
        .contains_key(&key)
    {
        return Ok(());
    }

    let core_webview = unsafe { webview.controller().CoreWebView2() }
        .map_err(|error| format!("Could not access WebView2 for {target_label}: {error}"))?;
    let wide_event = wide_string(&event_name);
    let receiver =
        unsafe { core_webview.GetDevToolsProtocolEventReceiver(PCWSTR(wide_event.as_ptr())) }
            .map_err(|error| format!("Could not subscribe to {event_name}: {error}"))?;

    let event_app = app.clone();
    let event_target_label = target_label.clone();
    let event_name_for_callback = event_name.clone();
    let handler =
        DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut raw_params = PWSTR::null();
            unsafe { args.ParameterObjectAsJson(&mut raw_params) }?;
            let raw_params = take_pwstr(raw_params);
            let params = match serde_json::from_str::<Value>(&raw_params) {
                Ok(params) => params,
                Err(error) => {
                    eprintln!(
                        "[devtools] invalid JSON for CDP event {event_name_for_callback}: {error}"
                    );
                    return Ok(());
                }
            };
            let inspector_label = match inspector_label(&event_target_label) {
                Ok(label) => label,
                Err(error) => {
                    eprintln!("[devtools] could not resolve inspector window: {error}");
                    return Ok(());
                }
            };
            if let Err(error) = event_app.emit_to(
                inspector_label,
                "omni-devtools:cdp-event",
                json!({ "method": event_name_for_callback, "params": params }),
            ) {
                eprintln!("[devtools] could not deliver CDP event: {error}");
            }
            Ok(())
        }));

    let mut token = 0;
    unsafe {
        receiver
            .add_DevToolsProtocolEventReceived(&handler, &mut token)
            .map_err(|error| format!("Could not subscribe to {event_name}: {error}"))?;
    }

    subscriptions()
        .lock()
        .map_err(|_| "CDP subscription state is unavailable".to_string())?
        .insert(key, token);
    Ok(())
}

pub(crate) fn clear_subscriptions(app: &AppHandle, target_label: &str) -> Result<(), String> {
    let removed = {
        let mut subscriptions = subscriptions()
            .lock()
            .map_err(|_| "CDP subscription state is unavailable".to_string())?;
        let keys = subscriptions
            .keys()
            .filter(|(target, _)| target == target_label)
            .cloned()
            .collect::<Vec<_>>();
        keys.into_iter()
            .filter_map(|key| subscriptions.remove(&key).map(|token| (key.1, token)))
            .collect::<Vec<_>>()
    };

    let Some(target) = app.get_webview_window(target_label) else {
        return Ok(());
    };
    if removed.is_empty() {
        return Ok(());
    }
    let target_name = target_label.to_string();
    target
        .with_webview(move |webview| {
            let result = (|| {
                let core_webview = unsafe { webview.controller().CoreWebView2() }
                    .map_err(|error| error.to_string())?;
                let mut errors = Vec::new();
                for (event_name, token) in removed {
                    let event = wide_string(&event_name);
                    match unsafe {
                        core_webview.GetDevToolsProtocolEventReceiver(PCWSTR(event.as_ptr()))
                    } {
                        Ok(receiver) => {
                            if let Err(error) =
                                unsafe { receiver.remove_DevToolsProtocolEventReceived(token) }
                            {
                                errors.push(error.to_string());
                            }
                        }
                        Err(error) => errors.push(error.to_string()),
                    }
                }
                if errors.is_empty() {
                    Ok(())
                } else {
                    Err(format!(
                        "Could not remove all CDP event handlers: {}",
                        errors.join("; ")
                    ))
                }
            })();
            if let Err(error) = result {
                eprintln!(
                    "[devtools] could not clear CDP subscriptions for {target_name}: {error}"
                );
            }
        })
        .map_err(|error| format!("Could not access WebView2 for {target_label}: {error}"))
}

#[tauri::command]
pub(crate) async fn open_program_devtools(app: AppHandle, label: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open_program_devtools_sync(app, label))
        .await
        .map_err(|error| format!("Could not start Omni DevTools: {error}"))?
}

fn open_program_devtools_sync(app: AppHandle, label: String) -> Result<(), String> {
    let target_label = label;
    let target = get_inspectable_target(&app, &target_label)?;
    let label = inspector_label(&target_label)?;
    if let Some(window) = app.get_webview_window(&label) {
        if window
            .is_minimized()
            .map_err(|error| format!("Could not read DevTools window state: {error}"))?
        {
            window
                .unminimize()
                .map_err(|error| format!("Could not restore DevTools window: {error}"))?;
        }
        window
            .show()
            .and_then(|_| window.set_focus())
            .map_err(|error| format!("Could not focus DevTools window: {error}"))?;
        return Ok(());
    }

    let target_title = target
        .title()
        .map_err(|error| format!("Could not read target window title: {error}"))?;
    let title = format!("Omni DevTools — {target_title}");
    let target_url = target
        .url()
        .map_err(|error| format!("Could not read target window URL: {error}"))?
        .to_string();
    let bootstrap = format!(
        "window.__OMNI_DEVTOOLS__ = {{targetLabel: {}, targetTitle: {}, targetUrl: {}}};",
        serde_json::to_string(&target_label).map_err(|error| error.to_string())?,
        serde_json::to_string(&target_title).map_err(|error| error.to_string())?,
        serde_json::to_string(&target_url).map_err(|error| error.to_string())?,
    );
    let theme_settings = current_theme_settings(&app)?;
    let panel_registry = r#"(()=>{const panels=window.__OMNI_DEVTOOLS_PANELS__||(window.__OMNI_DEVTOOLS_PANELS__=[]);window.omniDevTools={registerPanel(panel){if(!panel||typeof panel.id!=='string'||!/^[a-zA-Z0-9_-]{1,48}$/.test(panel.id)||typeof panel.title!=='string'||typeof panel.mount!=='function')throw new Error('Invalid Omni DevTools panel');if(panels.some(item=>item.id===panel.id))throw new Error('Omni DevTools panel id is already registered: '+panel.id);panels.push(panel);window.dispatchEvent(new Event('__omni-devtools-panels-changed'));let active=true;return()=>{if(!active)return;active=false;const index=panels.indexOf(panel);if(index!==-1)panels.splice(index,1);window.dispatchEvent(new Event('__omni-devtools-panels-changed'));};}};})();"#;
    let initialization_script = format!(
        "{bootstrap}{panel_registry}{}",
        window_chrome_initialization_script(&theme_settings, "devtools")?
    );
    let builder = WebviewWindowBuilder::new(
        &app,
        label.clone(),
        WebviewUrl::App(PathBuf::from("devtools.html")),
    )
    .title(&title)
    .inner_size(1280.0, 820.0)
    .center()
    .decorations(false)
    .resizable(true)
    .transparent(true)
    .shadow(false)
    .focused(true)
    .initialization_script(initialization_script);
    #[cfg(target_os = "windows")]
    let builder = builder.visible(false);

    let window =
        super::build_managed_program_window(&app, label, builder, &title, None, true, true)?;
    let cleanup_app = app.clone();
    let cleanup_target = target_label.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            if let Err(error) = clear_subscriptions(&cleanup_app, &cleanup_target) {
                eprintln!("[devtools] could not clear subscriptions for {cleanup_target}: {error}");
            }
        }
    });
    let close_inspector_app = app.clone();
    let close_inspector_label = inspector_label(&target_label)?;
    target.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            if let Some(inspector) = close_inspector_app.get_webview_window(&close_inspector_label)
            {
                if let Err(error) = inspector.close() {
                    eprintln!("[devtools] could not close inspector with its target: {error}");
                }
            }
        }
    });
    Ok(())
}

#[tauri::command]
pub(crate) fn devtools_cdp_command(
    app: AppHandle,
    window: WebviewWindow,
    target_label: String,
    request_id: String,
    method: String,
    params: Value,
) -> Result<(), String> {
    validate_inspector_target(&window, &target_label)?;
    let target = get_inspectable_target(&app, &target_label)?;
    if request_id.is_empty() || request_id.len() > 128 {
        return Err("Invalid CDP request ID".to_string());
    }
    if method.len() > 128 || validate_event_name(&method).is_err() {
        return Err("Invalid CDP method name".to_string());
    }
    if !params.is_object() {
        return Err("CDP parameters must be an object".to_string());
    }

    let method_json = method;
    let params_json = params.to_string();
    let method_wide = wide_string(&method_json);
    let params_wide = wide_string(&params_json);
    let callback_app = app.clone();
    let callback_target = target_label.clone();
    let callback_request_id = request_id.clone();
    target
        .with_webview(move |webview| {
            let core_webview = match unsafe { webview.controller().CoreWebView2() } {
                Ok(core_webview) => core_webview,
                Err(error) => {
                    emit_cdp_response(
                        &callback_app,
                        &callback_target,
                        &callback_request_id,
                        Err(format!("Could not access WebView2: {error}")),
                    );
                    return;
                }
            };

            let callback_app_for_result = callback_app.clone();
            let callback_target_for_result = callback_target.clone();
            let callback_request_for_result = callback_request_id.clone();
            let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                move |status, result| {
                    let response = status.map_err(|error| error.to_string()).and_then(|()| {
                        serde_json::from_str::<Value>(&result)
                            .map_err(|error| format!("Invalid CDP response JSON: {error}"))
                    });
                    emit_cdp_response(
                        &callback_app_for_result,
                        &callback_target_for_result,
                        &callback_request_for_result,
                        response,
                    );
                    Ok(())
                },
            ));

            if let Err(error) = unsafe {
                core_webview.CallDevToolsProtocolMethod(
                    PCWSTR(method_wide.as_ptr()),
                    PCWSTR(params_wide.as_ptr()),
                    &handler,
                )
            } {
                emit_cdp_response(
                    &callback_app,
                    &callback_target,
                    &callback_request_id,
                    Err(format!("Could not call CDP method {method_json}: {error}")),
                );
            }
        })
        .map_err(|error| format!("Could not access WebView2 for {target_label}: {error}"))
}

#[tauri::command]
pub(crate) fn devtools_cdp_subscribe(
    app: AppHandle,
    window: WebviewWindow,
    target_label: String,
    event_name: String,
) -> Result<(), String> {
    validate_inspector_target(&window, &target_label)?;
    validate_event_name(&event_name)?;
    let target = get_inspectable_target(&app, &target_label)?;
    let callback_app = app.clone();
    let callback_target = target_label.clone();
    let callback_event = event_name.clone();
    target
        .with_webview(move |webview| {
            if let Err(error) = register_subscription(
                callback_app.clone(),
                callback_target.clone(),
                callback_event.clone(),
                webview,
            ) {
                emit_cdp_error(&callback_app, &callback_target, &callback_event, &error);
            }
        })
        .map_err(|error| format!("Could not access WebView2: {error}"))
}

#[cfg(test)]
mod tests {
    use super::{inspector_label, is_inspectable_target_label, validate_event_name};

    #[test]
    fn inspector_window_labels_are_tauri_safe_and_bounded() {
        assert_eq!(
            inspector_label("program-42").unwrap(),
            "program-devtools-program-42"
        );
        assert_eq!(
            inspector_label("component:42").unwrap(),
            "program-devtools-component-42"
        );
        assert!(inspector_label(&"x".repeat(200)).is_err());
    }

    #[test]
    fn app_and_omni_devtools_windows_can_be_inspected_but_internal_windows_cannot() {
        assert!(is_inspectable_target_label("desktop"));
        assert!(is_inspectable_target_label("panel"));
        assert!(is_inspectable_target_label("program-42"));
        assert!(is_inspectable_target_label("program-devtools-program-42"));
        assert!(is_inspectable_target_label("component-42"));
        assert!(!is_inspectable_target_label("root-program-42"));
        assert!(!is_inspectable_target_label("underlay-program-42"));
        assert!(!is_inspectable_target_label(
            "program-extension-background-demo"
        ));
    }

    #[test]
    fn cdp_event_names_require_a_domain_and_method() {
        assert!(validate_event_name("Runtime.consoleAPICalled").is_ok());
        assert!(validate_event_name("Runtime").is_err());
        assert!(validate_event_name("Runtime.consoleAPICalled.extra").is_err());
        assert!(validate_event_name("Runtime.console API").is_err());
    }
}
