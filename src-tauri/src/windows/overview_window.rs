use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use crate::{
    state::WorkspaceGeometry,
    theme::{current_theme_settings, window_chrome_initialization_script},
    workspace::{
        below_panel_bounds, calculate_workspace_geometry, get_primary_screen_bounds,
        set_windows_shell_layer,
    },
};

use super::configure_overlay_builder;

pub(super) fn build_overview_window(
    app: &AppHandle,
    geometry: WorkspaceGeometry,
) -> Result<(), String> {
    let desktop = app
        .get_webview_window("desktop")
        .ok_or_else(|| "The desktop window was not created".to_string())?;
    let (screen, _) = get_primary_screen_bounds(&desktop)?;
    let theme_settings = current_theme_settings(app)?;
    let initialization_script = window_chrome_initialization_script(&theme_settings, "shell")?;
    let geometry = calculate_workspace_geometry(screen, geometry.taskbar_height);
    let bounds = below_panel_bounds(geometry);

    let builder = WebviewWindowBuilder::new(
        app,
        "overview",
        WebviewUrl::App(PathBuf::from("overview.html")),
    )
    .title("Omniscience overview")
    .devtools(true)
    .focused(false)
    .visible(false)
    .initialization_script(initialization_script);

    let overview = configure_overlay_builder(builder, bounds)
        .build()
        .map_err(|error| format!("Could not open the workspace overview: {error}"))?;
    #[cfg(target_os = "windows")]
    {
        if let Err(error) = crate::windows::attach_devtools_shortcut(app, &overview) {
            eprintln!("[devtools] could not attach overview Ctrl+Shift+I: {error}");
        }
        if let Err(error) = crate::windows::attach_devtools_context_menu(app, &overview) {
            eprintln!("[devtools] could not attach overview Inspect menu: {error}");
        }
    }

    let app_handle = app.clone();
    overview.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let _ = app_handle.emit("overview-closed", ());
        }
    });
    overview
        .show()
        .map_err(|error| format!("Could not show the workspace overview: {error}"))?;
    overview
        .set_focus()
        .map_err(|error| format!("Could not focus the workspace overview: {error}"))?;
    set_windows_shell_layer(app, &overview, "top")?;
    Ok(())
}
