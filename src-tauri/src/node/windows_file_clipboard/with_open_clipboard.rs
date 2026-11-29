use std::{thread, time::Duration};

use windows::Win32::{
    Foundation::HWND,
    System::DataExchange::{CloseClipboard, OpenClipboard},
};

pub(super) fn with_open_clipboard<T>(
    owner: HWND,
    operation: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let mut opened = false;
    let mut last_error = String::new();
    for attempt in 0..20 {
        match unsafe { OpenClipboard(Some(owner)) } {
            Ok(()) => {
                opened = true;
                break;
            }
            Err(error) => {
                last_error = error.to_string();
                if attempt < 19 {
                    thread::sleep(Duration::from_millis(25));
                }
            }
        }
    }
    if !opened {
        return Err(format!(
            "Could not open the Windows file clipboard: {last_error}"
        ));
    }

    let result = operation();
    let close_result = unsafe { CloseClipboard() }
        .map_err(|error| format!("Could not close the Windows file clipboard: {error}"));
    match (result, close_result) {
        (Err(error), _) => Err(error),
        (Ok(_), Err(error)) => Err(error),
        (Ok(value), Ok(())) => Ok(value),
    }
}
