use base64::{Engine, engine::general_purpose::STANDARD};
use windows::Win32::{
    Foundation::{ERROR_SUCCESS, GetLastError, SetLastError},
    UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW, SetWindowPos,
        WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    },
};

use tauri::{AppHandle, WebviewWindow};

use super::set_window_app_user_model_id::set_window_app_user_model_id;

pub(crate) fn configure_program_window_taskbar(
    app: &AppHandle,
    taskbar_window: &WebviewWindow,
    content_window: &WebviewWindow,
    label: &str,
    fallback_icon: Option<&str>,
) -> Result<(), String> {
    let hwnd = taskbar_window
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

    if let Some(icon) = fallback_icon {
        match decode_icon_data_url(icon) {
            Ok(bytes) => match decode_rgba_icon(&bytes) {
                Ok(rgba) => {
                    let image = tauri::image::Image::new_owned(rgba.clone(), 32, 32);
                    if let Err(error) = taskbar_window.set_icon(image.clone()) {
                        eprintln!("[taskbar] could not set the fallback icon for {label}: {error}");
                    }
                    if let Err(error) = content_window.set_icon(image) {
                        eprintln!("[taskbar] could not set the content icon for {label}: {error}");
                    }
                    if let Err(error) =
                        super::super::set_native_taskbar_icon(app, label, taskbar_window, &rgba)
                    {
                        eprintln!(
                            "[taskbar] could not set the Explorer taskbar icon for {label}: {error}"
                        );
                    }
                }
                Err(error) => {
                    eprintln!(
                        "[taskbar] could not decode the fallback icon for {label}; the favicon loader will retry: {error}"
                    );
                }
            },
            Err(error) => {
                eprintln!(
                    "[taskbar] could not read the fallback icon for {label}; the favicon loader will retry: {error}"
                );
            }
        }
    }

    Ok(())
}

fn decode_rgba_icon(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let decoded = image::load_from_memory(bytes)
        .map_err(|error| format!("Could not decode application icon: {error}"))?;
    let thumbnail = decoded.thumbnail(32, 32).to_rgba8();
    let mut canvas = image::RgbaImage::new(32, 32);
    let x = i64::from((32 - thumbnail.width()) / 2);
    let y = i64::from((32 - thumbnail.height()) / 2);
    image::imageops::overlay(&mut canvas, &thumbnail, x, y);
    Ok(canvas.into_raw())
}

fn decode_icon_data_url(icon: &str) -> Result<Vec<u8>, String> {
    let (metadata, encoded) = icon
        .split_once(',')
        .ok_or_else(|| "The application icon is not a data URL".to_string())?;
    if !metadata.starts_with("data:image/") || !metadata.ends_with(";base64") {
        return Err("The application icon data URL is not base64 encoded".to_string());
    }
    STANDARD
        .decode(encoded)
        .map_err(|error| format!("Could not decode application icon data: {error}"))
}
