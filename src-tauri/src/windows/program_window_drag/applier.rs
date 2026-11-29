use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        IsWindow, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos,
    },
};

use super::{bounds::DragBounds, coalescer::DragCoalescer};

pub(super) fn apply_drag_updates(hwnd: usize, coalescer: Arc<DragCoalescer>) {
    let window = HWND(hwnd as *mut _);
    let mut applied_generation = 0;
    let mut last_bounds: Option<DragBounds> = None;
    let mut frame_clock = Instant::now();

    loop {
        let update = match coalescer.wait_for_next(applied_generation) {
            Ok(Some(update)) => update,
            Ok(None) => break,
            Err(error) => {
                eprintln!("{error}");
                break;
            }
        };
        let (generation, bounds) = update;
        applied_generation = generation;
        last_bounds = Some(bounds);
        if !unsafe { IsWindow(Some(window)) }.as_bool() {
            break;
        }

        if let Err(error) = set_window_bounds(window, bounds, true) {
            eprintln!("Could not update window bounds during drag: {error}");
            break;
        }

        let frame_time = Duration::from_millis(16);
        if let Some(remaining) = frame_time.checked_sub(frame_clock.elapsed()) {
            thread::sleep(remaining);
        }
        frame_clock = Instant::now();
    }

    if unsafe { IsWindow(Some(window)) }.as_bool() {
        if let Some(bounds) = last_bounds {
            if let Err(error) = set_window_bounds(window, bounds, false) {
                eprintln!("Could not apply the final window bounds after dragging: {error}");
            }
        }
    }
}

fn set_window_bounds(
    window: HWND,
    bounds: DragBounds,
    asynchronous: bool,
) -> windows::core::Result<()> {
    let flags = if asynchronous {
        SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS
    } else {
        SWP_NOACTIVATE | SWP_NOZORDER
    };
    unsafe {
        SetWindowPos(
            window,
            None,
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            flags,
        )
    }
}
