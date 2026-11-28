use super::set_shell_window_layer;

#[test]
fn rejects_unsupported_window_layers() {
    assert_eq!(
        set_shell_window_layer(0, "unsupported"),
        Err("Unsupported shell window layer".to_string())
    );
}
