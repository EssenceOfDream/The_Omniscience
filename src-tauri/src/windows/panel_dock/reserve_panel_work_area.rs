use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Shell::{SHAppBarMessage, ABM_NEW, ABM_QUERYPOS, ABM_SETPOS},
        WindowsAndMessaging::{GetWindowRect, SetWindowPos, SWP_NOACTIVATE},
    },
};

use super::{
    appbar_data::appbar_data, remove_panel_dock::remove_panel_dock,
    reserve_work_area::reserve_work_area, state::with_appbar_state,
};
use crate::windows::monitor_bounds::get_monitor_bounds;

pub(crate) fn reserve_panel_work_area(
    hwnd: usize,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<bool, String> {
    if hwnd == 0 {
        return Err("A valid shell panel handle is required".to_string());
    }
    if width <= 0 || height <= 0 {
        return Err("Valid shell panel bounds are required".to_string());
    }
    let window = HWND(hwnd as *mut _);
    let monitor = get_monitor_bounds(hwnd, "panel")?;
    let requested = RECT {
        left: x,
        top: y,
        right: x.saturating_add(width.max(1)),
        bottom: y.saturating_add(height.max(1)),
    };
    with_appbar_state(|state| {
        if state.original_work_area.is_none() {
            super::capture_original_work_area::capture_original_work_area(state)?;
        }
        state.rectangles.insert(hwnd, requested);

        let position_fallback = |state: &mut super::appbar_state::AppBarState| {
            if !reserve_work_area(state, monitor)? {
                return Ok(false);
            }
            if unsafe {
                SetWindowPos(
                    window,
                    Some(HWND((-1isize) as *mut _)),
                    requested.left,
                    requested.top,
                    width.max(1),
                    height.max(1),
                    SWP_NOACTIVATE,
                )
                .is_ok()
            } {
                return Ok(true);
            }
            super::restore_work_area::restore_work_area(state)?;
            Ok(false)
        };

        if !state.appbars.contains(&hwnd) {
            let mut data = appbar_data(hwnd, requested);
            if unsafe { SHAppBarMessage(ABM_NEW, &mut data) } == 0 {
                return position_fallback(state);
            }
            state.appbars.insert(hwnd);
        }
        let mut data = appbar_data(hwnd, requested);
        if unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut data) } == 0 {
            remove_panel_dock(state, hwnd)?;
            return position_fallback(state);
        }
        let positioned = data.rc;
        state.rectangles.insert(hwnd, positioned);
        if unsafe { SHAppBarMessage(ABM_SETPOS, &mut data) } == 0 {
            remove_panel_dock(state, hwnd)?;
            return position_fallback(state);
        }
        let positioned_width = positioned.right - positioned.left;
        let positioned_height = positioned.bottom - positioned.top;
        let work_area_reserved = reserve_work_area(state, monitor)?;
        let moved = unsafe {
            SetWindowPos(
                window,
                Some(HWND((-1isize) as *mut _)),
                positioned.left,
                positioned.top,
                positioned_width,
                positioned_height,
                SWP_NOACTIVATE,
            )
        }
        .is_ok();
        let mut actual = RECT::default();
        let at_requested_bounds = unsafe { GetWindowRect(window, &mut actual) }.is_ok()
            && actual.left == positioned.left
            && actual.top == positioned.top
            && actual.right - actual.left == positioned_width
            && actual.bottom - actual.top == positioned_height;
        if moved
            && at_requested_bounds
            && work_area_reserved
            && super::is_work_area_reserved::is_work_area_reserved(state)?
        {
            return Ok(true);
        }
        remove_panel_dock(state, hwnd)?;
        position_fallback(state)
    })
}
