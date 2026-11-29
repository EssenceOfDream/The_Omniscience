use windows::Win32::{
    Foundation::{ERROR_SUCCESS, GetLastError, SetLastError},
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos,
        WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    },
};

use tauri::WebviewWindow;

use super::set_window_app_user_model_id::set_window_app_user_model_id;

pub(crate) fn configure_program_window_taskbar(
    window: &WebviewWindow,
    label: &str,
) -> Result<(), String> {
    let hwnd = window
        .hwnd()
        .map_err(|error| format!("Could not read {label} window handle: {error}"))?;
    let app_user_model_id = format!(
        "com.essenceofdream.omniscience.window.{}.{}",
        std::process::id(),
        label
    );
    set_window_app_user_model_id(hwnd, &app_user_model_id)?;

    unsafe { SetLastError(ERROR_SUCCESS) };
    let extended_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    if extended_style == 0 {
        let error = unsafe { GetLastError() };
        if error != ERROR_SUCCESS {
            return Err(format!("Could not read {label} window style: {error:?}"));
        }
    }
    let extended_style =
        (extended_style | WS_EX_APPWINDOW.0 as isize) & !(WS_EX_TOOLWINDOW.0 as isize);
    unsafe { SetLastError(ERROR_SUCCESS) };
    let previous_style = unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, extended_style) };
    if previous_style == 0 {
        let error = unsafe { GetLastError() };
        if error != ERROR_SUCCESS {
            return Err(format!(
                "Could not expose {label} in the Explorer taskbar: {error:?}"
            ));
        }
    }

    unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED
                | SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_NOOWNERZORDER
                | SWP_NOACTIVATE,
        )
    }
    .map_err(|error| format!("Could not refresh {label} taskbar style: {error}"))?;

    Ok(())
}
