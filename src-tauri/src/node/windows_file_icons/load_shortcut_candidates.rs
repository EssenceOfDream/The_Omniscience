use std::path::Path;

use super::{
    load_link_candidates::load_link_candidates, load_url_candidates::load_url_candidates,
    types::IconCandidate,
};

pub(super) fn load_shortcut_candidates(path: &Path) -> Result<Vec<IconCandidate>, String> {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "lnk" => load_link_candidates(path),
        "url" => load_url_candidates(path),
        _ => Ok(Vec::new()),
    }
}
