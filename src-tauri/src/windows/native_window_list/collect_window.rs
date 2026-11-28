use windows::{
    Win32::Foundation::{HWND, LPARAM},
    core::BOOL,
};

use super::{list_state::NativeWindowListState, read_native_window::read_native_window};

pub(super) unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let state = unsafe { &mut *(lparam.0 as *mut NativeWindowListState) };
    match read_native_window(hwnd, state) {
        Ok(Some(window)) => state.windows.push(window),
        Ok(None) => {}
        Err(error) => {
            state.error = Some(error);
            return BOOL(0);
        }
    }
    BOOL(1)
}
