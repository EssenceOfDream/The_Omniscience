use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

use super::resolve_uwp_icon_path;

#[test]
fn chooses_the_highest_priority_existing_logo_inside_the_package() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "omni-native-app-icon-{}-{unique}",
        std::process::id()
    ));
    let assets = root.join("Assets");
    fs::create_dir_all(&assets).unwrap();
    fs::write(
        root.join("AppxManifest.xml"),
        r#"<Package><Applications><Application Id="SampleApp"><VisualElements Square44x44Logo="Assets/Logo.png" Square71x71Logo="Assets/Other.png" /></Application></Applications></Package>"#,
    )
    .unwrap();
    let expected = assets.join("Logo.targetsize-44.png");
    fs::write(&expected, []).unwrap();
    fs::write(assets.join("Logo.scale-100.png"), []).unwrap();

    assert_eq!(
        resolve_uwp_icon_path(&root, "SampleApp"),
        Some(expected.canonicalize().unwrap())
    );
    assert_eq!(resolve_uwp_icon_path(&root, "OtherApp"), None);

    fs::remove_dir_all(root).unwrap();
}
