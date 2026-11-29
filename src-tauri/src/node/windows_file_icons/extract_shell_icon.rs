use std::{mem::zeroed, os::windows::ffi::OsStrExt, path::Path};

use windows::{
    Win32::UI::{
        Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW},
        WindowsAndMessaging::{DestroyIcon, HICON},
    },
    core::PCWSTR,
};

use super::encode_hicon_png::encode_hicon_png;

#[link(name = "user32")]
unsafe extern "system" {
    fn PrivateExtractIconsW(
        file_name: *const u16,
        icon_index: i32,
        icon_width: i32,
        icon_height: i32,
        icon_handles: *mut HICON,
        resource_ids: *mut u32,
        icon_count: u32,
        flags: u32,
    ) -> u32;
}

pub(super) fn extract_shell_icon(path: &Path, icon_index: i32) -> Result<Option<String>, String> {
    let wide_path = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let mut icon = HICON::default();
    let extracted = unsafe {
        PrivateExtractIconsW(
            wide_path.as_ptr(),
            icon_index,
            48,
            48,
            &mut icon,
            std::ptr::null_mut(),
            1,
            0,
        )
    };
    if extracted == 0 || icon.0.is_null() {
        let mut file_info = unsafe { zeroed::<SHFILEINFOW>() };
        let result = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide_path.as_ptr()),
                Default::default(),
                Some(&mut file_info),
                std::mem::size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if result == 0 || file_info.hIcon.0.is_null() {
            return Ok(None);
        }
        icon = file_info.hIcon;
    }

    let encoded = encode_hicon_png(icon);
    let _ = unsafe { DestroyIcon(icon) };
    encoded
        .map(|bytes| {
            use base64::{Engine as _, engine::general_purpose::STANDARD};
            Some(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
        })
        .map_err(|error| format!("Could not encode the icon for {}: {error}", path.display()))
}
