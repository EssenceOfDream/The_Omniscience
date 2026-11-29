use std::{
    collections::HashSet,
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

use serde_json::Value;

use super::collect_start_menu_shortcuts;

#[test]
fn collects_only_shortcuts_and_deduplicates_case_insensitive_paths() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "omni-native-app-shortcuts-{}-{unique}",
        std::process::id()
    ));
    let nested = root.join("Utilities");
    fs::create_dir_all(&nested).unwrap();
    let shortcut = root.join("Editor.lnk");
    let internet_shortcut = nested.join("Browser.URL");
    fs::write(&shortcut, []).unwrap();
    fs::write(&internet_shortcut, []).unwrap();
    fs::write(root.join("ignored.exe"), []).unwrap();

    let mut apps = Vec::<Value>::new();
    let mut seen = HashSet::new();
    collect_start_menu_shortcuts(&root, &mut apps, &mut seen).unwrap();
    collect_start_menu_shortcuts(&root, &mut apps, &mut seen).unwrap();

    assert_eq!(apps.len(), 2);
    assert!(apps.iter().any(|app| {
        app["id"] == format!("native:{}", shortcut.to_string_lossy().to_lowercase())
            && app["name"] == "Editor"
            && app["launchType"] == "shortcut"
    }));
    assert!(apps.iter().any(|app| {
        app["id"]
            == format!(
                "native:{}",
                internet_shortcut.to_string_lossy().to_lowercase()
            )
            && app["name"] == "Browser"
    }));

    fs::remove_dir_all(root).unwrap();
}
