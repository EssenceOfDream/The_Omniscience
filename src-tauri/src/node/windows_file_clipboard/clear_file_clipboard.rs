use windows::Win32::{Foundation::HWND, System::DataExchange::EmptyClipboard};

use super::with_open_clipboard::with_open_clipboard;

pub(super) fn clear_file_clipboard(owner: HWND) -> Result<(), String> {
    with_open_clipboard(owner, || unsafe {
        EmptyClipboard()
            .map_err(|error| format!("Could not clear the Windows file clipboard: {error}"))
    })
}
