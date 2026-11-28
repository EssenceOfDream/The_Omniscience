use serde_json::json;

use super::super::dispatch;

#[test]
fn filesystem_dispatch_rejects_relative_paths_and_unsafe_names() {
    assert!(dispatch("list-directory", &json!({ "path": "relative" })).is_err());
    assert!(
        dispatch(
            "create-file",
            &json!({ "parentPath": std::env::temp_dir(), "name": "../escape" })
        )
        .is_err()
    );
}
