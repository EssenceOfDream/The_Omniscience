use std::{
    thread::{self, Builder},
    time::Duration,
};

use tauri::{AppHandle, Manager, WebviewWindow};

use super::{root_label, underlay_bounds, underlay_label};

#[cfg(target_os = "windows")]
use windows::Win32::{
    Foundation::RECT,
    UI::WindowsAndMessaging::{
        GetWindowRect, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SetWindowPos,
    },
};

const POLL_INTERVAL: Duration = Duration::from_millis(16);
const BOUNDS_TOLERANCE: f64 = 0.25;

pub(super) fn start(app: AppHandle, main_label: String) -> Result<(), String> {
    let thread_name = format!("underlay-monitor-{main_label}");
    Builder::new()
        .name(thread_name)
        .spawn(move || monitor(app, main_label))
        .map_err(|error| format!("Could not start the underlay bounds monitor: {error}"))?;
    Ok(())
}

fn monitor(app: AppHandle, main_label: String) {
    let mut underlay_visible = true;
    let mut last_error = None;

    loop {
        let Some(main) = app.get_webview_window(&main_label) else {
            break;
        };
        let Some(underlay) = app.get_webview_window(&underlay_label(&main_label)) else {
            break;
        };

        match synchronize_bounds(&app, &main_label, &main, &underlay, &mut underlay_visible) {
            Ok(()) => last_error = None,
            Err(error) => {
                if last_error.as_ref() != Some(&error) {
                    eprintln!("[underlay] bounds monitor failed for {main_label}: {error}");
                    last_error = Some(error);
                }
            }
        }

        thread::sleep(POLL_INTERVAL);
    }
}

fn synchronize_bounds(
    app: &AppHandle,
    main_label: &str,
    main: &WebviewWindow,
    underlay: &WebviewWindow,
    underlay_visible: &mut bool,
) -> Result<(), String> {
    let state_window = app
        .get_webview_window(&root_label(main_label))
        .unwrap_or_else(|| main.clone());
    if state_window
        .is_minimized()
        .map_err(|error| format!("Could not check whether {main_label} is minimized: {error}"))?
    {
        if *underlay_visible {
            underlay
                .hide()
                .map_err(|error| format!("Could not hide underlay for {main_label}: {error}"))?;
            *underlay_visible = false;
        }
        return Ok(());
    }

    let Some((x, y, width, height)) = underlay_bounds(app, main_label)? else {
        return Ok(());
    };
    let scale_factor = main
        .scale_factor()
        .map_err(|error| format!("Could not read scale factor for {main_label}: {error}"))?;
    let target_bounds = (x, y, width, height);
    #[cfg(target_os = "windows")]
    synchronize_native_bounds(main, underlay, scale_factor, target_bounds, main_label)?;
    #[cfg(not(target_os = "windows"))]
    synchronize_tauri_bounds(underlay, scale_factor, target_bounds, main_label)?;

    if !*underlay_visible {
        underlay
            .show()
            .map_err(|error| format!("Could not show underlay for {main_label}: {error}"))?;
        #[cfg(target_os = "windows")]
        place_underlay_behind_main(main, underlay, main_label)?;
        *underlay_visible = true;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn synchronize_native_bounds(
    main: &WebviewWindow,
    underlay: &WebviewWindow,
    scale_factor: f64,
    (x, y, width, height): (f64, f64, f64, f64),
    main_label: &str,
) -> Result<(), String> {
    let hwnd = underlay
        .hwnd()
        .map_err(|error| format!("Could not read underlay handle for {main_label}: {error}"))?;
    let main_hwnd = main
        .hwnd()
        .map_err(|error| format!("Could not read content handle for {main_label}: {error}"))?;
    let mut current = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut current) }
        .map_err(|error| format!("Could not read underlay bounds for {main_label}: {error}"))?;

    let position = tauri::LogicalPosition::new(x, y).to_physical::<i32>(scale_factor);
    let size = tauri::LogicalSize::new(width, height).to_physical::<u32>(scale_factor);
    let current_bounds = [
        current.left as f64,
        current.top as f64,
        (current.right - current.left) as f64,
        (current.bottom - current.top) as f64,
    ];
    let target_bounds = [
        position.x as f64,
        position.y as f64,
        size.width as f64,
        size.height as f64,
    ];

    if coordinates_differ(
        current_bounds[..2].try_into().unwrap(),
        target_bounds[..2].try_into().unwrap(),
    ) || coordinates_differ(
        current_bounds[2..].try_into().unwrap(),
        target_bounds[2..].try_into().unwrap(),
    ) {
        unsafe {
            SetWindowPos(
                hwnd,
                Some(main_hwnd),
                position.x,
                position.y,
                size.width as i32,
                size.height as i32,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            )
        }
        .map_err(|error| format!("Could not update underlay bounds for {main_label}: {error}"))?;
    }

    Ok(())
}

#[cfg(target_os = "windows")]
fn place_underlay_behind_main(
    main: &WebviewWindow,
    underlay: &WebviewWindow,
    main_label: &str,
) -> Result<(), String> {
    let hwnd = underlay
        .hwnd()
        .map_err(|error| format!("Could not read underlay handle for {main_label}: {error}"))?;
    let main_hwnd = main
        .hwnd()
        .map_err(|error| format!("Could not read content handle for {main_label}: {error}"))?;
    unsafe {
        SetWindowPos(
            hwnd,
            Some(main_hwnd),
            0,
            0,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOMOVE | SWP_NOSIZE,
        )
    }
    .map_err(|error| format!("Could not place underlay behind {main_label}: {error}"))
}

#[cfg(not(target_os = "windows"))]
fn synchronize_tauri_bounds(
    underlay: &WebviewWindow,
    scale_factor: f64,
    (x, y, width, height): (f64, f64, f64, f64),
    main_label: &str,
) -> Result<(), String> {
    let current_position = underlay
        .inner_position()
        .map_err(|error| format!("Could not read underlay position for {main_label}: {error}"))?
        .to_logical::<f64>(scale_factor);
    let current_size = underlay
        .inner_size()
        .map_err(|error| format!("Could not read underlay size for {main_label}: {error}"))?
        .to_logical::<f64>(scale_factor);

    if coordinates_differ([current_position.x, current_position.y], [x, y]) {
        underlay
            .set_position(tauri::Position::Logical(tauri::LogicalPosition::new(x, y)))
            .map_err(|error| {
                format!("Could not update underlay position for {main_label}: {error}")
            })?;
    }
    if coordinates_differ([current_size.width, current_size.height], [width, height]) {
        underlay
            .set_size(tauri::Size::Logical(tauri::LogicalSize::new(width, height)))
            .map_err(|error| format!("Could not update underlay size for {main_label}: {error}"))?;
    }

    Ok(())
}

fn coordinates_differ(current: [f64; 2], target: [f64; 2]) -> bool {
    current
        .iter()
        .zip(target)
        .any(|(current, target)| (current - target).abs() > BOUNDS_TOLERANCE)
}

#[cfg(test)]
mod tests {
    use super::coordinates_differ;

    #[test]
    fn monitor_ignores_subpixel_jitter_but_detects_position_and_size_changes() {
        assert!(!coordinates_differ([10.0, 20.0], [10.2, 20.1]));
        assert!(coordinates_differ([10.0, 20.0], [11.0, 20.0]));
        assert!(coordinates_differ([300.0, 200.0], [301.0, 200.0]));
    }
}
