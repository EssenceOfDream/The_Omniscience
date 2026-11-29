use std::{fs, path::Path};

use super::{
    extract_raw_file_icon::extract_raw_file_icon, extract_shell_icon::extract_shell_icon,
    load_shortcut_candidates::load_shortcut_candidates,
};

pub(super) fn extract_file_icon(path: &Path) -> Result<Option<String>, String> {
    let mut candidates = load_shortcut_candidates(path)?;
    candidates.push(super::types::IconCandidate {
        path: path.to_path_buf(),
        index: 0,
    });

    for candidate in candidates {
        if !candidate.path.exists() {
            continue;
        }
        let extension = candidate
            .path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if let Some(icon) = extract_raw_file_icon(&candidate.path, &extension)? {
            return Ok(Some(icon));
        }
        if let Some(icon) = extract_shell_icon(&candidate.path, candidate.index)? {
            return Ok(Some(icon));
        }
    }

    if fs::metadata(path).is_err() {
        return Err(format!(
            "Icon source is no longer available: {}",
            path.display()
        ));
    }
    Ok(None)
}
