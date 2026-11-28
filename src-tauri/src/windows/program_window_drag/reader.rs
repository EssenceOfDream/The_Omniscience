use std::{sync::Arc, thread, time::Duration};

use windows::Win32::{
    Foundation::{HWND, POINT},
    UI::{
        Input::KeyboardAndMouse::GetAsyncKeyState,
        WindowsAndMessaging::{GetCursorPos, IsWindow},
    },
};

use super::{
    active_drags::remove as remove_active_drag, bounds::DragBounds,
    calculate_next_bounds::calculate_next_bounds, clamp_to_work_area::clamp_to_work_area,
    coalescer::DragCoalescer,
};

pub(super) fn read_drag_updates(
    hwnd: usize,
    initial: DragBounds,
    start_cursor: (i32, i32),
    mode: String,
    direction: String,
    min_width: i32,
    min_height: i32,
    coalescer: Arc<DragCoalescer>,
) {
    let window = HWND(hwnd as *mut _);
    while (unsafe { GetAsyncKeyState(0x01) } & i16::MIN) != 0
        && unsafe { IsWindow(Some(window)) }.as_bool()
    {
        let mut cursor = POINT::default();
        if unsafe { GetCursorPos(&mut cursor) }.is_ok() {
            let next = calculate_next_bounds(
                initial,
                cursor.x - start_cursor.0,
                cursor.y - start_cursor.1,
                &mode,
                &direction,
                min_width,
                min_height,
            );
            match clamp_to_work_area(next) {
                Ok(bounds) => {
                    if let Err(error) = coalescer.set_pending(bounds) {
                        eprintln!("{error}");
                        break;
                    }
                }
                Err(error) => {
                    eprintln!("{error}");
                    break;
                }
            }
        }
        thread::sleep(Duration::from_millis(8));
    }

    if let Err(error) = coalescer.stop() {
        eprintln!("{error}");
    }
    if let Err(error) = remove_active_drag(hwnd) {
        eprintln!("{error}");
    }
}
