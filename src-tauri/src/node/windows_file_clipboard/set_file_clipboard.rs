use std::path::Path;

use windows::{
    Win32::{
        Foundation::{GlobalFree, HANDLE, HGLOBAL},
        System::{
            DataExchange::{EmptyClipboard, RegisterClipboardFormatW, SetClipboardData},
            Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock},
            Ole::CF_HDROP,
        },
    },
    core::w,
};

use super::{
    build_clipboard_payload::build_clipboard_payload, with_open_clipboard::with_open_clipboard,
};

pub(super) fn set_file_clipboard(paths: &[impl AsRef<Path>], is_cut: bool) -> Result<(), String> {
    let (drop_data, effect) = build_clipboard_payload(paths, is_cut);

    with_open_clipboard(|| unsafe {
        EmptyClipboard()
            .map_err(|error| format!("Could not clear the Windows file clipboard: {error}"))?;

        let set_global_data = |format: u32, bytes: &[u8], description: &str| {
            let memory = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len())
                .map_err(|error| format!("Could not allocate {description}: {error}"))?;
            let pointer = GlobalLock(memory);
            if pointer.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(format!("Could not lock {description}"));
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), pointer.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(memory);
            match SetClipboardData(format, Some(HANDLE(memory.0))) {
                Ok(_) => Ok(()),
                Err(error) => {
                    let _ = GlobalFree(Some(HGLOBAL(memory.0)));
                    Err(format!("Could not set {description}: {error}"))
                }
            }
        };

        let effect_format = RegisterClipboardFormatW(w!("Preferred DropEffect"));
        if effect_format == 0 {
            return Err("Could not register the Preferred DropEffect clipboard format".to_string());
        }
        set_global_data(effect_format, &effect, "Windows file clipboard effect")?;
        set_global_data(
            CF_HDROP.0 as u32,
            &drop_data,
            "Windows file clipboard paths",
        )
    })
}
