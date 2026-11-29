use serde_json::json;

use super::format_native_windows;

#[test]
fn formats_visible_windows_in_focus_order_and_preserves_geometry() {
    let windows = json!([
        {
            "id": "window-1",
            "title": "Zebra",
            "visible": true,
            "taskbarHidden": false,
            "focused": false,
            "x": 12,
            "y": 24,
            "width": 640,
            "height": 480,
        },
        {
            "id": "window-2",
            "title": "Alpha",
            "visible": true,
            "taskbarHidden": false,
            "focused": true,
        },
        {
            "id": "window-3",
            "title": "Hidden",
            "visible": true,
            "taskbarHidden": true,
        },
    ]);

    let formatted = format_native_windows(windows.as_array().unwrap(), false).unwrap();
    assert_eq!(
        formatted,
        json!([
            {
                "id": "window-2",
                "title": "Alpha",
                "processName": null,
                "icon": null,
                "pid": null,
                "minimized": false,
                "maximized": false,
                "focused": true,
            },
            {
                "id": "window-1",
                "title": "Zebra",
                "processName": null,
                "icon": null,
                "pid": null,
                "minimized": false,
                "maximized": false,
                "focused": false,
                "x": 12,
                "y": 24,
                "width": 640,
                "height": 480,
            },
        ])
    );
}

#[test]
fn includes_only_taskbar_hidden_windows_for_hidden_window_listing() {
    let windows = json!([
        { "id": "visible", "title": "Visible", "taskbarHidden": false },
        { "id": "hidden", "title": "Hidden", "taskbarHidden": true },
    ]);

    let formatted = format_native_windows(windows.as_array().unwrap(), true).unwrap();
    assert_eq!(formatted.as_array().unwrap().len(), 1);
    assert_eq!(formatted[0]["id"], "hidden");
}
