use std::{fs, path::Path, path::PathBuf};

use super::{
    expand_environment_variables::expand_environment_variables,
    resolve_candidate_path::resolve_candidate_path, types::IconCandidate,
};

pub(super) fn load_url_candidates(path: &Path) -> Result<Vec<IconCandidate>, String> {
    let content = fs::read_to_string(path).map_err(|error| {
        format!(
            "Could not read internet shortcut {}: {error}",
            path.display()
        )
    })?;
    let mut icon_path = None;
    let mut icon_index = 0;
    let mut has_icon_index = false;
    for line in content.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("IconFile") && icon_path.is_none() {
            icon_path = Some(value.trim().trim_matches('"').to_string());
        } else if key.trim().eq_ignore_ascii_case("IconIndex") && !has_icon_index {
            if let Ok(index) = value.trim().parse::<i32>() {
                icon_index = index;
                has_icon_index = true;
            }
        }
    }

    let Some(icon_path) = icon_path.filter(|value| !value.is_empty()) else {
        return Ok(Vec::new());
    };
    let icon_path = PathBuf::from(expand_environment_variables(&icon_path));
    Ok(vec![IconCandidate {
        path: resolve_candidate_path(path, icon_path),
        index: icon_index,
    }])
}

#[cfg(test)]
#[path = "load_url_candidates_tests.rs"]
mod tests;
