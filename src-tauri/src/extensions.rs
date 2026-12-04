use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use serde_json::{Value, json};
use tauri::{Emitter, WebviewWindow};

mod compatibility;
mod storage;
pub(crate) use compatibility::{
    dispatch_context_menu_click, extension_context_menus_create, extension_context_menus_remove,
    extension_has_host_permission, extension_has_permission, extension_runtime_connect,
    extension_runtime_background_ready, extension_runtime_disconnect, extension_runtime_port_message,
    extension_runtime_respond_message, extension_runtime_send_message, extension_scripting_execute,
    extension_scripting_insert_css, extension_scripting_register_content_scripts,
    extension_scripting_unregister_content_scripts, extension_tabs_create, extension_tabs_query,
    extension_tabs_send_message, extension_tabs_update, extension_url_matches_pattern,
    new_extension_context_menus, new_extension_ports,
};
pub(crate) use storage::{
    extension_storage_get, extension_storage_set, read_extension_storage_for_app,
};

pub(crate) struct ExtensionRuntime(pub(crate) Value);
pub(crate) struct ExtensionApiToken(pub(crate) String);
pub(crate) struct ExtensionContextMenus(pub(crate) Mutex<HashMap<String, Vec<Value>>>);
pub(crate) struct ExtensionPorts(pub(crate) Mutex<HashMap<String, String>>);

pub(crate) static EXTENSION_INIT_SCRIPT: OnceLock<String> = OnceLock::new();
static DYNAMIC_CONTENT_SCRIPTS: OnceLock<Mutex<HashMap<String, Value>>> = OnceLock::new();
const EXTENSION_RUNTIME_TEMPLATE: &str = include_str!("extension-runtime.js");

pub(crate) fn dynamic_extension_content_scripts() -> Result<Value, String> {
    let scripts = DYNAMIC_CONTENT_SCRIPTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| "Dynamic extension scripts are unavailable".to_string())?;
    Ok(Value::Object(
        scripts
            .iter()
            .map(|(id, entries)| (id.clone(), entries.clone()))
            .collect(),
    ))
}

pub(crate) fn set_dynamic_extension_content_scripts(
    extension_id: &str,
    scripts: Value,
) -> Result<(), String> {
    DYNAMIC_CONTENT_SCRIPTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| "Dynamic extension scripts are unavailable".to_string())?
        .insert(extension_id.to_string(), scripts);
    Ok(())
}

pub(crate) fn extension_background_window_label(extension_id: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut label =
        String::with_capacity("program-extension-background-".len() + extension_id.len() * 2);
    label.push_str("program-extension-background-");
    for byte in extension_id.bytes() {
        label.push(HEX[(byte >> 4) as usize] as char);
        label.push(HEX[(byte & 0x0f) as usize] as char);
    }
    label
}

pub(crate) fn list_extensions(runtime: &Value) -> Result<Value, String> {
    let extensions = runtime
        .as_array()
        .ok_or_else(|| "Chromium extension configuration must be an array".to_string())?;
    let entries = extensions
        .iter()
        .map(|extension| {
            let string_field = |field: &str| {
                extension
                    .get(field)
                    .and_then(Value::as_str)
                    .ok_or_else(|| format!("Chromium extension configuration has no {field}"))
            };
            let id = string_field("id")?;
            let title = string_field("title")?;
            let name = string_field("name")?;
            let version = string_field("version")?;
            let description = string_field("description")?;
            let icon = extension
                .get("icon")
                .ok_or_else(|| "Chromium extension configuration has no icon".to_string())?;
            let popup = extension
                .get("popup")
                .ok_or_else(|| "Chromium extension configuration has no popup".to_string())?;

            Ok(serde_json::json!({
                "id": id,
                "extensionId": id,
                "programId": if extension.get("kind").and_then(Value::as_str) == Some("componentextension") {
                    format!("componentextensions:{}", extension.get("directoryName").and_then(Value::as_str).unwrap_or(id))
                } else {
                    format!("extensions:{id}")
                },
                "title": title,
                "name": name,
                "type": extension.get("kind").and_then(Value::as_str).unwrap_or("extension"),
                "kind": extension.get("kind").and_then(Value::as_str).unwrap_or("extension"),
                "launchable": popup.as_str().is_some_and(|path| !path.is_empty())
                    || (extension.get("hasAction").and_then(Value::as_bool) == Some(true)
                        && extension
                            .get("background")
                            .is_some_and(|background| !background.is_null())),
                "version": version,
                "description": description,
                "icon": icon,
            }))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Value::Array(entries))
}

pub(crate) fn extension_popup_launch_data(
    runtime: &Value,
    extension_id: &str,
) -> Result<Value, String> {
    let extensions = runtime
        .as_array()
        .ok_or_else(|| "Chromium extension configuration must be an array".to_string())?;
    let extension = extensions
        .iter()
        .find(|extension| extension.get("id").and_then(Value::as_str) == Some(extension_id))
        .ok_or_else(|| format!("Extension {extension_id} is unavailable"))?;
    let name = extension
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Extension {extension_id} has no name"))?;
    let category = extension
        .get("resourceCategory")
        .and_then(Value::as_str)
        .unwrap_or("extensions");
    let directory_name = extension
        .get("directoryName")
        .and_then(Value::as_str)
        .unwrap_or(extension_id);
    let componentextension = category == "componentextensions";
    let popup = extension
        .get("popup")
        .and_then(Value::as_str)
        .filter(|popup| !popup.is_empty())
        .or_else(|| componentextension.then_some("index.html"))
        .ok_or_else(|| format!("Extension {name} has no action popup"))?;
    let icon = extension
        .get("icon")
        .ok_or_else(|| format!("Extension {name} has no icon metadata"))?;
    let resource_base = extension
        .get("resourceBaseUrl")
        .and_then(Value::as_str)
        .ok_or_else(|| format!("Extension {name} has no resource server URL"))?
        .trim_end_matches('/');
    let mut popup_url = tauri::Url::parse(resource_base)
        .map_err(|error| format!("Extension {name} has an invalid resource server URL: {error}"))?;
    popup_url
        .path_segments_mut()
        .map_err(|_| format!("Could not prepare popup URL for extension {name}"))?
        .pop_if_empty()
        .extend([category, directory_name])
        .extend(popup.split('/'));

    Ok(serde_json::json!({
        "kind": if componentextension { "componentextension" } else { "extension_popup" },
        "name": name,
        "icon": icon,
        "url": popup_url.as_str(),
        "width": if componentextension { 900 } else { 360 },
        "height": if componentextension { 700 } else { 600 },
    }))
}

pub(crate) fn devtools_extension_descriptors(runtime: &Value) -> Result<Value, String> {
    let extensions = runtime
        .as_array()
        .ok_or_else(|| "Chromium extension configuration must be an array".to_string())?;
    let mut descriptors = Vec::new();
    for extension in extensions {
        let Some(page) = extension.get("devtoolsPage").and_then(Value::as_str) else {
            continue;
        };
        let id = extension
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "DevTools extension has no id".to_string())?;
        let name = extension
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("DevTools extension {id} has no name"))?;
        let resource_base = extension
            .get("resourceBaseUrl")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("DevTools extension {id} has no resource server URL"))?;
        let category = extension
            .get("resourceCategory")
            .and_then(Value::as_str)
            .unwrap_or("extensions");
        let directory_name = extension
            .get("directoryName")
            .and_then(Value::as_str)
            .unwrap_or(id);
        let mut start_page = tauri::Url::parse(resource_base).map_err(|error| {
            format!("DevTools extension {id} has an invalid resource URL: {error}")
        })?;
        let mut path_segments = start_page
            .path_segments_mut()
            .map_err(|_| format!("Could not prepare DevTools page URL for extension {id}"))?;
        path_segments
            .pop_if_empty()
            .extend([category, directory_name])
            .extend(page.split('/'));
        drop(path_segments);
        start_page
            .query_pairs_mut()
            .append_pair("__omniscience_devtools_extension", "1");
        let hosts_policy = extension
            .get("hostPermissions")
            .and_then(Value::as_array)
            .filter(|permissions| !permissions.is_empty())
            .map(|permissions| {
                json!({
                    "runtimeAllowedHosts": permissions.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>(),
                    "runtimeBlockedHosts": [],
                })
            });
        descriptors.push(json!({
            "startPage": start_page.as_str(),
            "name": name,
            "exposeExperimentalAPIs": false,
            "allowFileAccess": false,
            "hostsPolicy": hosts_policy,
        }));
    }
    Ok(Value::Array(descriptors))
}

pub(crate) fn extension_target_for_webview(label: &str) -> &'static str {
    if label.starts_with("program-extension-background-") {
        "background"
    } else if label.starts_with("program-devtools-") {
        "devtools"
    } else if label.starts_with("program-componentextension-") {
        "componentextensions"
    } else if label.starts_with("component-") {
        "componentapps"
    } else if label.starts_with("program-extension-") {
        "extensions"
    } else if label.starts_with("program-") {
        "webapps"
    } else {
        "shell"
    }
}

pub(crate) fn webview_supports_extension_context_menus(label: &str) -> bool {
    matches!(
        extension_target_for_webview(label),
        "webapps" | "componentapps" | "extensions" | "componentextensions"
    )
}

pub(crate) fn extension_injects_into_url(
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
    if extension
        .get("targets")
        .and_then(|targets| targets.get("webapps"))
        .and_then(Value::as_bool)
        != Some(true)
    {
        return false;
    }

    ["preloads", "contentScripts"].into_iter().any(|field| {
        extension
            .get(field)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.get("matches").and_then(Value::as_array))
            .flatten()
            .filter_map(Value::as_str)
            .any(|pattern| extension_url_matches_pattern(pattern, url))
    })
}

pub(crate) fn emit_extension_webview_event(
    window: &WebviewWindow,
    event: &str,
    payload: &Value,
) -> Result<(), String> {
    if extension_target_for_webview(window.label()) == "webapps" {
        dispatch_extension_webview_event(window, event, payload)
    } else {
        window
            .emit(event, payload)
            .map_err(|error| format!("Could not emit extension event: {error}"))
    }
}

pub(crate) fn dispatch_extension_webview_event(
    window: &WebviewWindow,
    event: &str,
    payload: &Value,
) -> Result<(), String> {
    let event = serde_json::to_string(event)
        .map_err(|error| format!("Could not encode extension event name: {error}"))?;
    let payload = serde_json::to_string(payload)
        .map_err(|error| format!("Could not encode extension event payload: {error}"))?;
    window
        .eval(&format!(
            "window.dispatchEvent(new CustomEvent('__omni_extension_event__',{{detail:{{name:{event},payload:{payload}}}}}));"
        ))
        .map_err(|error| format!("Could not dispatch extension event to webview: {error}"))
}

pub(crate) fn build_extension_initialization_script(
    extensions: &Value,
    api_token: &str,
) -> Result<String, String> {
    let extension_entries = extensions
        .as_array()
        .ok_or_else(|| "Chromium extension configuration must be an array".to_string())?;
    let mut metadata = extensions.clone();
    let metadata_entries = metadata
        .as_array_mut()
        .ok_or_else(|| "Chromium extension configuration must be an array".to_string())?;
    let mut executors = Vec::new();
    for (extension_index, extension) in extension_entries.iter().enumerate() {
        let metadata_extension = metadata_entries
            .get_mut(extension_index)
            .and_then(Value::as_object_mut)
            .ok_or_else(|| "Chromium extension configuration has an invalid entry".to_string())?;
        let mut sections = Vec::new();
        for section_name in ["preloads", "contentScripts"] {
            let entries = extension
                .get(section_name)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            let mut functions = Vec::new();
            for entry in &entries {
                let sources = entry
                    .get("js")
                    .and_then(Value::as_array)
                    .ok_or_else(|| format!("{section_name} JavaScript sources must be an array"))?;
                let mut source_functions = Vec::new();
                for source in sources {
                    let source = source
                        .as_str()
                        .ok_or_else(|| format!("{section_name} source must be a string"))?;
                    let mut function = String::from("function(chrome,window,document){\n");
                    function.push_str(source);
                    function.push_str("\n}");
                    source_functions.push(function);
                }
                functions.push(format!("[{}]", source_functions.join(",")));
            }
            if let Some(metadata_section) = metadata_extension
                .get_mut(section_name)
                .and_then(Value::as_array_mut)
            {
                for entry in metadata_section {
                    if let Some(entry) = entry.as_object_mut() {
                        entry.remove("js");
                    }
                }
            }
            sections.push(format!("\"{section_name}\":[{}]", functions.join(",")));
        }
        executors.push(format!("{{{}}}", sections.join(",")));
    }

    let extensions = serde_json::to_string(&metadata)
        .map_err(|error| format!("Could not encode Chromium extensions: {error}"))?;
    let api_token = serde_json::to_string(api_token)
        .map_err(|error| format!("Could not encode extension API token: {error}"))?;
    let script = EXTENSION_RUNTIME_TEMPLATE
        .replacen("__OMNI_EXTENSION_CONFIG__", &extensions, 1)
        .replacen(
            "__OMNI_EXTENSION_EXECUTORS__",
            &format!("[{}]", executors.join(",")),
            1,
        )
        .replacen("__OMNI_EXTENSION_API_TOKEN__", &api_token, 1);
    Ok(script)
}

fn is_webapp_storage_window(label: &str, url: &tauri::Url) -> bool {
    let window_id = label
        .strip_prefix("program-popup-")
        .or_else(|| label.strip_prefix("program-"));
    let has_webapp_label = window_id
        .map(|window_id| {
            !window_id.is_empty() && window_id.bytes().all(|byte| byte.is_ascii_digit())
        })
        .unwrap_or(false);

    has_webapp_label && matches!(url.scheme(), "http" | "https")
}

fn is_shell_storage_window(label: &str) -> bool {
    matches!(
        label,
        "desktop" | "panel" | "controls" | "overview" | "window-settings"
    ) || label.starts_with("component-")
        || label.starts_with("decoration-")
}

fn devtools_extension_can_access_storage(runtime: &ExtensionRuntime, extension_id: &str) -> bool {
    runtime.0.as_array().is_some_and(|extensions| {
        extensions.iter().any(|extension| {
            extension.get("id").and_then(Value::as_str) == Some(extension_id)
                && (extension
                    .get("devtoolsPage")
                    .and_then(Value::as_str)
                    .is_some_and(|page| !page.is_empty())
                    || extension
                        .get("targets")
                        .and_then(|targets| targets.get("devtools"))
                        .and_then(Value::as_bool)
                        == Some(true))
        })
    })
}

pub(super) fn validate_extension_storage_window(
    window: &WebviewWindow,
    runtime: &ExtensionRuntime,
    extension_id: &str,
) -> Result<(), String> {
    let label = window.label();
    if is_shell_storage_window(label) {
        return Ok(());
    }
    if label.starts_with("program-devtools-")
        && devtools_extension_can_access_storage(runtime, extension_id)
    {
        return Ok(());
    }

    let url = window
        .url()
        .map_err(|error| format!("Could not read extension storage window URL: {error}"))?;

    if label.starts_with("program-extension-") || label.starts_with("program-componentextension-") {
        if label == extension_background_window_label(extension_id) {
            let url = window
                .url()
                .map_err(|error| format!("Could not read extension background URL: {error}"))?;
            if is_local_extension_resource_host(url.host_str())
                && url.path().ends_with("/extension-background.html")
                && url
                    .query_pairs()
                    .any(|(key, value)| key == "extension" && value == extension_id)
            {
                return Ok(());
            }
            return Err(
                "Extension background cannot access another extension's storage".to_string(),
            );
        }
        let expected_prefix = if extension_id.starts_with("componentextension-") {
            format!(
                "/componentextensions/{}/",
                crate::programs::encode_uri_component(&extension_id["componentextension-".len()..])
            )
        } else {
            format!(
                "/extensions/{}/",
                crate::programs::encode_uri_component(extension_id)
            )
        };
        if !is_local_extension_resource_host(url.host_str())
            || !url.path().starts_with(&expected_prefix)
        {
            return Err("Extension popup cannot access another extension's storage".to_string());
        }

        fn is_local_extension_resource_host(host: Option<&str>) -> bool {
            host.is_some_and(|host| {
                host == "127.0.0.1" || host == "localhost" || host.ends_with(".localhost")
            })
        }
        return Ok(());
    }

    if is_webapp_storage_window(label, &url) {
        return Ok(());
    }

    Err(format!(
        "Extension storage is unavailable to this window (label: {label})"
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        ExtensionRuntime, build_extension_initialization_script, extension_background_window_label,
        devtools_extension_can_access_storage, extension_injects_into_url,
        extension_popup_launch_data, extension_target_for_webview, is_shell_storage_window,
        is_webapp_storage_window, list_extensions,
        webview_supports_extension_context_menus,
    };
    use tauri::Url;

    #[test]
    fn extension_popup_launch_data_uses_validated_runtime_resources() {
        let runtime = serde_json::json!([{
            "id": "sample",
            "name": "Sample",
            "icon": null,
            "popup": "popup.html",
            "resourceBaseUrl": "http://127.0.0.1:12345",
        }]);
        assert_eq!(
            extension_popup_launch_data(&runtime, "sample").unwrap(),
            serde_json::json!({
                "kind": "extension_popup",
                "name": "Sample",
                "icon": null,
                "url": "http://127.0.0.1:12345/extensions/sample/popup.html",
                "width": 360,
                "height": 600,
            })
        );
        assert!(extension_popup_launch_data(&runtime, "missing").is_err());
        let componentextension = serde_json::json!([{
            "id": "componentextension-context-menu",
            "directoryName": "context-menu",
            "resourceCategory": "componentextensions",
            "name": "Context menu",
            "icon": null,
            "popup": null,
            "resourceBaseUrl": "http://127.0.0.1:12345",
        }]);
        assert_eq!(
            extension_popup_launch_data(&componentextension, "componentextension-context-menu")
                .unwrap(),
            serde_json::json!({
                "kind": "componentextension",
                "name": "Context menu",
                "icon": null,
                "url": "http://127.0.0.1:12345/componentextensions/context-menu/index.html",
                "width": 900,
                "height": 700,
            })
        );
        assert!(
            extension_popup_launch_data(
                &serde_json::json!([{
                    "id": "sample",
                    "name": "Sample",
                    "icon": null,
                    "popup": null,
                }]),
                "sample",
            )
            .is_err()
        );
    }

    #[test]
    fn devtools_extensions_become_hosted_extension_descriptors() {
        let descriptors = super::devtools_extension_descriptors(&serde_json::json!([{
            "id": "react-devtools",
            "name": "React Developer Tools",
            "devtoolsPage": "main.html",
            "resourceCategory": "extensions",
            "directoryName": "react-devtools",
            "resourceBaseUrl": "http://ext-0123456789abcdefabcd.localhost:12345",
            "hostPermissions": ["<all_urls>"],
        }]))
        .unwrap();
        assert_eq!(
            descriptors[0]["startPage"],
            "http://ext-0123456789abcdefabcd.localhost:12345/extensions/react-devtools/main.html?__omniscience_devtools_extension=1"
        );
        assert_eq!(descriptors[0]["name"], "React Developer Tools");
        assert_eq!(
            descriptors[0]["hostsPolicy"]["runtimeAllowedHosts"][0],
            "<all_urls>"
        );
    }

    #[test]
    fn devtools_storage_is_scoped_to_extensions_enabled_in_devtools() {
        let runtime = ExtensionRuntime(serde_json::json!([
            {
                "id": "omni-theme",
                "targets": { "devtools": true },
            },
            {
                "id": "react-devtools",
                "devtoolsPage": "main.html",
                "targets": { "devtools": false },
            },
            {
                "id": "web-only",
                "targets": { "devtools": false },
            },
        ]));
        assert!(devtools_extension_can_access_storage(&runtime, "omni-theme"));
        assert!(devtools_extension_can_access_storage(&runtime, "react-devtools"));
        assert!(!devtools_extension_can_access_storage(&runtime, "web-only"));
    }

    #[test]
    fn extension_list_preserves_runtime_metadata_and_popup_launchability() {
        let runtime = serde_json::json!([
            {
                "id": "theme",
                "title": "Theme",
                "name": "Theme",
                "version": "1.0",
                "description": "Theme tools",
                "icon": "data:image/png;base64,aWNvbg==",
                "popup": "popup.html",
            },
            {
                "id": "no-popup",
                "title": "No popup",
                "name": "No popup",
                "version": "2.0",
                "description": "",
                "icon": null,
                "popup": null,
            },
            {
                "id": "action",
                "title": "Action",
                "name": "Action",
                "version": "3.0",
                "description": "",
                "icon": null,
                "popup": null,
                "hasAction": true,
                "background": { "serviceWorker": "background.js" },
            },
        ]);
        assert_eq!(
            list_extensions(&runtime).unwrap(),
            serde_json::json!([
                {
                    "id": "theme",
                    "extensionId": "theme",
                    "title": "Theme",
                    "name": "Theme",
                    "type": "extension",
                    "kind": "extension",
                    "launchable": true,
                    "version": "1.0",
                    "description": "Theme tools",
                    "icon": "data:image/png;base64,aWNvbg==",
                },
                {
                    "id": "no-popup",
                    "extensionId": "no-popup",
                    "title": "No popup",
                    "name": "No popup",
                    "type": "extension",
                    "kind": "extension",
                    "launchable": false,
                    "version": "2.0",
                    "description": "",
                    "icon": null,
                },
                {
                    "id": "action",
                    "extensionId": "action",
                    "title": "Action",
                    "name": "Action",
                    "type": "extension",
                    "kind": "extension",
                    "launchable": true,
                    "version": "3.0",
                    "description": "",
                    "icon": null,
                }
            ])
        );
    }

    #[test]
    fn extension_background_labels_encode_ids_for_tauri() {
        let label = extension_background_window_label("legacy-fixture-6.0.0");
        assert!(label.starts_with("program-extension-background-"));
        assert!(
            label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-/:_".contains(&byte))
        );
        assert_ne!(
            label,
            extension_background_window_label("legacy-fixture-6.0.1")
        );
    }

    #[test]
    fn shell_and_decoration_windows_have_extension_storage_access() {
        for label in [
            "desktop",
            "panel",
            "controls",
            "overview",
            "window-settings",
            "component-settings",
            "decoration-component-1",
            "decoration-program-1",
        ] {
            assert!(is_shell_storage_window(label), "{label}");
        }
    }

    #[test]
    fn extension_storage_is_limited_to_http_webapp_and_popup_windows() {
        for label in [
            "program-1",
            "program-25",
            "program-popup-1",
            "program-popup-25",
        ] {
            for url in ["https://example.com/", "http://127.0.0.1:53808/"] {
                assert!(
                    is_webapp_storage_window(label, &url.parse().unwrap()),
                    "{label} {url}"
                );
            }
        }

        for (label, url) in [
            (
                "program-extension-1",
                "http://localhost/omniscience/extensions/test/",
            ),
            ("program-popup-not-a-number", "https://example.com/"),
            ("component-settings", "http://localhost/"),
            ("program-1", "file:///C:/private.txt"),
        ] {
            assert!(
                !is_webapp_storage_window(label, &url.parse().unwrap()),
                "{label} {url}"
            );
        }
    }

    #[test]
    fn extension_targets_are_selected_from_webview_labels() {
        let background_label = extension_background_window_label("sample");
        for (label, target) in [
            ("desktop", "shell"),
            ("panel", "shell"),
            ("component-settings", "componentapps"),
            ("program-1", "webapps"),
            ("program-popup-1", "webapps"),
            ("program-devtools-program-1", "devtools"),
            ("program-extension-1", "extensions"),
            ("program-componentextension-1", "componentextensions"),
            (background_label.as_str(), "background"),
        ] {
            assert_eq!(extension_target_for_webview(label), target);
        }
    }

    #[test]
    fn native_context_menus_are_attached_to_extension_content_targets() {
        for label in [
            "program-1",
            "component-browser",
            "program-extension-1",
            "program-componentextension-1",
        ] {
            assert!(webview_supports_extension_context_menus(label), "{label}");
        }
        for label in ["desktop", "program-extension-background-sample"] {
            assert!(!webview_supports_extension_context_menus(label), "{label}");
        }
    }

    #[test]
    fn extension_injection_matching_respects_target_and_url_patterns() {
        let runtime = ExtensionRuntime(serde_json::json!([{
            "id": "theme",
            "targets": { "webapps": true },
            "preloads": [{ "matches": ["<all_urls>"] }],
            "contentScripts": [],
        }]));

        assert!(extension_injects_into_url(
            &runtime,
            "theme",
            &Url::parse("https://example.com/").unwrap(),
        ));
        assert!(!extension_injects_into_url(
            &runtime,
            "other",
            &Url::parse("https://example.com/").unwrap(),
        ));

        let runtime_without_webapp_target = ExtensionRuntime(serde_json::json!([{
            "id": "theme",
            "targets": { "webapps": false },
            "preloads": [{ "matches": ["<all_urls>"] }],
        }]));
        assert!(!extension_injects_into_url(
            &runtime_without_webapp_target,
            "theme",
            &Url::parse("https://example.com/").unwrap(),
        ));
    }

    #[test]
    fn extension_script_installs_content_scripts_and_chrome_storage_api() {
        let extensions = serde_json::json!([{
            "id": "omni-theme",
            "targets": { "webapps": true, "extensions": true },
            "preloads": [{
                "matches": ["<all_urls>"],
                "css": ["body { color: red; }"],
                "js": ["window.__preload__ = true;"],
            }],
            "contentScripts": [{
                "matches": ["<all_urls>"],
                "runAt": "document_start",
                "css": [],
                "js": ["chrome.storage.local.get({}, () => {});"],
            }],
        }]);
        let script = build_extension_initialization_script(&extensions, "test-token").unwrap();

        assert!(script.contains("chrome.storage.local.get"));
        assert!(script.contains("extension-storage-changed"));
        assert!(script.contains("body { color: red; }"));
        assert!(script.contains("function(chrome,window,document){"));
        assert!(script.contains("\"preloads\":[[function(chrome,window,document){"));
        assert!(script.contains("\"contentScripts\":[[function(chrome,window,document){"));
        assert!(script.contains("window.__preload__ = true;"));
        assert!(script.contains("document.__omniExtensionsInitialized"));
        assert!(!script.contains("new Function"));
    }
}
