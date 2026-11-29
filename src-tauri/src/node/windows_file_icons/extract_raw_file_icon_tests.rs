use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};

use super::extract_raw_file_icon;

#[test]
fn embeds_supported_image_bytes_without_reencoding_them() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path =
        std::env::temp_dir().join(format!("omni-raw-icon-{}-{unique}.svg", std::process::id()));
    let bytes = b"<svg></svg>";
    fs::write(&path, bytes).unwrap();

    let icon = extract_raw_file_icon(&path, "svg").unwrap().unwrap();

    assert_eq!(
        icon,
        format!("data:image/svg+xml;base64,{}", STANDARD.encode(bytes))
    );
    fs::remove_file(path).unwrap();
}
