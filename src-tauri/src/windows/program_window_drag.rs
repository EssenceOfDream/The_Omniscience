mod active_drags;
mod applier;
mod bounds;
mod calculate_next_bounds;
mod clamp_to_work_area;
mod coalescer;
mod cursor_position;
mod reader;

use std::{
    sync::{Arc, Mutex},
    thread::Builder,
};

use serde_json::{Value, json};
use tauri::WebviewWindow;
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::{
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{GetCursorPos, GetWindowRect, IsWindow, SetCursorPos},
    },
};

use self::{
    active_drags::{ACTIVE_DRAGS, remove as remove_active_drag},
    applier::apply_drag_updates,
    bounds::DragBounds,
    coalescer::DragCoalescer,
    cursor_position::cursor_position,
    reader::read_drag_updates,
};

pub(super) fn prepare(
    window: Option<&WebviewWindow>,
    hwnd: usize,
    mode: &str,
    direction: &str,
) -> Result<Value, String> {
    let native_window = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(Some(native_window)) }.as_bool() {
        return Ok(json!({
            "ok": false,
            "abort": true,
            "abortReason": "invalid-window"
        }));
    }

    {
        let active = ACTIVE_DRAGS
            .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
            .lock()
            .map_err(|_| "Active window drag state is unavailable".to_string())?;
        if active.contains(&hwnd) {
            return Ok(json!({
                "ok": false,
                "abort": true,
                "abortReason": "drag-already-active"
            }));
        }
    }

    if let Some(window) = window {
        if window
            .is_minimized()
            .map_err(|error| format!("Could not inspect the window before dragging: {error}"))?
        {
            window.unminimize().map_err(|error| {
                format!("Could not restore the window before dragging: {error}")
            })?;
        }
        if !window
            .is_visible()
            .map_err(|error| format!("Could not inspect the window before dragging: {error}"))?
        {
            window
                .show()
                .map_err(|error| format!("Could not show the window before dragging: {error}"))?;
        }
        window
            .set_focus()
            .map_err(|error| format!("Could not focus the window before dragging: {error}"))?;
    } else {
        let _ = super::native_window_focus::focus_window(native_window);
    }

    let mut rect = RECT::default();
    if unsafe { GetWindowRect(native_window, &mut rect) }.is_err() {
        return Ok(json!({
            "ok": false,
            "abort": true,
            "abortReason": "bounds-unavailable"
        }));
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Ok(json!({
            "ok": false,
            "abort": true,
            "abortReason": "invalid-bounds"
        }));
    }
    let initial = DragBounds {
        x: rect.left,
        y: rect.top,
        width,
        height,
    };

    let dpi = unsafe { GetDpiForWindow(native_window) };
    let dpi = if dpi == 0 { 96 } else { dpi };
    let (cursor_x, cursor_y) = cursor_position(initial, mode, direction, dpi, window.is_some());
    if unsafe { SetCursorPos(cursor_x, cursor_y) }.is_err() {
        return Ok(json!({
            "ok": false,
            "abort": true,
            "abortReason": "cursor-position-failed"
        }));
    }
    let mut cursor = POINT::default();
    if unsafe { GetCursorPos(&mut cursor) }.is_err() {
        return Ok(json!({
            "ok": false,
            "abort": true,
            "abortReason": "cursor-position-unavailable"
        }));
    }

    let dpi_scale = dpi as f64 / 96.0;
    let min_width = (120.0 * dpi_scale).round_ties_even() as i32;
    let min_height = (80.0 * dpi_scale).round_ties_even() as i32;
    let coalescer = Arc::new(DragCoalescer::default());

    {
        let mut active = ACTIVE_DRAGS
            .get_or_init(|| Mutex::new(std::collections::HashSet::new()))
            .lock()
            .map_err(|_| "Active window drag state is unavailable".to_string())?;
        if !active.insert(hwnd) {
            return Ok(json!({
                "ok": false,
                "abort": true,
                "abortReason": "drag-already-active"
            }));
        }
    }

    let applier_coalescer = Arc::clone(&coalescer);
    if let Err(error) = Builder::new()
        .name(format!("window-drag-applier-{hwnd}"))
        .spawn(move || apply_drag_updates(hwnd, applier_coalescer))
    {
        remove_active_drag(hwnd)?;
        return Err(format!("Could not start the window drag applier: {error}"));
    }

    let reader_coalescer = Arc::clone(&coalescer);
    let mode = mode.to_string();
    let direction = direction.to_string();
    if let Err(error) = Builder::new()
        .name(format!("window-drag-reader-{hwnd}"))
        .spawn(move || {
            read_drag_updates(
                hwnd,
                initial,
                (cursor.x, cursor.y),
                mode,
                direction,
                min_width,
                min_height,
                reader_coalescer,
            )
        })
    {
        coalescer.stop()?;
        remove_active_drag(hwnd)?;
        return Err(format!("Could not start the window drag reader: {error}"));
    }

    Ok(json!({
        "ok": true,
        "bounds": {
            "x": initial.x,
            "y": initial.y,
            "width": initial.width,
            "height": initial.height
        },
        "cursor": { "x": cursor.x, "y": cursor.y },
        "nativeDrag": true
    }))
}
