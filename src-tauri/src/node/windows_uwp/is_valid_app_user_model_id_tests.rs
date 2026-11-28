use super::is_valid_app_user_model_id;

#[test]
fn accepts_only_well_formed_app_user_model_ids() {
    assert!(is_valid_app_user_model_id(
        "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
    ));
    assert!(!is_valid_app_user_model_id(""));
    assert!(!is_valid_app_user_model_id("not-an-app-id"));
    assert!(!is_valid_app_user_model_id("Package_Publisher!"));
    assert!(!is_valid_app_user_model_id("Package_Publisher!App/Path"));
}
