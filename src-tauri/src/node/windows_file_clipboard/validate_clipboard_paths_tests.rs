use std::{fs, time::SystemTime};

use serde_json::json;

use super::validate_clipboard_paths::validate_clipboard_paths;

#[test]
fn clipboard_paths_require_existing_absolute_files() {
    let unique = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("omni-clipboard-paths-{unique}"));
    fs::create_dir_all(&root).unwrap();
    let path = root.join("clipboard.txt");
    fs::write(&path, "clipboard").unwrap();

    assert_eq!(
        validate_clipboard_paths(&json!({ "paths": [path] })).unwrap(),
        vec![root.join("clipboard.txt")]
    );
    assert_eq!(
        validate_clipboard_paths(&json!({ "paths": ["relative.txt"] })).unwrap_err(),
        "An absolute file path is required"
    );
    assert_eq!(
        validate_clipboard_paths(&json!({ "paths": [root.join("missing.txt")] })).unwrap_err(),
        format!(
            "A clipboard file no longer exists: {}",
            root.join("missing.txt").display()
        )
    );
    fs::remove_dir_all(root).unwrap();
}
