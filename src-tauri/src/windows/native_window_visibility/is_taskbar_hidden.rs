pub(crate) fn is_taskbar_hidden(
    visible: bool,
    tool_window: bool,
    layered: bool,
    has_owner: bool,
    app_window: bool,
) -> bool {
    !visible || tool_window || layered || (has_owner && !app_window)
}
