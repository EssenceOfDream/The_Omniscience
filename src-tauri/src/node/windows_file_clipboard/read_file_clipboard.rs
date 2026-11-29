use windows::{
    Win32::{
        Foundation::{HGLOBAL, HWND},
        System::{
            DataExchange::{
                GetClipboardData, IsClipboardFormatAvailable, RegisterClipboardFormatW,
            },
            Memory::{GlobalLock, GlobalUnlock},
            Ole::CF_HDROP,
        },
        UI::Shell::{DragQueryFileW, HDROP},
    },
    core::w,
};

use super::{clipboard_snapshot::ClipboardSnapshot, with_open_clipboard::with_open_clipboard};

pub(super) fn read_file_clipboard(owner: HWND) -> Result<ClipboardSnapshot, String> {
    with_open_clipboard(owner, || unsafe {
        let file_format = CF_HDROP.0 as u32;
        if IsClipboardFormatAvailable(file_format).is_err() {
            return Ok(ClipboardSnapshot {
                paths: Vec::new(),
                is_cut: false,
            });
        }
        let file_data = GetClipboardData(file_format)
            .map_err(|error| format!("Could not read Windows file clipboard paths: {error}"))?;
        let drop_handle = HDROP(file_data.0);
        let file_count = DragQueryFileW(drop_handle, u32::MAX, None);
        if file_count == 0 {
            return Err("Windows CF_HDROP contains no file paths".to_string());
        }
        let mut paths = Vec::with_capacity(file_count as usize);
        for index in 0..file_count {
            let length = DragQueryFileW(drop_handle, index, None) as usize;
            if length == 0 {
                continue;
            }
            let mut buffer = vec![0u16; length + 1];
            let copied = DragQueryFileW(drop_handle, index, Some(&mut buffer)) as usize;
            if copied > 0 {
                paths.push(std::path::PathBuf::from(String::from_utf16_lossy(
                    &buffer[..copied],
                )));
            }
        }
        let effect_format = RegisterClipboardFormatW(w!("Preferred DropEffect"));
        let is_cut = if effect_format == 0 || IsClipboardFormatAvailable(effect_format).is_err() {
            false
        } else {
            match GetClipboardData(effect_format) {
                Ok(effect_data) => {
                    let effect_memory = HGLOBAL(effect_data.0);
                    let effect_pointer = GlobalLock(effect_memory);
                    if effect_pointer.is_null() {
                        false
                    } else {
                        let effect = std::ptr::read_unaligned(effect_pointer.cast::<u32>());
                        let _ = GlobalUnlock(effect_memory);
                        effect == 2
                    }
                }
                Err(_) => false,
            }
        };
        Ok(ClipboardSnapshot { paths, is_cut })
    })
}
