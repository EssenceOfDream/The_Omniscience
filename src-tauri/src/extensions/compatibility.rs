use std::{
    collections::HashMap,
    sync::Arc,
    sync::atomic::{AtomicU64, Ordering},
};

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use super::{
    ExtensionApiToken, ExtensionContextMenus, ExtensionPorts, ExtensionRuntime,
    dispatch_extension_webview_event, emit_extension_webview_event,
    extension_background_window_label, extension_target_for_webview,
};

static NEXT_EXTENSION_TAB_ID: AtomicU64 = AtomicU64::new(1_000_000);

fn validate_api_token(token: &str, expected: &ExtensionApiToken) -> Result<(), String> {
    if token == expected.0 {
        Ok(())
    } else {
        Err("Extension API request is not authorized".to_string())
    }
}

fn extension_exists(runtime: &ExtensionRuntime, extension_id: &str) -> bool {
    runtime.0.as_array().is_some_and(|extensions| {
        extensions
            .iter()
            .any(|extension| extension.get("id").and_then(Value::as_str) == Some(extension_id))
    })
}

pub(crate) fn extension_has_permission(
    runtime: &ExtensionRuntime,
    extension_id: &str,
    permission: &str,
) -> bool {
    runtime
        .0
        .as_array()
        .and_then(|extensions| {
            extensions
                .iter()
                .find(|extension| extension.get("id").and_then(Value::as_str) == Some(extension_id))
        })
        .and_then(|extension| extension.get("permissions"))
        .and_then(Value::as_array)
        .is_some_and(|permissions| {
            permissions
                .iter()
                .any(|entry| entry.as_str() == Some(permission))
        })
}

fn require_extension_permission(
    runtime: &ExtensionRuntime,
    extension_id: &str,
    permission: &str,
) -> Result<(), String> {
    if !extension_exists(runtime, extension_id) {
        return Err(format!("Extension {extension_id} is unavailable"));
    }
    if !extension_has_permission(runtime, extension_id, permission) {
        return Err(format!(
            "Extension {extension_id} has not requested the {permission} permission"
        ));
    }
    Ok(())
}

fn glob_matches(pattern: &str, value: &str) -> bool {
    let mut remaining = value;
    for (index, part) in pattern.split('*').enumerate() {
        if part.is_empty() {
            continue;
        }
        let Some(position) = remaining.find(part) else {
            return false;
        };
        if index == 0 && !pattern.starts_with('*') && position != 0 {
            return false;
        }
        remaining = &remaining[position + part.len()..];
    }
    pattern.ends_with('*') || remaining.is_empty()
}

pub(crate) fn extension_url_matches_pattern(pattern: &str, url: &tauri::Url) -> bool {
    if pattern == "<all_urls>" {
        return matches!(url.scheme(), "http" | "https" | "file" | "ftp");
    }
    let Some((scheme_pattern, rest)) = pattern.split_once("://") else {
        return false;
    };
    let Some((host_pattern, path_pattern)) = rest.split_once('/') else {
        return false;
    };
    let scheme_matches = scheme_pattern == "*" && matches!(url.scheme(), "http" | "https")
        || scheme_pattern == url.scheme();
    if !scheme_matches {
        return false;
    }
    let hostname = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let host_pattern = host_pattern.to_ascii_lowercase();
    let host_matches = if host_pattern == "*" {
        true
    } else if let Some(suffix) = host_pattern.strip_prefix("*.") {
        hostname == suffix || hostname.ends_with(&format!(".{suffix}"))
    } else {
        hostname == host_pattern
    };
    host_matches && glob_matches(&format!("/{path_pattern}"), url.path())
}

pub(crate) fn extension_has_host_permission(
    runtime: &ExtensionRuntime,
    extension_id: &str,
    url: &tauri::Url,
) -> bool {
    let Some(extension) = runtime.0.as_array().and_then(|extensions| {
        extensions
            .iter()
            .find(|extension| extension.get("id").and_then(Value::as_str) == Some(extension_id))
    }) else {
        return false;
    };
    extension
        .get("hostPermissions")
        .and_then(Value::as_array)
        .is_some_and(|patterns| {
            patterns
                .iter()
                .filter_map(Value::as_str)
                .any(|pattern| extension_url_matches_pattern(pattern, url))
        })
}

fn require_host_permission(
    runtime: &ExtensionRuntime,
    extension_id: &str,
    url: &tauri::Url,
) -> Result<(), String> {
    if extension_has_host_permission(runtime, extension_id, url) {
        Ok(())
    } else {
        Err(format!(
            "Extension {extension_id} does not have host access to {url}"
        ))
    }
}

fn matching_dynamic_scripts(scripts: &Value, url: &tauri::Url) -> Vec<Value> {
    scripts
        .as_array()
        .into_iter()
        .flatten()
        .filter(|script| {
            script
                .get("matches")
                .and_then(Value::as_array)
                .is_some_and(|patterns| {
                    patterns
                        .iter()
                        .filter_map(Value::as_str)
                        .any(|pattern| extension_url_matches_pattern(pattern, url))
                })
        })
        .cloned()
        .collect()
}

fn dispatch_dynamic_content_scripts_update(
    webview: &WebviewWindow,
    extension_id: &str,
    scripts: &Value,
) -> Result<(), String> {
    const EVENT: &str = "extension-dynamic-content-scripts-updated";

    let payload = serde_json::to_string(&json!({
        "extensionId": extension_id,
        "scripts": scripts,
    }))
    .map_err(|error| format!("Could not encode dynamic content scripts: {error}"))?;
    let event = serde_json::to_string(EVENT)
        .map_err(|error| format!("Could not encode dynamic content script event: {error}"))?;

    webview
        .eval(&format!(
            "(()=>{{const payload={payload};const scripts=window.__OMNI_EXTENSION_DYNAMIC_SCRIPTS__||(window.__OMNI_EXTENSION_DYNAMIC_SCRIPTS__={{}});scripts[payload.extensionId]=payload.scripts;window.dispatchEvent(new CustomEvent('__omni_extension_event__',{{detail:{{name:{event},payload}}}}));}})();"
        ))
        .map_err(|error| format!("Could not update dynamic scripts in {}: {error}", webview.label()))
}

fn notify_dynamic_content_scripts(
    app: &AppHandle,
    extension_id: &str,
    scripts: &Value,
    affected_scripts: &Value,
) -> Result<(), String> {
    for (label, webview) in app.webview_windows() {
        if extension_target_for_webview(&label) != "webapps" {
            continue;
        }
        let url = webview
            .url()
            .map_err(|error| format!("Could not read webapp window {label} URL: {error}"))?;
        if matching_dynamic_scripts(affected_scripts, &url).is_empty() {
            continue;
        }
        let scripts = Value::Array(matching_dynamic_scripts(scripts, &url));
        dispatch_dynamic_content_scripts_update(&webview, extension_id, &scripts)?;
    }
    Ok(())
}

fn port_key(extension_id: &str, port_id: &str) -> String {
    format!("{extension_id}:{port_id}")
}

fn numeric_tab_id(label: &str) -> Option<u64> {
    let program_id = label.strip_prefix("program-")?;
    program_id
        .strip_prefix("devtools-")
        .unwrap_or(program_id)
        .parse()
        .ok()
}

fn build_extension_scripting_scripts(
    function_source: Option<String>,
    args: Option<Vec<Value>>,
    file_sources: Option<Vec<String>>,
) -> Result<Vec<String>, String> {
    match (function_source, file_sources) {
        (Some(function_source), None) => {
            let args = serde_json::to_string(&args.unwrap_or_default())
                .map_err(|error| format!("Could not encode script arguments: {error}"))?;
            Ok(vec![format!(
                "window.__omni_extension_script_result__=(()=>{{const fn=({function_source});return fn(...{args});}})()"
            )])
        }
        (None, Some(scripts)) if !scripts.is_empty() => Ok(scripts),
        _ => Err(
            "scripting.executeScript requires exactly one of func or non-empty files".to_string(),
        ),
    }
}

fn extension_page_matches(window: &WebviewWindow, runtime: &ExtensionRuntime, id: &str) -> bool {
    let Some(extension) = runtime.0.as_array().and_then(|extensions| {
        extensions
            .iter()
            .find(|extension| extension.get("id").and_then(Value::as_str) == Some(id))
    }) else {
        return false;
    };
    let category = extension
        .get("resourceCategory")
        .and_then(Value::as_str)
        .unwrap_or("extensions");
    let directory_name = extension
        .get("directoryName")
        .and_then(Value::as_str)
        .unwrap_or(id);
    let label_matches = if category == "componentextensions" {
        window.label().starts_with("program-componentextension-")
    } else {
        window.label().starts_with("program-extension-")
    };
    label_matches
        && window.url().ok().is_some_and(|url| {
            url.path().starts_with(&format!(
                "/{category}/{}/",
                crate::programs::encode_uri_component(directory_name)
            ))
        })
}

#[tauri::command]
pub(crate) async fn extension_runtime_send_message(
    app: AppHandle,
    window: WebviewWindow,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    message: Value,
    message_id: String,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    if !extension_exists(&runtime, &extension_id) {
        return Err(format!("Extension {extension_id} is unavailable"));
    }
    let background = extension_background_window_label(&extension_id);
    let is_backend_injection = message.get("source").and_then(Value::as_str)
        == Some("devtools-page")
        && message.pointer("/payload/type").and_then(Value::as_str)
            == Some("inject-backend-manager");
    if is_backend_injection {
        eprintln!(
            "[extensions] React DevTools backend injection message received: id={message_id}; routing to {background}"
        );
    }
    let background_window = app
        .get_webview_window(&background)
        .ok_or_else(|| format!("Extension background window {background} is not available"))?;
    if is_backend_injection {
        eprintln!("[extensions] React DevTools background webview exists: {background}");
    }
    let sender = json!({
        "tab": numeric_tab_id(window.label()).map(|id| json!({"id": id})),
    });
    let payload = json!({
        "extensionId": extension_id,
        "message": message,
        "messageId": message_id,
        "responseTo": window.label(),
        "sender": sender,
    });
    let payload = serde_json::to_string(&payload)
        .map_err(|error| format!("Could not encode extension message: {error}"))?;
    background_window
        .eval(&format!(
            "(()=>{{const payload={payload};const receive=window.__omniExtensionReceiveRuntimeMessage;if(typeof receive==='function'){{receive(payload);return;}}const pending=window.__omniExtensionPendingRuntimeMessages||(window.__omniExtensionPendingRuntimeMessages=[]);pending.push(payload);}})()"
        ))
        .map_err(|error| format!("Could not send message to extension background: {error}"))?;
    if is_backend_injection {
        eprintln!(
            "[extensions] React DevTools backend injection message handed to {background}"
        );
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn extension_runtime_background_ready(
    window: WebviewWindow,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    api_token: String,
) -> Result<(), String> {
    eprintln!(
        "[extensions] Extension background script load signal received: {extension_id} from {}",
        window.label()
    );
    validate_api_token(&api_token, &token)?;
    if !extension_exists(&runtime, &extension_id) {
        return Err(format!("Extension {extension_id} is unavailable"));
    }
    let expected_label = extension_background_window_label(&extension_id);
    if window.label() != expected_label {
        return Err(format!(
            "Extension background readiness came from unexpected window {}",
            window.label()
        ));
    }
    eprintln!(
        "[extensions] Extension background message receiver ready: {extension_id}"
    );
    Ok(())
}

#[tauri::command]
pub(crate) async fn extension_runtime_respond_message(
    app: AppHandle,
    window: WebviewWindow,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    response_to: String,
    message_id: String,
    response: Value,
    response_is_undefined: bool,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    if !extension_exists(&runtime, &extension_id) {
        return Err(format!("Extension {extension_id} is unavailable"));
    }
    if !window.label().starts_with("program-") {
        return Err(
            "Extension message responses are only available to program windows".to_string(),
        );
    }
    let target = app
        .get_webview_window(&response_to)
        .ok_or_else(|| "Extension message sender is no longer available".to_string())?;
    if !target.label().starts_with("program-") {
        return Err("Extension message responses can only target program windows".to_string());
    }
    if extension_id == "react-devtools" && response_to.starts_with("program-extension-") {
        eprintln!(
            "[extensions] React DevTools background responded to message id={message_id}"
        );
    }
    emit_extension_webview_event(
        &target,
        "extension-runtime-message-response",
        &json!({
            "extensionId": extension_id,
            "messageId": message_id,
            "response": response,
            "responseIsUndefined": response_is_undefined,
        }),
    )
    .map_err(|error| format!("Could not return extension message response: {error}"))
}

#[tauri::command]
pub(crate) async fn extension_tabs_create(
    app: AppHandle,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    url: String,
    active: Option<bool>,
    api_token: String,
) -> Result<Value, String> {
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "tabs")?;
    let url =
        tauri::Url::parse(&url).map_err(|error| format!("Invalid extension tab URL: {error}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("Extension tabs can only navigate to HTTP or HTTPS URLs".to_string());
    }
    let id = NEXT_EXTENSION_TAB_ID.fetch_add(1, Ordering::Relaxed);
    let active = active.unwrap_or(true);
    let icon = runtime
        .0
        .as_array()
        .and_then(|extensions| {
            extensions.iter().find(|extension| {
                extension.get("id").and_then(Value::as_str) == Some(&extension_id)
            })
        })
        .and_then(|extension| extension.get("icon"))
        .and_then(Value::as_str)
        .map(str::to_string);
    crate::windows::open_extension_tab_window(&app, id, url.clone(), active, icon)?;
    Ok(json!({
        "id": id,
        "url": url.as_str(),
        "active": active,
        "status": "loading",
    }))
}

#[tauri::command]
pub(crate) async fn extension_tabs_update(
    app: AppHandle,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    tab_id: u64,
    active: Option<bool>,
    api_token: String,
) -> Result<Value, String> {
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "tabs")?;
    let window = app
        .get_webview_window(&format!("program-{tab_id}"))
        .ok_or_else(|| format!("Extension tab {tab_id} does not exist"))?;
    if active.unwrap_or(false) {
        window
            .set_focus()
            .map_err(|error| format!("Could not activate extension tab {tab_id}: {error}"))?;
    }
    let url = window
        .url()
        .map_err(|error| format!("Could not read extension tab URL: {error}"))?;
    Ok(json!({ "id": tab_id, "url": url.as_str(), "active": active.unwrap_or(false) }))
}

#[tauri::command]
pub(crate) async fn extension_tabs_send_message(
    app: AppHandle,
    window: WebviewWindow,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    tab_id: u64,
    message: Value,
    message_id: String,
    frame_id: Option<u64>,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "tabs")?;
    let label = format!("program-{tab_id}");
    let target = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("Extension tab {tab_id} does not exist"))?;
    let target_url = target
        .url()
        .map_err(|error| format!("Could not read extension tab URL: {error}"))?;
    require_host_permission(&runtime, &extension_id, &target_url)?;
    emit_extension_webview_event(
        &target,
        "extension-tab-message",
        &json!({
            "extensionId": extension_id,
            "message": message,
            "messageId": message_id,
            "responseTo": window.label(),
            "frameId": frame_id,
            "sender": { "tab": { "id": tab_id } },
        }),
    )
    .map_err(|error| format!("Could not send message to extension tab {tab_id}: {error}"))
}

#[tauri::command]
pub(crate) async fn extension_tabs_query(
    app: AppHandle,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    query_info: Option<Value>,
    api_token: String,
) -> Result<Value, String> {
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "tabs")?;
    let url_patterns = query_info
        .as_ref()
        .and_then(|query| query.get("url"))
        .map(|patterns| {
            if let Some(pattern) = patterns.as_str() {
                vec![pattern.to_string()]
            } else {
                patterns
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            }
        })
        .unwrap_or_default();
    let mut tabs = Vec::new();
    for (label, window) in app.webview_windows() {
        let Some(tab_id) = numeric_tab_id(&label) else {
            continue;
        };
        let url = window
            .url()
            .map_err(|error| format!("Could not read tab {tab_id} URL: {error}"))?;
        if !url_patterns.is_empty()
            && !url_patterns
                .iter()
                .any(|pattern| extension_url_matches_pattern(pattern, &url))
        {
            continue;
        }
        let title = window
            .title()
            .map_err(|error| format!("Could not read tab {tab_id} title: {error}"))?;
        let active = window
            .is_focused()
            .map_err(|error| format!("Could not read tab {tab_id} focus state: {error}"))?;
        tabs.push(json!({
            "id": tab_id,
            "url": url.as_str(),
            "title": title,
            "status": "complete",
            "active": active,
        }));
    }
    Ok(json!(tabs))
}

#[tauri::command]
pub(crate) async fn extension_scripting_execute(
    app: AppHandle,
    node: State<'_, crate::node::NodeBridge>,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    tab_id: u64,
    function_source: Option<String>,
    files: Option<Vec<String>>,
    args: Option<Vec<Value>>,
    api_token: String,
) -> Result<Value, String> {
    let is_backend_manager = files.as_ref().is_some_and(|files| {
        files
            .iter()
            .any(|file| file.trim_start_matches('/').ends_with("backendManager.js"))
    });
    if is_backend_manager {
        eprintln!(
            "[extensions] React DevTools backendManager execution requested: extension={extension_id}, tab={tab_id}"
        );
    }
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "scripting")?;
    let window = app
        .get_webview_window(&format!("program-{tab_id}"))
        .ok_or_else(|| format!("Extension tab {tab_id} does not exist"))?;
    let url = window
        .url()
        .map_err(|error| format!("Could not read extension tab URL: {error}"))?;
    require_host_permission(&runtime, &extension_id, &url)?;
    let file_sources = match (&function_source, &files) {
        (Some(_), None) => None,
        (None, Some(files)) if !files.is_empty() => {
            let extension = runtime
                .0
                .as_array()
                .and_then(|extensions| {
                    extensions.iter().find(|extension| {
                        extension.get("id").and_then(Value::as_str) == Some(&extension_id)
                    })
                })
                .ok_or_else(|| format!("Extension {extension_id} is unavailable"))?;
            let directory_name = extension
                .get("directoryName")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("Extension {extension_id} has no resource directory"))?;
            let category = extension
                .get("resourceCategory")
                .and_then(Value::as_str)
                .unwrap_or("extensions");
            let mut sources = Vec::with_capacity(files.len());
            for file in files {
                let resource_path = file.trim_start_matches('/');
                let source = crate::node::call_node(
                    Arc::clone(&node.0),
                    "get-extension-resource".to_string(),
                    json!({
                        "directoryName": directory_name,
                        "category": category,
                        "path": resource_path,
                    }),
                )
                .await?
                .as_str()
                .ok_or_else(|| format!("Extension resource {file} is not valid text"))?
                .to_string();
                sources.push(source);
            }
            Some(sources)
        }
        _ => {
            return Err(
                "scripting.executeScript requires exactly one of func or non-empty files"
                    .to_string(),
            );
        }
    };
    let scripts = build_extension_scripting_scripts(function_source, args, file_sources)?;
    for script in scripts {
        let script = if is_backend_manager {
            format!(
                "{script}\n;console.info('[extensions] React DevTools backendManager script executed on tab {tab_id}')"
            )
        } else {
            script
        };
        window
            .eval(&script)
            .map_err(|error| format!("Could not execute extension script: {error}"))?;
    }
    if is_backend_manager {
        eprintln!("[extensions] React DevTools backendManager eval queued for tab {tab_id}");
    }
    Ok(json!([]))
}

#[tauri::command]
pub(crate) async fn extension_scripting_register_content_scripts(
    app: AppHandle,
    node: State<'_, crate::node::NodeBridge>,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    scripts: Vec<Value>,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "scripting")?;
    let extension = runtime
        .0
        .as_array()
        .and_then(|extensions| {
            extensions.iter().find(|extension| {
                extension.get("id").and_then(Value::as_str) == Some(&extension_id)
            })
        })
        .ok_or_else(|| format!("Extension {extension_id} is unavailable"))?;
    let directory_name = extension
        .get("directoryName")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Extension {extension_id} has no resource directory"))?;
    let category = extension
        .get("resourceCategory")
        .and_then(Value::as_str)
        .unwrap_or("extensions");
    let host_permissions = extension
        .get("hostPermissions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut registered_scripts = Vec::with_capacity(scripts.len());
    for script in scripts {
        let id = script
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| "Registered content script requires an id".to_string())?;
        let matches = script
            .get("matches")
            .and_then(Value::as_array)
            .filter(|matches| {
                !matches.is_empty()
                    && matches.iter().all(|pattern| {
                        pattern.as_str().is_some_and(|pattern| {
                            host_permissions.iter().any(|permission| {
                                permission.as_str() == Some("<all_urls>")
                                    || permission.as_str() == Some(pattern)
                            })
                        })
                    })
            })
            .ok_or_else(|| {
                format!("Registered content script {id} has invalid or unauthorized matches")
            })?;
        let run_at = script
            .get("runAt")
            .and_then(Value::as_str)
            .unwrap_or("document_idle");
        if !matches!(run_at, "document_start" | "document_end" | "document_idle") {
            return Err(format!(
                "Registered content script {id} has an invalid runAt"
            ));
        }
        let world = script
            .get("world")
            .and_then(Value::as_str)
            .unwrap_or("ISOLATED");
        if world != "ISOLATED" && world != "MAIN" {
            return Err(format!(
                "Registered content script {id} has an invalid world"
            ));
        }
        let files = script
            .get("js")
            .and_then(Value::as_array)
            .filter(|files| !files.is_empty())
            .ok_or_else(|| format!("Registered content script {id} requires js files"))?;
        let mut sources = Vec::with_capacity(files.len());
        for file in files {
            let file = file
                .as_str()
                .ok_or_else(|| format!("Registered content script {id} has an invalid file"))?;
            let source = crate::node::call_node(
                Arc::clone(&node.0),
                "get-extension-resource".to_string(),
                json!({
                    "directoryName": directory_name,
                    "category": category,
                    "path": file.trim_start_matches('/'),
                }),
            )
            .await?
            .as_str()
            .ok_or_else(|| format!("Registered content script file {file} is not valid text"))?
            .to_string();
            sources.push(source);
        }
        registered_scripts.push(json!({
            "id": id,
            "matches": matches,
            "runAt": run_at,
            "world": world,
            "js": sources,
        }));
    }

    let scripts = Value::Array(registered_scripts);
    crate::extensions::set_dynamic_extension_content_scripts(&extension_id, scripts.clone())?;
    notify_dynamic_content_scripts(&app, &extension_id, &scripts, &scripts)
}

#[tauri::command]
pub(crate) async fn extension_scripting_unregister_content_scripts(
    app: AppHandle,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    ids: Option<Vec<String>>,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "scripting")?;
    let current = crate::extensions::dynamic_extension_content_scripts()?;
    let existing = current
        .get(&extension_id)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let affected_scripts = Value::Array(existing.clone());
    let retained = match ids {
        Some(ids) => existing
            .into_iter()
            .filter(|script| {
                !script
                    .get("id")
                    .and_then(Value::as_str)
                    .is_some_and(|id| ids.iter().any(|requested| requested == id))
            })
            .collect(),
        None => Vec::new(),
    };
    let scripts = Value::Array(retained);
    crate::extensions::set_dynamic_extension_content_scripts(&extension_id, scripts.clone())?;
    notify_dynamic_content_scripts(&app, &extension_id, &scripts, &affected_scripts)
}

#[tauri::command]
pub(crate) async fn extension_scripting_insert_css(
    app: AppHandle,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    extension_id: String,
    tab_id: u64,
    css: String,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "scripting")?;
    let window = app
        .get_webview_window(&format!("program-{tab_id}"))
        .ok_or_else(|| format!("Extension tab {tab_id} does not exist"))?;
    let url = window
        .url()
        .map_err(|error| format!("Could not read extension tab URL: {error}"))?;
    require_host_permission(&runtime, &extension_id, &url)?;
    let css = serde_json::to_string(&css)
        .map_err(|error| format!("Could not encode extension CSS: {error}"))?;
    let extension_id = serde_json::to_string(&extension_id)
        .map_err(|error| format!("Could not encode extension id: {error}"))?;
    window
        .eval(&format!(
            "(()=>{{const style=document.createElement('style');style.dataset.omniExtension={extension_id};style.textContent={css};(document.head||document.documentElement).appendChild(style);}})();",
        ))
        .map_err(|error| format!("Could not insert extension CSS: {error}"))
}

#[tauri::command]
pub(crate) async fn extension_context_menus_create(
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    menus: State<'_, ExtensionContextMenus>,
    extension_id: String,
    item: Value,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "contextMenus")?;
    let id = item
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "Extension context menu items require an id".to_string())?;
    if item.get("title").and_then(Value::as_str).is_none() {
        return Err("Extension context menu items require a title".to_string());
    }
    let mut menus = menus
        .0
        .lock()
        .map_err(|_| "Extension context menu state is unavailable".to_string())?;
    let items = menus.entry(extension_id.clone()).or_default();
    if let Some(existing) = items
        .iter_mut()
        .find(|existing| existing.get("id").and_then(Value::as_str) == Some(id))
    {
        *existing = item;
    } else {
        items.push(item);
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn extension_context_menus_remove(
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    menus: State<'_, ExtensionContextMenus>,
    extension_id: String,
    item_id: String,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    require_extension_permission(&runtime, &extension_id, "contextMenus")?;
    let mut menus = menus
        .0
        .lock()
        .map_err(|_| "Extension context menu state is unavailable".to_string())?;
    if let Some(items) = menus.get_mut(&extension_id) {
        items.retain(|item| item.get("id").and_then(Value::as_str) != Some(item_id.as_str()));
    }
    Ok(())
}

pub(crate) fn dispatch_context_menu_click(
    app: &AppHandle,
    window_label: &str,
    extension_id: &str,
    info: Value,
) -> Result<(), String> {
    let background = extension_background_window_label(extension_id);
    let tab = numeric_tab_id(window_label).map(|id| json!({ "id": id }));
    let background_window = app
        .get_webview_window(&background)
        .ok_or_else(|| format!("Extension background {extension_id} is unavailable"))?;
    dispatch_extension_webview_event(
        &background_window,
        "extension-context-menu-clicked",
        &json!({ "extensionId": extension_id, "info": info, "tab": tab }),
    )
    .map_err(|error| format!("Could not dispatch extension context menu click: {error}"))
}

#[tauri::command]
pub(crate) async fn extension_runtime_connect(
    app: AppHandle,
    window: WebviewWindow,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    ports: State<'_, ExtensionPorts>,
    extension_id: String,
    port_id: String,
    name: String,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    if !extension_exists(&runtime, &extension_id) {
        return Err(format!("Extension {extension_id} is unavailable"));
    }
    let key = port_key(&extension_id, &port_id);
    ports
        .0
        .lock()
        .map_err(|_| "Extension port state is unavailable".to_string())?
        .insert(key, window.label().to_string());

    let sender = json!({
        "tab": numeric_tab_id(window.label()).map(|id| json!({ "id": id })),
    });
    let message = json!({
        "extensionId": extension_id,
        "portId": port_id,
        "name": name,
        "sender": sender,
    });
    for (label, webview) in app.webview_windows() {
        if label == extension_background_window_label(&extension_id) {
            let _ = webview.emit("extension-runtime-connect", message.clone());
            continue;
        }
        if !label.starts_with("program-extension-")
            && !label.starts_with("program-componentextension-")
        {
            continue;
        }
        let is_matching_extension_page = extension_page_matches(&webview, &runtime, &extension_id);
        if is_matching_extension_page {
            let _ = webview.emit("extension-runtime-connect", message.clone());
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn extension_runtime_port_message(
    app: AppHandle,
    window: WebviewWindow,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    ports: State<'_, ExtensionPorts>,
    extension_id: String,
    port_id: String,
    message: Value,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    let key = port_key(&extension_id, &port_id);
    let sender = ports
        .0
        .lock()
        .map_err(|_| "Extension port state is unavailable".to_string())?
        .get(&key)
        .cloned()
        .ok_or_else(|| "Extension port is disconnected".to_string())?;
    let event = json!({
        "extensionId": extension_id,
        "portId": port_id,
        "message": message,
    });
    if window.label() == sender {
        for (label, webview) in app.webview_windows() {
            if label == sender {
                continue;
            }
            if label == extension_background_window_label(&extension_id)
                || extension_page_matches(&webview, &runtime, &extension_id)
            {
                let _ = webview.emit("extension-runtime-port-message", event.clone());
            }
        }
    } else {
        let target = app
            .get_webview_window(&sender)
            .ok_or_else(|| "Extension port sender is no longer available".to_string())?;
        emit_extension_webview_event(&target, "extension-runtime-port-message", &event)
            .map_err(|error| format!("Could not route extension port message: {error}"))?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn extension_runtime_disconnect(
    app: AppHandle,
    window: WebviewWindow,
    token: State<'_, ExtensionApiToken>,
    runtime: State<'_, ExtensionRuntime>,
    ports: State<'_, ExtensionPorts>,
    extension_id: String,
    port_id: String,
    api_token: String,
) -> Result<(), String> {
    validate_api_token(&api_token, &token)?;
    let key = port_key(&extension_id, &port_id);
    let sender = ports
        .0
        .lock()
        .map_err(|_| "Extension port state is unavailable".to_string())?
        .remove(&key);
    let event = json!({ "extensionId": extension_id, "portId": port_id });
    if let Some(sender) = sender {
        if let Some(target) = app.get_webview_window(&sender) {
            let _ =
                emit_extension_webview_event(&target, "extension-runtime-port-disconnect", &event);
        }
    }
    for (label, webview) in app.webview_windows() {
        if label == extension_background_window_label(&extension_id)
            || extension_page_matches(&webview, &runtime, &extension_id)
        {
            let _ = webview.emit("extension-runtime-port-disconnect", event.clone());
        }
    }
    let _ = window;
    Ok(())
}

pub(crate) fn new_extension_context_menus() -> ExtensionContextMenus {
    ExtensionContextMenus(std::sync::Mutex::new(HashMap::new()))
}

pub(crate) fn new_extension_ports() -> ExtensionPorts {
    ExtensionPorts(std::sync::Mutex::new(HashMap::new()))
}

#[cfg(test)]
mod tests {
    use super::{
        build_extension_scripting_scripts, extension_has_host_permission, glob_matches,
        matching_dynamic_scripts, numeric_tab_id,
    };
    use crate::extensions::ExtensionRuntime;
    use serde_json::json;
    use tauri::Url;

    #[test]
    fn tab_ids_include_the_inspected_tab_for_devtools_windows() {
        assert_eq!(numeric_tab_id("program-23"), Some(23));
        assert_eq!(numeric_tab_id("program-devtools-23"), Some(23));
        assert_eq!(numeric_tab_id("program-devtools-not-a-tab"), None);
        assert_eq!(numeric_tab_id("program-extension-react-devtools"), None);
    }

    #[test]
    fn host_permissions_match_scheme_subdomains_and_paths() {
        let runtime = ExtensionRuntime(json!([{
            "id": "sample",
            "hostPermissions": ["https://*.example.com/private/*", "http://localhost/*"],
        }]));

        assert!(extension_has_host_permission(
            &runtime,
            "sample",
            &Url::parse("https://example.com/private/settings").unwrap(),
        ));
        assert!(extension_has_host_permission(
            &runtime,
            "sample",
            &Url::parse("https://api.example.com/private/settings").unwrap(),
        ));
        assert!(!extension_has_host_permission(
            &runtime,
            "sample",
            &Url::parse("http://api.example.com/private/settings").unwrap(),
        ));
        assert!(!extension_has_host_permission(
            &runtime,
            "sample",
            &Url::parse("https://api.example.com/public/settings").unwrap(),
        ));
        assert!(!extension_has_host_permission(
            &runtime,
            "missing",
            &Url::parse("https://example.com/private/settings").unwrap(),
        ));
    }

    #[test]
    fn glob_match_requires_exact_prefix_and_suffix() {
        assert!(glob_matches("/private/*", "/private/settings"));
        assert!(!glob_matches("/private/*", "/public/settings"));
        assert!(!glob_matches(
            "/private/index.html",
            "/private/index.html/extra"
        ));
    }

    #[test]
    fn scripting_file_sources_remain_separate_and_ordered() {
        let scripts = build_extension_scripting_scripts(
            None,
            None,
            Some(vec![
                "window.firstScript = true;".to_string(),
                "window.secondScript = true;".to_string(),
            ]),
        )
        .unwrap();

        assert_eq!(
            scripts,
            ["window.firstScript = true;", "window.secondScript = true;"]
        );
    }

    #[test]
    fn dynamic_script_updates_only_include_scripts_matching_the_webview_url() {
        let scripts = json!([
            {
                "id": "soundcloud",
                "matches": ["https://soundcloud.com/*"],
                "js": ["window.soundcloudHook = true;"],
            },
            {
                "id": "example",
                "matches": ["https://*.example.com/*"],
                "js": ["window.exampleHook = true;"],
            },
        ]);
        let url = Url::parse("https://soundcloud.com/discover").unwrap();

        let matched = matching_dynamic_scripts(&scripts, &url);

        assert_eq!(matched.len(), 1);
        assert_eq!(matched[0]["id"], "soundcloud");
    }
}
