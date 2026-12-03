use serde_json::{Map, Value, json};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use webview2_com::{
    AcceleratorKeyPressedEventHandler, ContextMenuRequestedEventHandler,
    CustomItemSelectedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX,
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO,
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR, COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU,
        COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND, COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO,
        COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE,
        COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT,
        COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO, COREWEBVIEW2_KEY_EVENT_KIND,
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, ICoreWebView2_11,
        ICoreWebView2ContextMenuItemCollection, ICoreWebView2Environment9,
    },
    take_pwstr,
};
use windows::{
    Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState,
    Win32::System::Com::IStream,
    core::{BOOL, Interface, PCWSTR, PWSTR},
};

use crate::extensions::{
    ExtensionContextMenus, ExtensionRuntime, dispatch_context_menu_click,
    extension_has_host_permission, extension_has_permission, extension_url_matches_pattern,
};

#[derive(Clone)]
struct ContextMenuDetails {
    page_url: String,
    frame_url: Option<String>,
    link_url: Option<String>,
    source_url: Option<String>,
    selection_text: String,
    contexts: Vec<&'static str>,
    media_type: Option<&'static str>,
    editable: bool,
    is_main_frame: bool,
}

struct NativeMenuItem {
    extension_id: String,
    item: Value,
    children: Vec<NativeMenuItem>,
}

pub(crate) fn attach(app: &AppHandle, window: &WebviewWindow) -> Result<(), String> {
    let app = app.clone();
    let window_label = window.label().to_string();
    let access_error_label = window_label.clone();
    window
        .with_webview(move |webview| {
            if let Err(error) = install_native_handler(webview, app, window_label.clone()) {
                eprintln!(
                    "[extensions] could not attach native context menu handler to \
                     {window_label}: {error}"
                );
            }
        })
        .map_err(|error| format!("Could not access WebView2 for {access_error_label}: {error}"))
}

fn install_native_handler(
    webview: tauri::webview::PlatformWebview,
    app: AppHandle,
    window_label: String,
) -> Result<(), String> {
    let environment = webview
        .environment()
        .cast::<ICoreWebView2Environment9>()
        .map_err(|error| error.to_string())?;
    let controller = webview.controller();
    let core_webview = unsafe { controller.CoreWebView2() }
        .and_then(|core| core.cast::<ICoreWebView2_11>())
        .map_err(|error| error.to_string())?;
    if let Some(target_label) = devtools_shortcut_target(&window_label) {
        let shortcut_app = app.clone();
        let shortcut_handler =
            AcceleratorKeyPressedEventHandler::create(Box::new(move |_controller, args| {
                if let Some(args) = args {
                    let mut event_kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                    let mut virtual_key = 0;
                    unsafe {
                        args.KeyEventKind(&mut event_kind)?;
                        args.VirtualKey(&mut virtual_key)?;
                    }
                    let control_down = unsafe { GetAsyncKeyState(0x11) } & i16::MIN != 0;
                    let shift_down = unsafe { GetAsyncKeyState(0x10) } & i16::MIN != 0;
                    if event_kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        && virtual_key == 0x49
                        && control_down
                        && shift_down
                    {
                        unsafe {
                            args.SetHandled(true)?;
                        }
                        let app = shortcut_app.clone();
                        let label = target_label.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(error) =
                                crate::windows::open_program_devtools_for_window(
                                    app.clone(),
                                    label.clone(),
                                )
                                .await
                            {
                                eprintln!("[devtools] could not open DevTools for {label}: {error}");
                                let _ = app.emit_to(&label, "devtools-open-error", error);
                            }
                        });
                    }
                }
                Ok(())
            }));
        let mut token = 0;
        unsafe {
            controller
                .add_AcceleratorKeyPressed(&shortcut_handler, &mut token)
                .map_err(|error| error.to_string())?;
        }
    }

    let event_environment = environment.clone();
    let event_app = app;
    let event_window_label = window_label.clone();
    let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_webview, args| {
        if let Some(args) = args {
            if let Err(error) = handle_context_menu_requested(
                &event_app,
                &event_window_label,
                &event_environment,
                &args,
            ) {
                eprintln!(
                    "[extensions] could not add native context menu items for \
                     {event_window_label}: {error}"
                );
            }
        }
        Ok(())
    }));
    let mut token = 0;
    unsafe {
        core_webview
            .add_ContextMenuRequested(&handler, &mut token)
            .map_err(|error| error.to_string())
    }
}

fn devtools_shortcut_target(window_label: &str) -> Option<String> {
    let target_label = window_label
        .strip_prefix("decoration-")
        .unwrap_or(window_label);
    if target_label.starts_with("program-devtools-")
        || target_label.starts_with("root-")
        || target_label.starts_with("underlay-")
        || target_label.starts_with("extension-background-")
    {
        return None;
    }
    Some(target_label.to_string())
}

fn handle_context_menu_requested(
    app: &AppHandle,
    window_label: &str,
    environment: &ICoreWebView2Environment9,
    args: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ContextMenuRequestedEventArgs,
) -> Result<(), String> {
    let target = unsafe {
        args.ContextMenuTarget()
            .map_err(|error| error.to_string())?
    };
    let details = read_context_menu_details(&target)?;
    let items = if crate::extensions::webview_supports_extension_context_menus(window_label) {
        get_visible_menu_items(app, &details)?
    } else {
        Vec::new()
    };
    let native_items = unsafe { args.MenuItems() }.map_err(|error| error.to_string())?;
    let mut index = 0;
    unsafe {
        native_items
            .Count(&mut index)
            .map_err(|error| error.to_string())?;
    }
    if index > 0 {
        let separator = create_native_item(
            environment,
            "",
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
        )?;
        unsafe {
            native_items
                .InsertValueAtIndex(index, &separator)
                .map_err(|error| error.to_string())?;
        }
        index += 1;
    }

    let inspect_item = create_native_item(
        environment,
        "Проверить",
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
    )?;
    let inspect_app = app.clone();
    let inspect_label = window_label.to_string();
    let handler = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
        let app = inspect_app.clone();
        let label = inspect_label.clone();
        tauri::async_runtime::spawn(async move {
            if let Err(error) =
                crate::windows::open_program_devtools_for_window(app.clone(), label.clone()).await
            {
                eprintln!("[devtools] could not open DevTools for {label}: {error}");
                let _ = app.emit_to(&label, "devtools-open-error", error);
            }
        });
        Ok(())
    }));
    let mut token = 0;
    unsafe {
        inspect_item
            .add_CustomItemSelected(&handler, &mut token)
            .map_err(|error| error.to_string())?;
        native_items
            .InsertValueAtIndex(index, &inspect_item)
            .map_err(|error| error.to_string())?;
    }
    index += 1;

    if items.is_empty() {
        return Ok(());
    }
    let separator = create_native_item(
        environment,
        "",
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
    )?;
    unsafe {
        native_items
            .InsertValueAtIndex(index, &separator)
            .map_err(|error| error.to_string())?;
    }
    index += 1;

    append_native_items(
        app,
        window_label,
        environment,
        &native_items,
        &items,
        &details,
        &mut index,
    )
}

fn read_context_menu_details(
    target: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ContextMenuTarget,
) -> Result<ContextMenuDetails, String> {
    unsafe {
        let mut kind = COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND::default();
        target.Kind(&mut kind).map_err(|error| error.to_string())?;

        let mut is_main_frame = BOOL(0);
        target
            .IsRequestedForMainFrame(&mut is_main_frame)
            .map_err(|error| error.to_string())?;
        let is_main_frame = is_main_frame.as_bool();

        let mut editable = BOOL(0);
        target
            .IsEditable(&mut editable)
            .map_err(|error| error.to_string())?;

        let mut page_uri = PWSTR::null();
        target
            .PageUri(&mut page_uri)
            .map_err(|error| error.to_string())?;
        let page_url = take_pwstr(page_uri);

        let frame_url = if is_main_frame {
            None
        } else {
            let mut frame_uri = PWSTR::null();
            target
                .FrameUri(&mut frame_uri)
                .map_err(|error| error.to_string())?;
            let value = take_pwstr(frame_uri);
            (!value.is_empty()).then_some(value)
        };

        let mut has_link = BOOL(0);
        target
            .HasLinkUri(&mut has_link)
            .map_err(|error| error.to_string())?;
        let link_url = if has_link.as_bool() {
            let mut link_uri = PWSTR::null();
            target
                .LinkUri(&mut link_uri)
                .map_err(|error| error.to_string())?;
            Some(take_pwstr(link_uri))
        } else {
            None
        };

        let mut has_source = BOOL(0);
        target
            .HasSourceUri(&mut has_source)
            .map_err(|error| error.to_string())?;
        let source_url = if has_source.as_bool() {
            let mut source_uri = PWSTR::null();
            target
                .SourceUri(&mut source_uri)
                .map_err(|error| error.to_string())?;
            Some(take_pwstr(source_uri))
        } else {
            None
        };

        let mut has_selection = BOOL(0);
        target
            .HasSelection(&mut has_selection)
            .map_err(|error| error.to_string())?;
        let selection_text = if has_selection.as_bool() {
            let mut selection = PWSTR::null();
            target
                .SelectionText(&mut selection)
                .map_err(|error| error.to_string())?;
            take_pwstr(selection)
        } else {
            String::new()
        };

        let media_type = match kind {
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_IMAGE => Some("image"),
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_VIDEO => Some("video"),
            COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_AUDIO => Some("audio"),
            _ => None,
        };
        let mut contexts = vec!["page"];
        if kind == COREWEBVIEW2_CONTEXT_MENU_TARGET_KIND_SELECTED_TEXT || !selection_text.is_empty()
        {
            contexts.push("selection");
        }
        if link_url.is_some() {
            contexts.push("link");
        }
        if media_type.is_some() {
            contexts.push(media_type.unwrap_or_default());
        }
        if editable.as_bool() {
            contexts.push("editable");
        }
        if !is_main_frame {
            contexts.push("frame");
        }

        Ok(ContextMenuDetails {
            page_url,
            frame_url,
            link_url,
            source_url,
            selection_text,
            contexts,
            media_type,
            editable: editable.as_bool(),
            is_main_frame,
        })
    }
}

fn get_visible_menu_items(
    app: &AppHandle,
    details: &ContextMenuDetails,
) -> Result<Vec<NativeMenuItem>, String> {
    let runtime = app
        .try_state::<ExtensionRuntime>()
        .ok_or_else(|| "Chromium extension configuration is unavailable".to_string())?;
    let menus = app
        .try_state::<ExtensionContextMenus>()
        .ok_or_else(|| "Extension context menu state is unavailable".to_string())?;
    let page_url = tauri::Url::parse(&details.page_url)
        .map_err(|error| format!("Invalid context menu page URL: {error}"))?;
    let menus = menus
        .0
        .lock()
        .map_err(|_| "Extension context menu state is unavailable".to_string())?;
    let mut visible_items = Vec::new();

    let Some(extensions) = runtime.0.as_array() else {
        return Ok(visible_items);
    };
    for extension in extensions {
        let Some(extension_id) = extension.get("id").and_then(Value::as_str) else {
            continue;
        };
        if !extension_has_permission(&runtime, extension_id, "contextMenus")
            || !extension_has_host_permission(&runtime, extension_id, &page_url)
        {
            continue;
        }
        let Some(items) = menus.get(extension_id) else {
            continue;
        };
        visible_items.extend(build_menu_tree(extension_id, items, None, details));
    }
    Ok(visible_items)
}

fn build_menu_tree(
    extension_id: &str,
    items: &[Value],
    parent_id: Option<&str>,
    details: &ContextMenuDetails,
) -> Vec<NativeMenuItem> {
    items
        .iter()
        .filter_map(|item| {
            let has_expected_parent = match parent_id {
                Some(parent_id) => item.get("parentId").and_then(Value::as_str) == Some(parent_id),
                None => item
                    .get("parentId")
                    .is_none_or(|parent_id| parent_id.is_null()),
            };
            if !has_expected_parent
                || item.get("visible").and_then(Value::as_bool) == Some(false)
                || !item_url_patterns_match(item, details)
            {
                return None;
            }

            let id = item.get("id").and_then(Value::as_str);
            let children = id
                .map(|id| build_menu_tree(extension_id, items, Some(id), details))
                .unwrap_or_default();
            if !item_context_matches(item, details) && children.is_empty() {
                return None;
            }
            Some(NativeMenuItem {
                extension_id: extension_id.to_string(),
                item: item.clone(),
                children,
            })
        })
        .collect()
}

fn item_context_matches(item: &Value, details: &ContextMenuDetails) -> bool {
    let Some(contexts) = item.get("contexts").and_then(Value::as_array) else {
        return details.contexts.contains(&"page");
    };
    contexts
        .iter()
        .filter_map(Value::as_str)
        .any(|context| context == "all" || details.contexts.contains(&context))
}

fn item_url_patterns_match(item: &Value, details: &ContextMenuDetails) -> bool {
    let matches_patterns = |field: &str, url: Option<&str>| {
        let Some(patterns) = item.get(field) else {
            return true;
        };
        let Some(patterns) = patterns.as_array() else {
            return false;
        };
        let Some(url) = url.and_then(|url| tauri::Url::parse(url).ok()) else {
            return false;
        };
        patterns
            .iter()
            .filter_map(Value::as_str)
            .any(|pattern| extension_url_matches_pattern(pattern, &url))
    };

    matches_patterns("documentUrlPatterns", Some(&details.page_url))
        && matches_patterns(
            "targetUrlPatterns",
            details
                .link_url
                .as_deref()
                .or(details.source_url.as_deref()),
        )
}

fn create_native_item(
    environment: &ICoreWebView2Environment9,
    title: &str,
    kind: COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND,
) -> Result<webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2ContextMenuItem, String> {
    let title = windows::core::HSTRING::from(title);
    unsafe {
        environment
            .CreateContextMenuItem(PCWSTR(title.as_ptr()), None::<&IStream>, kind)
            .map_err(|error| error.to_string())
    }
}

fn append_native_items(
    app: &AppHandle,
    window_label: &str,
    environment: &ICoreWebView2Environment9,
    collection: &ICoreWebView2ContextMenuItemCollection,
    items: &[NativeMenuItem],
    details: &ContextMenuDetails,
    index: &mut u32,
) -> Result<(), String> {
    for entry in items {
        let item_id = entry
            .item
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "Extension context menu item has no id".to_string())?;
        let item_type = entry
            .item
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("normal");
        let kind = if item_type == "separator" {
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR
        } else if !entry.children.is_empty() {
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU
        } else {
            match item_type {
                "checkbox" => COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX,
                "radio" => COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO,
                _ => COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
            }
        };
        let title = entry
            .item
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .replace("%s", &details.selection_text);
        let native_item = create_native_item(environment, &title, kind)?;
        unsafe {
            native_item
                .SetIsEnabled(
                    entry
                        .item
                        .get("enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                )
                .map_err(|error| error.to_string())?;
        }

        if item_type == "checkbox" || item_type == "radio" {
            unsafe {
                native_item
                    .SetIsChecked(
                        entry
                            .item
                            .get("checked")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    )
                    .map_err(|error| error.to_string())?;
            }
        }

        if !entry.children.is_empty() {
            let children = unsafe { native_item.Children() }.map_err(|error| error.to_string())?;
            let mut child_index = 0;
            append_native_items(
                app,
                window_label,
                environment,
                &children,
                &entry.children,
                details,
                &mut child_index,
            )?;
        } else if item_type != "separator" {
            let extension_id = entry.extension_id.clone();
            let item_id = item_id.to_string();
            let window_label = window_label.to_string();
            let app = app.clone();
            let details = details.clone();
            let is_checkable = item_type == "checkbox" || item_type == "radio";
            let was_checked = entry
                .item
                .get("checked")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let is_radio = item_type == "radio";
            let handler =
                CustomItemSelectedEventHandler::create(Box::new(move |native_item, _args| {
                    let checked = if is_checkable {
                        if let Some(native_item) = native_item {
                            let mut checked = BOOL(0);
                            unsafe {
                                native_item.IsChecked(&mut checked)?;
                            }
                            checked.as_bool()
                        } else {
                            !was_checked
                        }
                    } else {
                        false
                    };
                    let mut info = create_click_info(&details, &item_id);
                    if is_checkable {
                        if let Some(info) = info.as_object_mut() {
                            info.insert("wasChecked".to_string(), json!(was_checked));
                            info.insert("checked".to_string(), json!(checked));
                        }
                        if let Err(error) =
                            update_checked_state(&app, &extension_id, &item_id, is_radio, checked)
                        {
                            eprintln!(
                                "[extensions] could not update checked state for context menu \
                                 item {item_id}: {error}"
                            );
                        }
                    }
                    if let Err(error) =
                        dispatch_context_menu_click(&app, &window_label, &extension_id, info)
                    {
                        eprintln!(
                            "[extensions] could not dispatch context menu item {item_id}: {error}"
                        );
                    }
                    Ok(())
                }));
            let mut token = 0;
            unsafe {
                native_item
                    .add_CustomItemSelected(&handler, &mut token)
                    .map_err(|error| error.to_string())?;
            }
        }

        unsafe {
            collection
                .InsertValueAtIndex(*index, &native_item)
                .map_err(|error| error.to_string())?;
        }
        *index += 1;
    }
    Ok(())
}

fn create_click_info(details: &ContextMenuDetails, item_id: &str) -> Value {
    let mut info = Map::new();
    info.insert("menuItemId".to_string(), json!(item_id));
    info.insert("pageUrl".to_string(), json!(details.page_url));
    info.insert("editable".to_string(), json!(details.editable));
    if details.is_main_frame {
        info.insert("frameId".to_string(), json!(0));
    }
    if let Some(frame_url) = details.frame_url.as_ref() {
        info.insert("frameUrl".to_string(), json!(frame_url));
    }
    if let Some(link_url) = details.link_url.as_ref() {
        info.insert("linkUrl".to_string(), json!(link_url));
    }
    if let Some(source_url) = details.source_url.as_ref() {
        info.insert("srcUrl".to_string(), json!(source_url));
    }
    if !details.selection_text.is_empty() {
        info.insert("selectionText".to_string(), json!(details.selection_text));
    }
    if let Some(media_type) = details.media_type {
        info.insert("mediaType".to_string(), json!(media_type));
    }
    Value::Object(info)
}

fn update_checked_state(
    app: &AppHandle,
    extension_id: &str,
    item_id: &str,
    is_radio: bool,
    checked: bool,
) -> Result<(), String> {
    let menus = app
        .try_state::<ExtensionContextMenus>()
        .ok_or_else(|| "Extension context menu state is unavailable".to_string())?;
    let mut menus = menus
        .0
        .lock()
        .map_err(|_| "Extension context menu state is unavailable".to_string())?;
    let Some(items) = menus.get_mut(extension_id) else {
        return Err(format!(
            "Extension {extension_id} has no context menu state"
        ));
    };
    let selected = items
        .iter()
        .find(|item| item.get("id").and_then(Value::as_str) == Some(item_id))
        .ok_or_else(|| format!("Context menu item {item_id} no longer exists"))?;
    let parent_id = selected.get("parentId").cloned().unwrap_or(Value::Null);
    for item in items {
        let same_item = item.get("id").and_then(Value::as_str) == Some(item_id);
        let same_radio_group = is_radio
            && item.get("type").and_then(Value::as_str) == Some("radio")
            && item.get("parentId").unwrap_or(&Value::Null) == &parent_id;
        if same_item || same_radio_group {
            if let Some(item) = item.as_object_mut() {
                item.insert(
                    "checked".to_string(),
                    json!(if same_item { checked } else { false }),
                );
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{ContextMenuDetails, item_context_matches, item_url_patterns_match};
    use serde_json::json;

    fn details() -> ContextMenuDetails {
        ContextMenuDetails {
            page_url: "https://example.com/article".to_string(),
            frame_url: None,
            link_url: Some("https://example.com/target".to_string()),
            source_url: None,
            selection_text: "selected".to_string(),
            contexts: vec!["page", "selection", "link"],
            media_type: None,
            editable: false,
            is_main_frame: true,
        }
    }

    #[test]
    fn matches_native_context_and_url_filters() {
        let details = details();
        assert!(item_context_matches(
            &json!({ "contexts": ["selection"] }),
            &details
        ));
        assert!(!item_context_matches(
            &json!({ "contexts": ["image"] }),
            &details
        ));
        assert!(item_url_patterns_match(
            &json!({
                "documentUrlPatterns": ["https://example.com/*"],
                "targetUrlPatterns": ["https://example.com/target"],
            }),
            &details,
        ));
        assert!(!item_url_patterns_match(
            &json!({ "targetUrlPatterns": ["https://example.com/elsewhere"] }),
            &details,
        ));
        assert!(!item_url_patterns_match(
            &json!({ "documentUrlPatterns": ["https://other.example/*"] }),
            &details,
        ));
    }
}
