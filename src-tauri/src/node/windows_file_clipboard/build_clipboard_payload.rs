use std::{mem::size_of, os::windows::ffi::OsStrExt, path::Path};

use windows::{
    Win32::{Foundation::POINT, UI::Shell::DROPFILES},
    core::BOOL,
};

pub(super) fn build_clipboard_payload(
    paths: &[impl AsRef<Path>],
    is_cut: bool,
) -> (Vec<u8>, [u8; 4]) {
    let mut path_data = Vec::new();
    for path in paths {
        path_data.extend(path.as_ref().as_os_str().encode_wide());
        path_data.push(0);
    }
    path_data.push(0);

    let drop_header = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        pt: POINT { x: 0, y: 0 },
        fNC: BOOL(0),
        fWide: BOOL(1),
    };
    let mut drop_data = Vec::with_capacity(size_of::<DROPFILES>() + path_data.len() * 2);
    let header_bytes = unsafe {
        std::slice::from_raw_parts(
            (&drop_header as *const DROPFILES).cast::<u8>(),
            size_of::<DROPFILES>(),
        )
    };
    drop_data.extend_from_slice(header_bytes);
    for unit in path_data {
        drop_data.extend_from_slice(&unit.to_le_bytes());
    }
    let effect = if is_cut { 2u32 } else { 1u32 }.to_le_bytes();
    (drop_data, effect)
}
