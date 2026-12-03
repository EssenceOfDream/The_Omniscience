use std::{path::PathBuf, sync::Arc};

use serde_json::{Value, json};
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

#[cfg(target_os = "windows")]
use base64::Engine as _;
#[cfg(target_os = "windows")]
use windows::Win32::{
    Foundation::{ERROR_SUCCESS, GetLastError, LPARAM, SetLastError, WPARAM},
    UI::WindowsAndMessaging::{
        CreateIcon, DestroyIcon, GWL_EXSTYLE, GetWindowLongPtrW, HICON, ICON_BIG, ICON_SMALL,
        SendMessageW, SetWindowLongPtrW, WM_SETICON, WS_EX_NOACTIVATE,
    },
};

use crate::{
    state::{
        DevToolsProtocolPort, ManagedProgramWindow, ProgramWindowDecorationsReady,
        ProgramWindowIcons, ProgramWindowRestoreBounds, ProgramWindowSettings,
        ProgramWindowTaskbarIcons, WindowBounds, WorkspaceGeometry, window_backdrop_effects,
    },
    theme::{current_theme_settings, window_chrome_initialization_script},
    workspace::set_windows_shell_layer,
};

#[cfg(target_os = "windows")]
mod explorer_fullscreen;
#[cfg(target_os = "windows")]
pub(crate) mod extension_context_menu;
#[cfg(target_os = "windows")]
mod fullscreen_monitor_bounds;
#[cfg(target_os = "windows")]
mod monitor_bounds;
mod native_window_drag;
#[cfg(target_os = "windows")]
pub(crate) mod native_window_focus;
#[cfg(target_os = "windows")]
mod native_window_list;
#[cfg(target_os = "windows")]
mod native_window_visibility;
mod overview_window;
#[cfg(target_os = "windows")]
mod panel_dock;
#[cfg(target_os = "windows")]
mod primary_taskbar_height;
#[cfg(target_os = "windows")]
mod program_taskbar;
mod program_window;
#[cfg(target_os = "windows")]
mod program_window_drag;
#[cfg(target_os = "windows")]
mod shell_window_layer;
mod underlay_bounds_monitor;

#[cfg(target_os = "windows")]
pub(crate) use explorer_fullscreen::is_foreground_fullscreen_on_taskbar_monitor;
pub(crate) use native_window_drag::prepare_native_window_drag;
#[cfg(target_os = "windows")]
pub(crate) use native_window_list::enumerate_native_windows;
#[cfg(target_os = "windows")]
pub(crate) use native_window_visibility::is_native_window_listed;
use overview_window::build_overview_window;
#[cfg(target_os = "windows")]
pub(crate) use panel_dock::{release_panel_work_area, reserve_panel_work_area, reset_panel_docks};
#[cfg(target_os = "windows")]
pub(crate) use primary_taskbar_height::primary_taskbar_height;
pub(crate) use program_window::{open_extension_tab_window, open_program};
#[cfg(target_os = "windows")]
pub(crate) use shell_window_layer::set_shell_window_layer;

/// Root contains the window surfaces and owns the Explorer taskbar entry.
fn root_label(main_label: &str) -> String {
    format!("root-{main_label}")
}

fn build_root_window(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    let blank = tauri::Url::parse("about:blank")
        .map_err(|error| format!("Could not build blank URL for {label}: {error}"))?;

    let builder = crate::webview_window_builder(app, label, WebviewUrl::External(blank))
        .title("")
        .inner_size(1.0, 1.0)
        .position(0.0, 0.0)
        .decorations(false)
        .resizable(true)
        .minimizable(true)
        .maximizable(true)
        .skip_taskbar(false)
        .transparent(true)
        .shadow(false)
        .focused(false)
        .visible(true);

    #[cfg(target_os = "windows")]
    let builder = builder.visible(false);

    let root = builder
        .build()
        .map_err(|error| format!("Could not create root window {label}: {error}"))?;

    #[cfg(target_os = "windows")]
    {
        let app = app.clone();
        let main_label = label.strip_prefix("root-").unwrap_or(label).to_string();
        root.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                clear_native_taskbar_icon(&app, &main_label);
            }
        });
    }

    // Root — чисто декоративный контейнер, клики он не перехватывает.
    let _ = root.set_ignore_cursor_events(true);
    Ok(root)
}

fn configure_overlay_builder<'a>(
    builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
    bounds: WindowBounds,
) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    builder
        .position(bounds.x, bounds.y)
        .inner_size(bounds.width, bounds.height)
        .decorations(false)
        .resizable(false)
        .minimizable(false)
        .maximizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .transparent(true)
        .shadow(false)
        .effects(window_backdrop_effects())
}

#[cfg(target_os = "windows")]
fn devtools_window_placement(
    target: &WebviewWindow,
    label: &str,
) -> Result<Option<WindowBounds>, String> {
    let hwnd = target
        .hwnd()
        .map_err(|error| format!("Could not read {label} window handle: {error}"))?;
    let work_area = monitor_bounds::get_monitor_work_area(hwnd.0 as usize, label)?;
    let target_position = target
        .outer_position()
        .map_err(|error| format!("Could not read {label} window position: {error}"))?;
    let target_size = target
        .outer_size()
        .map_err(|error| format!("Could not read {label} window size: {error}"))?;
    let scale_factor = target
        .scale_factor()
        .map_err(|error| format!("Could not read {label} window scale: {error}"))?;

    let work_left = i64::from(work_area.left);
    let work_right = i64::from(work_area.right);
    let work_top = i64::from(work_area.top);
    let work_bottom = i64::from(work_area.bottom);
    let work_width = work_right - work_left;
    let work_height = work_bottom - work_top;
    let minimum_width = (480.0 * scale_factor).ceil() as i64;
    let minimum_height = (320.0 * scale_factor).ceil() as i64;
    if work_width < minimum_width || work_height < minimum_height {
        return Ok(None);
    }

    let target_left = i64::from(target_position.x);
    let target_right = target_left + i64::from(target_size.width);
    let right_space = (work_right - target_right).max(0);
    let left_space = (target_left - work_left).max(0);
    let (left, available_width) = if right_space >= minimum_width {
        (target_right, right_space)
    } else if left_space >= minimum_width {
        (target_left - left_space, left_space)
    } else {
        return Ok(None);
    };

    let max_width = (1200.0 * scale_factor).ceil() as i64;
    let width = available_width.min(max_width);
    let height = i64::from(target_size.height).min(work_height).max(minimum_height);
    let top = i64::from(target_position.y)
        .max(work_top)
        .min(work_bottom - height);
    let left = i32::try_from(left)
        .map_err(|_| format!("Invalid DevTools window position for {label}"))?;
    let top = i32::try_from(top)
        .map_err(|_| format!("Invalid DevTools window position for {label}"))?;
    let width = u32::try_from(width)
        .map_err(|_| format!("Invalid DevTools window width for {label}"))?;
    let height = u32::try_from(height)
        .map_err(|_| format!("Invalid DevTools window height for {label}"))?;
    let position =
        tauri::PhysicalPosition::new(left, top).to_logical::<f64>(scale_factor);
    let size = tauri::PhysicalSize::new(width, height).to_logical::<f64>(scale_factor);

    Ok(Some(WindowBounds {
        x: position.x,
        y: position.y,
        width: size.width,
        height: size.height,
    }))
}

pub(crate) fn build_managed_program_window<'a>(
    app: &AppHandle,
    label: String,
    builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>,
    title: &str,
    icon: Option<String>,
    need_decoration: bool,
    active: bool,
) -> Result<WebviewWindow, String> {
    let root = if need_decoration {
        let root_lbl = root_label(&label);
        let root = build_root_window(app, &root_lbl)
            .map_err(|error| format!("Could not create root for {label}: {error}"))?;
        root.set_title(title)
            .map_err(|error| format!("Could not set taskbar title for {label}: {error}"))?;
        Some(root)
    } else {
        None
    };

    let underlay = if let Some(root) = root.as_ref() {
        match build_underlay_window(app, &label, root, (0.0, 0.0, 1.0, 1.0)) {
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
                close_underlay(app, &label);
                let _ = root.close();
                return Err(format!("Could not attach {label} to its owner: {error}"));
            }
        }
    } else {
        builder
    };
    let builder = builder.resizable(need_decoration);

    let window = match builder.build() {
        Ok(window) => window,
        Err(error) => {
            close_underlay(app, &label);
            if let Some(root) = root.as_ref() {
                let _ = root.close();
            }
            return Err(format!("Could not open {label}: {error}"));
        }
    };

    if let Some(tab_id) = label
        .strip_prefix("program-")
        .and_then(|value| value.parse::<u64>().ok())
    {
        let app = app.clone();
        window.on_window_event(move |event| {
            if !matches!(event, WindowEvent::Focused(true)) {
                return;
            }
            let Some(runtime) = app.try_state::<crate::extensions::ExtensionRuntime>() else {
                return;
            };
            let Some(extensions) = runtime.0.as_array() else {
                eprintln!("[extensions] cannot dispatch tab activation: runtime is not an array");
                return;
            };
            for extension in extensions {
                let Some(extension_id) = extension.get("id").and_then(Value::as_str) else {
                    continue;
                };
                if extension
                    .get("background")
                    .map(Value::is_null)
                    .unwrap_or(true)
                {
                    continue;
                }
                let background = crate::extensions::extension_background_window_label(extension_id);
                if let Err(error) = app.emit_to(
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
        });
    }

    #[cfg(target_os = "windows")]
    if !label.starts_with("program-devtools-") {
        if let Err(error) = extension_context_menu::attach(app, &window) {
            eprintln!("[devtools] could not initialize native context menu: {error}");
        }
    }

    #[cfg(target_os = "windows")]
    if need_decoration {
        let taskbar_window = root
            .as_ref()
            .ok_or_else(|| format!("Taskbar root for {label} is unavailable"))?;
        if let Err(error) = program_taskbar::configure_program_window_taskbar(
            app,
            taskbar_window,
            &label,
            icon.as_deref(),
        ) {
            let _ = window.close();
            close_underlay(app, &label);
            let _ = taskbar_window.close();
            return Err(error);
        }
        if let Err(error) = taskbar_window.set_skip_taskbar(false) {
            let _ = window.close();
            close_underlay(app, &label);
            let _ = taskbar_window.close();
            return Err(format!(
                "Could not add {label} to the Explorer taskbar: {error}"
            ));
        }
        if let Err(error) = taskbar_window.show() {
            let _ = window.close();
            close_underlay(app, &label);
            let _ = taskbar_window.close();
            return Err(format!("Could not show taskbar root for {label}: {error}"));
        }
        if let Err(error) = window.show() {
            let _ = window.close();
            close_underlay(app, &label);
            let _ = taskbar_window.close();
            return Err(format!("Could not show {label}: {error}"));
        }
        if active {
            if let Err(error) = window.set_focus() {
                let _ = window.close();
                close_underlay(app, &label);
                let _ = taskbar_window.close();
                return Err(format!("Could not focus {label}: {error}"));
            }
        }
    }

    if let Some(icon) = icon {
        app.state::<ProgramWindowIcons>()
            .0
            .lock()
            .map_err(|_| "Program window icon state is unavailable".to_string())?
            .entry(label.clone())
            .or_insert(icon);
    }

    if need_decoration {
        if let Err(error) = build_decoration_window(app, &label) {
            eprintln!("[decoration] could not create decoration for {label}: {error}");
        }
    }
    if underlay.is_some() {
        if let Err(error) = underlay_bounds_monitor::start(app.clone(), label.clone()) {
            eprintln!("[underlay] could not monitor bounds for {label}: {error}");
        }
    }

    let app_handle = app.clone();
    let window_label = label.clone();
    let root_label_for_event = need_decoration.then(|| root_label(&label));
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
            if need_decoration {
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
            if need_decoration {
                if let Err(error) = sync_decoration_bounds(&app_handle, &window_label) {
                    eprintln!("[decoration] sync failed for {window_label}: {error}");
                }
            }
        }
        WindowEvent::Focused(_) => {
            if need_decoration {
                let _ = sync_decoration_bounds(&app_handle, &window_label);
            }
            let _ = app_handle.emit("managed-windows-changed", ());
        }
        _ => {}
    });

    app.emit("managed-windows-changed", ())
        .map_err(|error| format!("Could not notify the workspace: {error}"))?;
    Ok(window)
}

#[tauri::command]
pub(crate) async fn toggle_overview(
    app: AppHandle,
    geometry: State<'_, WorkspaceGeometry>,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("overview") {
        return window
            .close()
            .map_err(|error| format!("Could not close the workspace overview: {error}"));
    }
    build_overview_window(&app, *geometry)
}

#[tauri::command]
pub(crate) async fn open_overview(
    app: AppHandle,
    geometry: State<'_, WorkspaceGeometry>,
) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("overview") {
        window
            .set_focus()
            .map_err(|error| format!("Could not focus the workspace overview: {error}"))?;
        return set_windows_shell_layer(&app, &window, "top");
    }
    build_overview_window(&app, *geometry)
}

#[tauri::command]
pub(crate) fn close_overview(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("overview") {
        window
            .close()
            .map_err(|error| format!("Could not close the workspace overview: {error}"))?;
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn list_program_windows(
    app: AppHandle,
    icons: State<'_, ProgramWindowIcons>,
) -> Result<Vec<ManagedProgramWindow>, String> {
    let icons = icons
        .0
        .lock()
        .map_err(|_| "Program window icon state is unavailable".to_string())?
        .clone();
    let mut windows = app
        .webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with("program-") || label.starts_with("component-"))
        .map(|(label, window)| {
            let state_window = app
                .get_webview_window(&root_label(&label))
                .unwrap_or_else(|| window.clone());
            let scale_factor = window
                .scale_factor()
                .map_err(|error| format!("Could not read window scale: {error}"))?;
            let position = window
                .outer_position()
                .map_err(|error| format!("Could not read window position: {error}"))?
                .to_logical::<f64>(scale_factor);
            let size = window
                .outer_size()
                .map_err(|error| format!("Could not read window size: {error}"))?
                .to_logical::<f64>(scale_factor);
            Ok(ManagedProgramWindow {
                icon: icons.get(&label).cloned(),
                label,
                title: window
                    .title()
                    .map_err(|error| format!("Could not read window title: {error}"))?,
                minimized: state_window
                    .is_minimized()
                    .map_err(|error| format!("Could not read window state: {error}"))?,
                focused: window
                    .is_focused()
                    .map_err(|error| format!("Could not read window state: {error}"))?,
                maximized: state_window
                    .is_maximized()
                    .map_err(|error| format!("Could not read window state: {error}"))?,
                x: position.x,
                y: position.y,
                width: size.width,
                height: size.height,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    windows.sort_by(|left, right| left.title.to_lowercase().cmp(&right.title.to_lowercase()));
    Ok(windows)
}

fn get_program_window(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    if !label.starts_with("program-") && !label.starts_with("component-") {
        return Err("Only program windows can be managed here".to_string());
    }
    app.get_webview_window(label)
        .ok_or_else(|| format!("Program window {label} is no longer open"))
}

// ============================================================
// Decoration system
// ============================================================

const DECORATION_HEIGHT: f64 = 32.0;
const DECORATION_TOP_OFFSET: f64 = DECORATION_HEIGHT - 1.0;
const DECORATION_Y_OFFSET: f64 = -DECORATION_TOP_OFFSET;

fn content_bounds_for_underlay(
    (x, y, width, height): (f64, f64, f64, f64),
) -> (f64, f64, f64, f64) {
    (
        x,
        y + DECORATION_TOP_OFFSET,
        width,
        (height - DECORATION_TOP_OFFSET).max(1.0),
    )
}

fn maximized_content_bounds_for_underlay(
    bounds: (f64, f64, f64, f64),
    scale_factor: f64,
) -> (f64, f64, f64, f64) {
    let (x, y, width, height) = content_bounds_for_underlay(bounds);
    (
        x - 4.0 / scale_factor,
        y - 1.0 / scale_factor,
        width,
        height,
    )
}

fn root_maximized_bounds(
    root: &WebviewWindow,
    main_label: &str,
) -> Result<(f64, f64, f64, f64), String> {
    let scale_factor = root
        .scale_factor()
        .map_err(|error| format!("Could not read {main_label} scale: {error}"))?;

    #[cfg(target_os = "windows")]
    {
        let hwnd = root
            .hwnd()
            .map_err(|error| format!("Could not read {main_label} root handle: {error}"))?;
        let area = monitor_bounds::get_monitor_work_area(hwnd.0 as usize, main_label)?;
        let width = u32::try_from(area.right - area.left)
            .map_err(|_| format!("Invalid work area width for {main_label}"))?;
        let height = u32::try_from(area.bottom - area.top)
            .map_err(|_| format!("Invalid work area height for {main_label}"))?;
        let position =
            tauri::PhysicalPosition::new(area.left, area.top).to_logical::<f64>(scale_factor);
        let size = tauri::PhysicalSize::new(width, height).to_logical::<f64>(scale_factor);
        return Ok((position.x, position.y, size.width, size.height));
    }

    #[cfg(not(target_os = "windows"))]
    {
        let position = root
            .inner_position()
            .map_err(|error| format!("Could not read {main_label} position: {error}"))?
            .to_logical::<f64>(scale_factor);
        let size = root
            .inner_size()
            .map_err(|error| format!("Could not read {main_label} size: {error}"))?
            .to_logical::<f64>(scale_factor);
        Ok((position.x, position.y, size.width, size.height))
    }
}

fn decoration_label(main: &str) -> String {
    format!("decoration-{main}")
}

#[cfg(target_os = "windows")]
pub(crate) fn set_window_no_activate(window: &WebviewWindow, label: &str) -> Result<(), String> {
    let hwnd = window
        .hwnd()
        .map_err(|error| format!("Could not read the {label} handle: {error}"))?;

    unsafe { SetLastError(ERROR_SUCCESS) };
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    if style == 0 {
        let error = unsafe { GetLastError() };
        if error != ERROR_SUCCESS {
            return Err(format!(
                "Could not read the {label} window style: {error:?}"
            ));
        }
    }

    unsafe { SetLastError(ERROR_SUCCESS) };
    let previous_style =
        unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | WS_EX_NOACTIVATE.0 as isize) };
    if previous_style == 0 {
        let error = unsafe { GetLastError() };
        if error != ERROR_SUCCESS {
            return Err(format!(
                "Could not prevent {label} from activating: {error:?}"
            ));
        }
    }
    Ok(())
}

fn build_decoration_window(app: &AppHandle, main_label: &str) -> Result<WebviewWindow, String> {
    let main = app
        .get_webview_window(main_label)
        .ok_or_else(|| format!("Main window {main_label} not found"))?;

    let title = main
        .title()
        .map_err(|e| format!("Could not read main window title: {e}"))?;

    let icon = app
        .try_state::<ProgramWindowIcons>()
        .and_then(|s| s.0.lock().ok().and_then(|g| g.get(main_label).cloned()));

    let scale_factor = main.scale_factor().map_err(|e| e.to_string())?;
    let position = main
        .inner_position()
        .map_err(|e| e.to_string())?
        .to_logical::<f64>(scale_factor);
    let size = main
        .inner_size()
        .map_err(|e| e.to_string())?
        .to_logical::<f64>(scale_factor);

    let label = decoration_label(main_label);

    let bootstrap = format!(
        "window.__OMNI_DECORATION__ = {{mainLabel: {}, title: {}, icon: {}}};",
        serde_json::to_string(main_label).map_err(|e| e.to_string())?,
        serde_json::to_string(&title).map_err(|e| e.to_string())?,
        serde_json::to_string(&icon).map_err(|e| e.to_string())?,
    );

    let theme_settings = current_theme_settings(app)?;
    let chrome = window_chrome_initialization_script(&theme_settings, "shell")?;

    let decoration = crate::webview_window_builder(
        app,
        label.clone(),
        WebviewUrl::App(PathBuf::from("decoration.html")),
    )
    .title(&title)
    .position(position.x, position.y + DECORATION_Y_OFFSET)
    .inner_size(size.width, DECORATION_HEIGHT)
    .decorations(false)
    .resizable(false)
    .minimizable(false)
    .maximizable(false)
    .skip_taskbar(false)
    .transparent(true)
    .shadow(false)
    .focused(false)
    .visible(false)
    .parent(&main)
    .map_err(|e| format!("Could not attach decoration to {main_label}: {e}"))?
    .initialization_script(format!("{chrome}{bootstrap}"))
    .build()
    .map_err(|e| format!("Could not create decoration for {main_label}: {e}"))?;

    #[cfg(target_os = "windows")]
    set_window_no_activate(&decoration, &label)?;
    #[cfg(target_os = "windows")]
    if let Err(error) = extension_context_menu::attach(app, &decoration) {
        eprintln!("[devtools] could not attach context menu to {label}: {error}");
    }

    Ok(decoration)
}

fn sync_decoration_bounds(app: &AppHandle, main_label: &str) -> Result<(), String> {
    let Some(decoration) = app.get_webview_window(&decoration_label(main_label)) else {
        return Ok(());
    };
    let Some(main) = app.get_webview_window(main_label) else {
        return Ok(());
    };

    let minimized = app
        .get_webview_window(&root_label(main_label))
        .unwrap_or_else(|| main.clone())
        .is_minimized()
        .map_err(|error| format!("Could not check whether {main_label} is minimized: {error}"))?;
    if minimized {
        let _ = decoration.hide();
        return Ok(());
    }

    let scale_factor = main.scale_factor().map_err(|e| e.to_string())?;
    let position = main
        .inner_position()
        .map_err(|e| e.to_string())?
        .to_logical::<f64>(scale_factor);
    let size = main
        .inner_size()
        .map_err(|e| e.to_string())?
        .to_logical::<f64>(scale_factor);

    let target_position = tauri::LogicalPosition::new(position.x, position.y + DECORATION_Y_OFFSET);
    let current_position = decoration
        .inner_position()
        .map_err(|e| e.to_string())?
        .to_logical::<f64>(scale_factor);
    if (current_position.x - target_position.x).abs() > 0.25
        || (current_position.y - target_position.y).abs() > 0.25
    {
        decoration
            .set_position(tauri::Position::Logical(target_position))
            .map_err(|e| e.to_string())?;
    }

    let target_size = tauri::LogicalSize::new(size.width, DECORATION_HEIGHT);
    let current_size = decoration
        .inner_size()
        .map_err(|e| e.to_string())?
        .to_logical::<f64>(scale_factor);
    if (current_size.width - target_size.width).abs() > 0.25
        || (current_size.height - target_size.height).abs() > 0.25
    {
        decoration
            .set_size(tauri::Size::Logical(target_size))
            .map_err(|e| e.to_string())?;
    }

    let is_ready = app
        .state::<ProgramWindowDecorationsReady>()
        .0
        .lock()
        .map_err(|_| format!("Could not read decoration readiness for {main_label}"))?
        .contains(main_label);
    if is_ready
        && !decoration
            .is_visible()
            .map_err(|error| format!("Could not read decoration visibility: {error}"))?
    {
        decoration
            .show()
            .map_err(|error| format!("Could not show decoration for {main_label}: {error}"))?;
    }
    Ok(())
}

fn close_decoration(app: &AppHandle, main_label: &str) {
    if let Some(ready) = app.try_state::<ProgramWindowDecorationsReady>() {
        if let Ok(mut ready) = ready.0.lock() {
            ready.remove(main_label);
        }
    }
    if let Some(w) = app.get_webview_window(&decoration_label(main_label)) {
        let _ = w.close();
    }
}

// ============================================================
// Underlay system (подложка под окно + его заголовок)
// ============================================================

const UNDERLAY_LABEL_PREFIX: &str = "underlay-";

fn underlay_label(main: &str) -> String {
    format!("{UNDERLAY_LABEL_PREFIX}{main}")
}

fn underlay_bounds(
    app: &AppHandle,
    main_label: &str,
) -> Result<Option<(f64, f64, f64, f64)>, String> {
    let Some(main) = app.get_webview_window(main_label) else {
        return Ok(None);
    };

    let has_decoration = app
        .get_webview_window(&decoration_label(main_label))
        .is_some();

    let scale_factor = main.scale_factor().map_err(|e| e.to_string())?;
    let position = main
        .inner_position()
        .map_err(|e| e.to_string())?
        .to_logical::<f64>(scale_factor);
    let size = main
        .inner_size()
        .map_err(|e| e.to_string())?
        .to_logical::<f64>(scale_factor);

    let bounds = if has_decoration {
        (
            position.x,
            position.y + DECORATION_Y_OFFSET,
            size.width,
            size.height - DECORATION_Y_OFFSET,
        )
    } else {
        (position.x, position.y, size.width, size.height)
    };

    Ok(Some(bounds))
}

fn build_underlay_window(
    app: &AppHandle,
    main_label: &str,
    root: &WebviewWindow,
    bounds: (f64, f64, f64, f64),
) -> Result<WebviewWindow, String> {
    let (x, y, width, height) = bounds;

    let label = underlay_label(main_label);
    if app.get_webview_window(&label).is_some() {
        return Err(format!("Underlay for {main_label} already exists"));
    }

    let bootstrap = format!(
        "window.__OMNI_UNDERLAY__ = {{mainLabel: {}}};",
        serde_json::to_string(main_label).map_err(|e| e.to_string())?,
    );
    let theme_settings = current_theme_settings(app)?;
    let chrome = window_chrome_initialization_script(&theme_settings, "shell")?;

    let underlay =
        crate::webview_window_builder(app, label, WebviewUrl::App(PathBuf::from("underlay.html")))
            .title("")
            .position(x, y)
            .inner_size(width, height)
            .decorations(false)
            .resizable(false)
            .minimizable(false)
            .maximizable(false)
            .skip_taskbar(false)
            .transparent(true)
            .shadow(false)
            .focused(false)
            .visible(true)
            .parent(root)
            .map_err(|e| format!("Could not attach underlay for {main_label} to root: {e}"))?
            .initialization_script(format!("{chrome}{bootstrap}"))
            .effects(window_backdrop_effects())
            .build()
            .map_err(|e| format!("Could not create underlay for {main_label}: {e}"))?;

    let _ = underlay.set_ignore_cursor_events(true);
    Ok(underlay)
}

fn close_underlay(app: &AppHandle, main_label: &str) {
    if let Some(w) = app.get_webview_window(&underlay_label(main_label)) {
        let _ = w.close();
    }
}

// --- команды, которые вызывает decoration.html ---

#[tauri::command]
pub(crate) fn decoration_minimize(app: AppHandle, main_label: String) -> Result<(), String> {
    manage_program_window(app, main_label, "minimize".to_string())
}

#[tauri::command]
pub(crate) fn decoration_toggle_maximize(app: AppHandle, main_label: String) -> Result<(), String> {
    manage_program_window(app, main_label, "maximize".to_string())
}

#[tauri::command]
pub(crate) fn decoration_close(app: AppHandle, main_label: String) -> Result<(), String> {
    manage_program_window(app, main_label, "close".to_string())
}

fn eval_in_program_window(app: &AppHandle, main_label: &str, script: &str) -> Result<(), String> {
    get_program_window(app, main_label)?
        .eval(script)
        .map_err(|error| {
            format!("Could not execute decoration navigation in {main_label}: {error}")
        })
}

#[tauri::command]
pub(crate) fn decoration_go_back(app: AppHandle, main_label: String) -> Result<(), String> {
    eval_in_program_window(&app, &main_label, "window.history.back();")
}

#[tauri::command]
pub(crate) fn decoration_go_forward(app: AppHandle, main_label: String) -> Result<(), String> {
    eval_in_program_window(&app, &main_label, "window.history.forward();")
}

#[tauri::command]
pub(crate) fn decoration_reload(app: AppHandle, main_label: String) -> Result<(), String> {
    eval_in_program_window(&app, &main_label, "window.location.reload();")
}

#[tauri::command]
pub(crate) fn decoration_navigate(
    app: AppHandle,
    main_label: String,
    target: String,
) -> Result<(), String> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let script = format!(
        "(() => {{ const target = {}; let url = target.trim(); if (!/^https?:\\/\\//i.test(url)) {{ url = (url.includes('.') && !/\\s/.test(url)) ? `https://${{url}}` : `https://www.google.com/search?q=${{encodeURIComponent(url)}}`; }} window.location.assign(url); }})();",
        serde_json::to_string(trimmed).map_err(|error| error.to_string())?
    );
    eval_in_program_window(&app, &main_label, &script)
}

#[tauri::command]
pub(crate) fn decoration_start_move(app: AppHandle, main_label: String) -> Result<Value, String> {
    prepare_program_window_drag(app, main_label, "move".to_string(), None)
}

#[tauri::command]
pub(crate) fn decoration_start_resize(
    app: AppHandle,
    main_label: String,
    direction: String,
) -> Result<Value, String> {
    prepare_program_window_drag(app, main_label, "resize".to_string(), Some(direction))
}

#[tauri::command]
pub(crate) fn decoration_state(app: AppHandle, main_label: String) -> Result<Value, String> {
    let window = get_program_window(&app, &main_label)?;
    let state_window = app
        .get_webview_window(&root_label(&main_label))
        .unwrap_or_else(|| window.clone());
    let program_icons = app.state::<ProgramWindowIcons>();
    let icon = program_icons
        .0
        .lock()
        .map_err(|_| "Program window icon state is unavailable".to_string())?
        .get(&main_label)
        .cloned();
    let url = window.url().map_err(|error| {
        format!("Could not read the URL for program window {main_label}: {error}")
    })?;
    Ok(json!({
        "title": window.title().map_err(|e| e.to_string())?,
        "icon": icon,
        "url": url.as_str(),
        "maximized": state_window.is_maximized().map_err(|e| e.to_string())?,
        "minimized": state_window.is_minimized().map_err(|e| e.to_string())?,
        "focused": window.is_focused().map_err(|e| e.to_string())?,
    }))
}

#[tauri::command]
pub(crate) fn decoration_ready(app: AppHandle, main_label: String) -> Result<(), String> {
    get_program_window(&app, &main_label)?;
    app.state::<ProgramWindowDecorationsReady>()
        .0
        .lock()
        .map_err(|_| format!("Could not mark decoration for {main_label} ready"))?
        .insert(main_label.clone());
    sync_decoration_bounds(&app, &main_label)
}

#[tauri::command]
pub(crate) fn prepare_program_window_drag(
    app: AppHandle,
    label: String,
    mode: String,
    direction: Option<String>,
) -> Result<Value, String> {
    if mode != "move" && mode != "resize" {
        return Err("Invalid window drag mode or resize direction".to_string());
    }
    if mode == "resize"
        && !matches!(
            direction.as_deref(),
            Some("nw" | "n" | "ne" | "w" | "e" | "sw" | "s" | "se")
        )
    {
        return Err("Invalid window drag mode or resize direction".to_string());
    }
    let window = get_program_window(&app, &label)?;
    if mode == "resize"
        && app
            .get_webview_window(&root_label(&label))
            .unwrap_or_else(|| window.clone())
            .is_maximized()
            .map_err(|error| format!("Could not read window state: {error}"))?
    {
        return Err("A maximized window cannot be resized".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        let hwnd = window
            .hwnd()
            .map_err(|error| format!("Could not read the {label} window handle: {error}"))?
            .0 as usize;
        if hwnd == 0 {
            return Err(format!("The {label} window has an invalid handle"));
        }
        return program_window_drag::prepare(
            Some(&window),
            hwnd,
            &mode,
            direction.as_deref().unwrap_or(""),
        );
    }

    #[cfg(not(target_os = "windows"))]
    {
        window
            .set_focus()
            .map_err(|error| format!("Could not focus {label} before dragging: {error}"))?;
        let position = window
            .outer_position()
            .map_err(|error| format!("Could not read window position: {error}"))?;
        let size = window
            .outer_size()
            .map_err(|error| format!("Could not read window size: {error}"))?;
        if size.width == 0 || size.height == 0 {
            return Err("Window has invalid bounds".to_string());
        }

        let scale_factor = window
            .scale_factor()
            .map_err(|error| format!("Could not read window scale: {error}"))?;
        let logical_position = position.to_logical::<f64>(scale_factor);
        let logical_size = size.to_logical::<f64>(scale_factor);
        let response = json!({
            "ok": true,
            "bounds": {
                "x": logical_position.x,
                "y": logical_position.y,
                "width": logical_size.width,
                "height": logical_size.height
            }
        });

        Ok(response)
    }
}

#[tauri::command]
pub(crate) async fn open_window_settings(app: AppHandle, label: String) -> Result<(), String> {
    get_program_window(&app, &label)?;
    if let Some(settings) = app.get_webview_window("window-settings") {
        app.emit_to("window-settings", "window-settings-target-changed", label)
            .map_err(|error| format!("Could not update window settings: {error}"))?;
        settings
            .center()
            .and_then(|_| settings.show())
            .and_then(|_| settings.set_focus())
            .map_err(|error| format!("Could not open window settings: {error}"))?;
        return set_windows_shell_layer(&app, &settings, "top");
    }

    let script_value = serde_json::to_string(&label)
        .map_err(|error| format!("Could not encode target window label: {error}"))?;
    let theme_settings = current_theme_settings(&app)?;
    let initialization_script = window_chrome_initialization_script(&theme_settings, "shell")?;
    let settings = crate::webview_window_builder(
        &app,
        "window-settings",
        WebviewUrl::App(PathBuf::from("window-settings.html")),
    )
    .title("Параметры окна")
    .center()
    .inner_size(340.0, 360.0)
    .decorations(false)
    .resizable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .transparent(true)
    .shadow(false)
    .focused(true)
    .initialization_script(format!(
        "{initialization_script}window.__OMNI_WINDOW_SETTINGS_TARGET__ = {script_value};"
    ))
    .build()
    .map_err(|error| format!("Could not create window settings: {error}"))?;
    #[cfg(target_os = "windows")]
    extension_context_menu::attach(&app, &settings)?;
    set_windows_shell_layer(&app, &settings, "top")
}

#[tauri::command]
pub(crate) fn get_program_window_settings(
    app: AppHandle,
    label: String,
) -> Result<ProgramWindowSettings, String> {
    let window = get_program_window(&app, &label)?;
    Ok(ProgramWindowSettings {
        label,
        title: window
            .title()
            .map_err(|error| format!("Could not read window title: {error}"))?,
        always_on_top: window
            .is_always_on_top()
            .map_err(|error| format!("Could not read window layer: {error}"))?,
    })
}

#[tauri::command]
pub(crate) fn set_program_window_layer(
    app: AppHandle,
    label: String,
    layer: String,
) -> Result<(), String> {
    let window = get_program_window(&app, &label)?;
    match layer.as_str() {
        "top" => window
            .set_always_on_bottom(false)
            .and_then(|_| window.set_always_on_top(true)),
        "normal" => window
            .set_always_on_top(false)
            .and_then(|_| window.set_always_on_bottom(false)),
        "bottom" => window
            .set_always_on_top(false)
            .and_then(|_| window.set_always_on_bottom(true)),
        _ => return Err(format!("Unsupported window layer: {layer}")),
    }
    .map_err(|error| format!("Could not change {label} window layer: {error}"))
}

#[tauri::command]
pub(crate) fn set_program_taskbar_icon(
    app: AppHandle,
    window: WebviewWindow,
    rgba: Vec<u8>,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let label = window.label().to_string();
    if !label.starts_with("program-") && !label.starts_with("component-") {
        return Err("Only program windows can update their taskbar icon".to_string());
    }
    if width != 32 || height != 32 || rgba.len() != 32 * 32 * 4 {
        return Err("The taskbar icon must be exactly 32 by 32 RGBA pixels".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        let taskbar_window = app
            .get_webview_window(&root_label(&label))
            .unwrap_or(window);
        set_native_taskbar_icon(&app, &label, &taskbar_window, &rgba)?;
        update_program_window_icon(&app, &label, &rgba)?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let root = app.get_webview_window(&root_label(&label));
        let image = tauri::image::Image::new_owned(rgba, width, height);
        let root_result = root
            .as_ref()
            .map(|root| root.set_icon(image.clone()))
            .transpose();
        let content_result = window.set_icon(image);
        match (root_result, content_result) {
            (Ok(_), Ok(())) => {}
            (Err(root_error), Ok(())) => {
                eprintln!("[taskbar] could not set the root icon for {label}: {root_error}");
            }
            (Ok(_), Err(content_error)) if root.is_some() => {
                eprintln!("[taskbar] could not set the content icon for {label}: {content_error}");
            }
            (Ok(_), Err(content_error)) => {
                return Err(format!(
                    "Could not set the {label} taskbar icon: {content_error}"
                ));
            }
            (Err(root_error), Err(content_error)) => {
                return Err(format!(
                    "Could not set the {label} taskbar icon: root: {root_error}; content: {content_error}"
                ));
            }
        }
    }

    Ok(())
}

#[cfg(target_os = "windows")]
fn encode_program_window_icon(rgba: &[u8]) -> Result<String, String> {
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, 32, 32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|error| format!("Could not encode the titlebar icon: {error}"))?;
        writer
            .write_image_data(rgba)
            .map_err(|error| format!("Could not encode the titlebar icon: {error}"))?;
        writer
            .finish()
            .map_err(|error| format!("Could not finalize the titlebar icon: {error}"))?;
    }
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png_bytes)
    ))
}

#[cfg(target_os = "windows")]
pub(super) fn update_program_window_icon(
    app: &AppHandle,
    label: &str,
    rgba: &[u8],
) -> Result<(), String> {
    let icon_url = encode_program_window_icon(rgba)
        .map_err(|error| format!("Could not encode the {label} titlebar icon: {error}"))?;
    app.state::<ProgramWindowIcons>()
        .0
        .lock()
        .map_err(|_| "Program window icon state is unavailable".to_string())?
        .insert(label.to_string(), icon_url);
    Ok(())
}

#[cfg(target_os = "windows")]
pub(super) fn set_native_taskbar_icon(
    app: &AppHandle,
    label: &str,
    window: &WebviewWindow,
    rgba: &[u8],
) -> Result<(), String> {
    let taskbar_icons = app.state::<ProgramWindowTaskbarIcons>();
    let mut icons = taskbar_icons
        .0
        .lock()
        .map_err(|_| "Program window taskbar icon state is unavailable".to_string())?;
    let hwnd = window
        .hwnd()
        .map_err(|error| format!("Could not read the {label} taskbar handle: {error}"))?;
    let mut bgra = rgba.to_vec();
    let mut and_mask = vec![0u8; 32 * 32 / 8];
    for (index, pixel) in bgra.chunks_exact_mut(4).enumerate() {
        pixel.swap(0, 2);
        if pixel[3] == 0 {
            let x = index % 32;
            let y = index / 32;
            and_mask[y * 4 + x / 8] |= 0x80 >> (x % 8);
        }
    }
    let icon = unsafe { CreateIcon(None, 32, 32, 1, 32, and_mask.as_ptr(), bgra.as_ptr()) }
        .map_err(|error| format!("Could not create the {label} taskbar icon: {error}"))?;
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_BIG as usize)),
            Some(LPARAM(icon.0 as isize)),
        )
    };
    unsafe {
        SendMessageW(
            hwnd,
            WM_SETICON,
            Some(WPARAM(ICON_SMALL as usize)),
            Some(LPARAM(icon.0 as isize)),
        )
    };
    if let Some(previous) = icons.insert(label.to_string(), icon.0 as isize) {
        if let Err(error) = unsafe { DestroyIcon(HICON(previous as *mut _)) } {
            eprintln!("[taskbar] could not release the previous icon for {label}: {error}");
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn clear_native_taskbar_icon(app: &AppHandle, label: &str) {
    let icons = app.state::<ProgramWindowTaskbarIcons>();
    let icon = match icons.0.lock() {
        Ok(mut icons) => icons.remove(label),
        Err(error) => {
            eprintln!("[taskbar] could not clear the icon state for {label}: {error}");
            return;
        }
    };
    if let Some(icon) = icon {
        if let Err(error) = unsafe { DestroyIcon(HICON(icon as *mut _)) } {
            eprintln!("[taskbar] could not release the icon for {label}: {error}");
        }
    }
}

#[tauri::command]
pub(crate) fn reload_program_window(app: AppHandle, label: String) -> Result<(), String> {
    get_program_window(&app, &label)?
        .reload()
        .map_err(|error| format!("Could not reload {label}: {error}"))
}

#[tauri::command]
pub(crate) async fn open_program_devtools(
    app: AppHandle,
    window: WebviewWindow,
    label: String,
) -> Result<(), String> {
    if window.label() != "window-settings" && window.label() != label {
        return Err("A window can only open DevTools for itself".to_string());
    }
    open_program_devtools_for_window(app, label).await
}

pub(crate) async fn open_program_devtools_for_window(
    app: AppHandle,
    label: String,
) -> Result<(), String> {
    if label.starts_with("program-devtools-")
        || label.starts_with("root-")
        || label.starts_with("underlay-")
        || label.starts_with("extension-background-")
    {
        return Err(
            "This window cannot be inspected with the custom DevTools frontend".to_string(),
        );
    }
    let target = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("Window {label} is no longer open"))?;
    let devtools_label = format!("program-devtools-{label}");
    if let Some(window) = app.get_webview_window(&devtools_label) {
        window
            .set_focus()
            .map_err(|error| format!("Could not focus DevTools for {label}: {error}"))?;
        return Ok(());
    }
    let state = app.state::<crate::node::NodeBridge>();
    let cdp_port = app.state::<DevToolsProtocolPort>();
    if cdp_port.0 == 0 {
        return Err(
            "The WebView2 remote debugging endpoint is unavailable. Check the application log."
                .to_string(),
        );
    }

    let frontend_page = crate::node::runtime_root(&app)?
        .join("public")
        .join("omniscience")
        .join("devtools-frontend")
        .join("devtools_app.html");
    if !frontend_page.is_file() {
        return Err(
            "The local Chrome DevTools frontend is not built. Set ".to_string()
                + "CHROME_DEVTOOLS_FRONTEND_ROOT and run `npm run build:chrome-devtools`.",
        );
    }

    let target_url = target
        .url()
        .map_err(|error| format!("Could not read the target URL for {label}: {error}"))?
        .to_string();
    let target_info = crate::node::call_node(
        Arc::clone(&state.0),
        "get-devtools-target".to_string(),
        json!({ "port": cdp_port.0, "targetUrl": target_url }),
    )
    .await?;
    let target_id = target_info
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "WebView2 returned no DevTools target id".to_string())?;
    let websocket_path = target_info
        .get("websocketPath")
        .and_then(Value::as_str)
        .ok_or_else(|| "WebView2 returned no DevTools WebSocket path".to_string())?;
    let target_title = target
        .title()
        .map_err(|error| format!("Could not read the target title for {label}: {error}"))?;
    let title = format!("Developer Tools - {target_title}");
    let theme_settings = current_theme_settings(&app)?;
    #[cfg(target_os = "windows")]
    let placement = devtools_window_placement(&target, &label)?;
    let frontend_url = if cfg!(debug_assertions) {
        let dev_port = std::env::var("OMNISCIENCE_DEV_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .filter(|port| *port != 0)
            .unwrap_or(1420);
        tauri::Url::parse(&format!(
            "http://127.0.0.1:{dev_port}/omniscience/devtools-frontend/devtools_app.html"
        ))
    } else {
        tauri::Url::parse("http://tauri.localhost/omniscience/devtools-frontend/devtools_app.html")
    }
    .map_err(|error| format!("Could not build the local DevTools URL: {error}"))?;
    let mut frontend_url = frontend_url;
    frontend_url
        .query_pairs_mut()
        .append_pair("ws", websocket_path);
    let mut initialization_script =
        window_chrome_initialization_script(&theme_settings, "devtools")?;
    let extensions = &app.state::<crate::extensions::ExtensionRuntime>().0;
    let descriptors = crate::extensions::devtools_extension_descriptors(extensions)?;
    let inspected_tab_id = label
        .strip_prefix("program-")
        .and_then(|value| value.parse::<u64>().ok())
        .map(|value| value.to_string());
    let target_id = serde_json::to_string(target_id)
        .map_err(|error| format!("Could not encode DevTools target id: {error}"))?;
    let inspected_tab_id = serde_json::to_string(&inspected_tab_id)
        .map_err(|error| format!("Could not encode inspected tab id: {error}"))?;
    let descriptors = serde_json::to_string(&descriptors)
        .map_err(|error| format!("Could not encode DevTools extensions: {error}"))?;
    initialization_script.push_str(&format!(
        "window.__OMNI_DEVTOOLS_CDP_TARGET_ID__={target_id};\
         window.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__={inspected_tab_id};\
         window.__OMNI_DEVTOOLS_EXTENSION_DESCRIPTORS__={descriptors};"
    ));
    let builder = crate::webview_window_builder(
        &app,
        devtools_label.clone(),
        WebviewUrl::External(frontend_url),
    )
    .title(&title)
    .decorations(false)
    .transparent(false)
    .initialization_script(initialization_script);
    #[cfg(target_os = "windows")]
    let builder = if let Some(placement) = placement {
        builder
            .position(placement.x, placement.y)
            .inner_size(placement.width, placement.height)
    } else {
        builder.inner_size(1200.0, 800.0).center()
    };
    #[cfg(not(target_os = "windows"))]
    let builder = builder.inner_size(1200.0, 800.0).center();
    build_managed_program_window(&app, devtools_label, builder, &title, None, true, true)?;
    Ok(())
}

#[tauri::command]
pub(crate) fn manage_program_window(
    app: AppHandle,
    label: String,
    action: String,
) -> Result<(), String> {
    if !label.starts_with("program-") && !label.starts_with("component-") {
        return Err("Only program windows can be managed here".to_string());
    }

    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("Program window {label} is no longer open"))?;
    let root_window = app.get_webview_window(&root_label(&label));
    let root = root_window.clone().unwrap_or_else(|| window.clone());
    match action.as_str() {
        "focus" => {
            if root
                .is_minimized()
                .map_err(|error| format!("Could not read window state: {error}"))?
            {
                root.unminimize()
                    .map_err(|error| format!("Could not restore {label}: {error}"))?;
            }
            if window
                .is_minimized()
                .map_err(|error| format!("Could not read window state: {error}"))?
            {
                window
                    .unminimize()
                    .map_err(|error| format!("Could not restore {label}: {error}"))?;
            }
            window
                .set_focus()
                .map_err(|error| format!("Could not focus {label}: {error}"))?;
        }
        "minimize" => {
            root.minimize()
                .map_err(|error| format!("Could not minimize {label}: {error}"))?;
        }
        "maximize" => {
            if root_window.is_none() {
                if window
                    .is_maximized()
                    .map_err(|error| format!("Could not read window state: {error}"))?
                {
                    window
                        .unmaximize()
                        .map_err(|error| format!("Could not restore {label}: {error}"))?;
                } else {
                    window
                        .maximize()
                        .map_err(|error| format!("Could not maximize {label}: {error}"))?;
                }
            } else if root
                .is_maximized()
                .map_err(|error| format!("Could not read window state: {error}"))?
            {
                let restore_bounds = app
                    .state::<ProgramWindowRestoreBounds>()
                    .0
                    .lock()
                    .map_err(|_| "Program window restore state is unavailable".to_string())?
                    .get(&label)
                    .copied()
                    .ok_or_else(|| format!("Restore bounds for {label} are unavailable"))?;
                root.unmaximize()
                    .map_err(|error| format!("Could not restore {label}: {error}"))?;
                let bounds = content_bounds_for_underlay((
                    restore_bounds.x,
                    restore_bounds.y,
                    restore_bounds.width,
                    restore_bounds.height,
                ));
                window
                    .set_position(tauri::Position::Logical(tauri::LogicalPosition::new(
                        bounds.0, bounds.1,
                    )))
                    .and_then(|_| {
                        window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                            bounds.2, bounds.3,
                        )))
                    })
                    .map_err(|error| format!("Could not restore {label} bounds: {error}"))?;
                window
                    .set_resizable(true)
                    .map_err(|error| format!("Could not restore {label} resize state: {error}"))?;
                app.state::<ProgramWindowRestoreBounds>()
                    .0
                    .lock()
                    .map_err(|_| "Program window restore state is unavailable".to_string())?
                    .remove(&label);
            } else {
                let restore_bounds = underlay_bounds(&app, &label)?
                    .ok_or_else(|| format!("Could not read {label} bounds before maximizing"))?;
                let restore_bounds_state = app.state::<ProgramWindowRestoreBounds>();
                let mut restore_state = restore_bounds_state
                    .0
                    .lock()
                    .map_err(|_| "Program window restore state is unavailable".to_string())?;
                root.set_position(tauri::Position::Logical(tauri::LogicalPosition::new(
                    restore_bounds.0,
                    restore_bounds.1,
                )))
                .and_then(|_| {
                    root.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                        restore_bounds.2,
                        restore_bounds.3,
                    )))
                })
                .map_err(|error| format!("Could not prepare {label} for maximizing: {error}"))?;
                root.maximize()
                    .map_err(|error| format!("Could not maximize {label}: {error}"))?;
                restore_state.insert(
                    label.clone(),
                    WindowBounds {
                        x: restore_bounds.0,
                        y: restore_bounds.1,
                        width: restore_bounds.2,
                        height: restore_bounds.3,
                    },
                );
                drop(restore_state);
                let maximized_bounds = root_maximized_bounds(&root, &label)?;
                let scale_factor = root
                    .scale_factor()
                    .map_err(|error| format!("Could not read {label} scale: {error}"))?;
                let bounds = maximized_content_bounds_for_underlay(maximized_bounds, scale_factor);
                window
                    .set_position(tauri::Position::Logical(tauri::LogicalPosition::new(
                        bounds.0, bounds.1,
                    )))
                    .and_then(|_| {
                        window.set_size(tauri::Size::Logical(tauri::LogicalSize::new(
                            bounds.2, bounds.3,
                        )))
                    })
                    .map_err(|error| format!("Could not resize {label} for maximizing: {error}"))?;
                window
                    .set_resizable(false)
                    .map_err(|error| format!("Could not disable resizing for {label}: {error}"))?;
            }
            window
                .set_focus()
                .map_err(|error| format!("Could not focus {label} after maximizing: {error}"))?;
        }
        "close" => window
            .close()
            .map_err(|error| format!("Could not close {label}: {error}"))?,
        _ => return Err(format!("Unsupported window action: {action}")),
    }

    app.emit("managed-windows-changed", ())
        .map_err(|error| format!("Could not notify the workspace: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{content_bounds_for_underlay, maximized_content_bounds_for_underlay};

    #[cfg(target_os = "windows")]
    use super::encode_program_window_icon;
    #[cfg(target_os = "windows")]
    use base64::Engine as _;

    #[test]
    fn maximized_content_preserves_the_window_panel_area() {
        assert_eq!(
            content_bounds_for_underlay((100.0, 40.0, 1200.0, 800.0)),
            (100.0, 63.0, 1200.0, 777.0)
        );
    }

    #[test]
    fn restored_content_never_has_zero_height() {
        assert_eq!(
            content_bounds_for_underlay((0.0, 0.0, 100.0, 10.0)),
            (0.0, 23.0, 100.0, 1.0)
        );
    }

    #[test]
    fn maximized_content_offset_is_measured_in_physical_pixels() {
        assert_eq!(
            maximized_content_bounds_for_underlay((100.0, 40.0, 1200.0, 800.0), 1.0),
            (96.0, 62.0, 1200.0, 777.0)
        );
        assert_eq!(
            maximized_content_bounds_for_underlay((100.0, 40.0, 1200.0, 800.0), 2.0),
            (98.0, 62.5, 1200.0, 777.0)
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn titlebar_icon_data_uri_contains_a_complete_png() {
        use std::io::Cursor;

        let rgba = [0x21, 0x43, 0x65, 0xff].repeat(32 * 32);
        let data_url = encode_program_window_icon(&rgba).expect("encode PNG data URI");
        let encoded = data_url
            .strip_prefix("data:image/png;base64,")
            .expect("PNG data URI prefix");
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .expect("decode base64");
        let mut reader = png::Decoder::new(Cursor::new(bytes))
            .read_info()
            .expect("read PNG header");
        let mut decoded = vec![
            0;
            reader
                .output_buffer_size()
                .expect("decoded PNG buffer size")
        ];
        let info = reader.next_frame(&mut decoded).expect("decode PNG image");

        assert_eq!((info.width, info.height), (32, 32));
        assert_eq!(&decoded[..info.buffer_size()], rgba.as_slice());
    }
}

#[tauri::command]
pub(crate) fn set_program_window_bounds(
    app: AppHandle,
    label: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> Result<(), String> {
    if ![x, y, width, height].into_iter().all(f64::is_finite) || width <= 0.0 || height <= 0.0 {
        return Err("Invalid program window bounds".to_string());
    }
    if !label.starts_with("program-") && !label.starts_with("component-") {
        return Err("Only program windows can be resized here".to_string());
    }
    let window = app
        .get_webview_window(&label)
        .ok_or_else(|| format!("Program window {label} is no longer open"))?;
    if app
        .get_webview_window(&root_label(&label))
        .unwrap_or_else(|| window.clone())
        .is_maximized()
        .map_err(|error| format!("Could not read window state: {error}"))?
    {
        return Err("A maximized window cannot be resized".to_string());
    }
    window
        .set_position(tauri::Position::Logical(tauri::LogicalPosition::new(x, y)))
        .map_err(|error| format!("Could not move {label}: {error}"))?;
    window
        .set_size(tauri::Size::Logical(tauri::LogicalSize::new(width, height)))
        .map_err(|error| format!("Could not resize {label}: {error}"))?;
    app.emit("managed-windows-changed", ())
        .map_err(|error| format!("Could not notify the workspace: {error}"))?;
    Ok(())
}
