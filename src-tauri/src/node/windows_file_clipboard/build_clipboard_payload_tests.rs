use std::path::Path;

use windows::{Win32::UI::Shell::DROPFILES, core::BOOL};

use super::build_clipboard_payload::build_clipboard_payload;

#[test]
fn clipboard_payload_matches_the_wide_dropfiles_format() {
    let path = Path::new(r"C:\Omni\source.txt");
    let (data, move_effect) = build_clipboard_payload(&[path], true);
    assert_eq!(
        &data[..4],
        &(std::mem::size_of::<DROPFILES>() as u32).to_le_bytes()
    );
    assert_eq!(&data[12..16], &BOOL(0).0.to_le_bytes());
    assert_eq!(&data[16..20], &BOOL(1).0.to_le_bytes());
    assert_eq!(
        &data[20..],
        &[
            67, 0, 58, 0, 92, 0, 79, 0, 109, 0, 110, 0, 105, 0, 92, 0, 115, 0, 111, 0, 117, 0, 114,
            0, 99, 0, 101, 0, 46, 0, 116, 0, 120, 0, 116, 0, 0, 0, 0, 0,
        ]
    );
    assert_eq!(move_effect, 2u32.to_le_bytes());

    let (_, copy_effect) = build_clipboard_payload(&[path], false);
    assert_eq!(copy_effect, 1u32.to_le_bytes());
}
