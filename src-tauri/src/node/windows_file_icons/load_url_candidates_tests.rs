use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

use super::load_url_candidates;

#[test]
fn reads_relative_icon_paths_and_negative_resource_indices() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "omni-url-icon-candidate-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&root).unwrap();
    let shortcut = root.join("Browser.url");
    fs::write(
        &shortcut,
        "[InternetShortcut]\nIconFile=Assets/icons.dll\nIconIndex=-3\n",
    )
    .unwrap();

    let candidates = load_url_candidates(&shortcut).unwrap();

    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].path, root.join("Assets").join("icons.dll"));
    assert_eq!(candidates[0].index, -3);
    fs::remove_dir_all(root).unwrap();
}
