use std::{fs, path::Path};

use base64::{Engine as _, engine::general_purpose::STANDARD};

pub(super) fn extract_raw_file_icon(
    path: &Path,
    extension: &str,
) -> Result<Option<String>, String> {
    let mime = match extension {
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "gif" => "image/gif",
        "jpeg" => "image/jpeg",
        "jpg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        _ => return Ok(None),
    };
    let bytes = fs::read(path)
        .map_err(|error| format!("Could not read image {}: {error}", path.display()))?;
    Ok(Some(format!(
        "data:{mime};base64,{}",
        STANDARD.encode(bytes)
    )))
}

#[cfg(test)]
#[path = "extract_raw_file_icon_tests.rs"]
mod tests;
