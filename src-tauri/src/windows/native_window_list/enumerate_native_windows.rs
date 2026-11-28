use serde_json::Value;
use windows::Win32::{
    Foundation::LPARAM,
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT, SetThreadDpiAwarenessContext},
        WindowsAndMessaging::{EnumWindows, GA_ROOT, GetAncestor, GetForegroundWindow},
    },
};

use super::{collect_window::collect_window, list_state::NativeWindowListState};

pub(crate) fn enumerate_native_windows() -> Result<Vec<Value>, String> {
    let previous_dpi_context =
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT(-3isize as _)) };
    if previous_dpi_context.0.is_null() {
        return Err("Could not enable per-monitor DPI awareness for native windows".to_string());
    }

    let foreground = unsafe { GetForegroundWindow() };
    let foreground_owner = unsafe { GetAncestor(foreground, GA_ROOT) };
    let mut state = NativeWindowListState {
        foreground: if foreground_owner.0.is_null() {
            foreground
        } else {
            foreground_owner
        },
        own_pid: std::process::id(),
        windows: Vec::new(),
        error: None,
    };
    let enumeration_result = unsafe {
        EnumWindows(
            Some(collect_window),
            LPARAM(&mut state as *mut NativeWindowListState as isize),
        )
    };
    let restored_dpi_context = unsafe { SetThreadDpiAwarenessContext(previous_dpi_context) };
    if restored_dpi_context.0.is_null() {
        return Err("Could not restore native window enumeration DPI awareness".to_string());
    }
    if let Some(error) = state.error {
        return Err(error);
    }
    enumeration_result.map_err(|error| format!("Could not enumerate native windows: {error}"))?;

    Ok(state.windows)
}
