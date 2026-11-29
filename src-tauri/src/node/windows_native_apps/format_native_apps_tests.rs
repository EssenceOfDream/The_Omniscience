use serde_json::json;

use super::format_native_apps;

#[test]
fn formats_native_apps_without_exposing_internal_launch_targets() {
    let apps = json!([{
        "id": "native:uwp:example",
        "name": "Example",
        "launchType": "uwp",
        "launchTarget": "Example_Publisher!App",
        "icon": "data:image/png;base64,abc",
    }]);

    assert_eq!(
        format_native_apps(&apps).unwrap(),
        json!([{
            "id": "native:uwp:example",
            "name": "Example",
            "title": "Example",
            "category": "native",
            "entryPoint": null,
            "launchable": true,
            "launchType": "uwp",
            "icon": "data:image/png;base64,abc",
        }])
    );
}
