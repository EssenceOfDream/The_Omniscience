use super::is_valid_app_user_model_id::is_valid_app_user_model_id;

pub(in crate::node) async fn activate_app_user_model_id(
    app_user_model_id: String,
) -> Result<(), String> {
    if !is_valid_app_user_model_id(&app_user_model_id) {
        return Err("Invalid packaged application id".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        return tauri::async_runtime::spawn_blocking(move || {
            use windows::Win32::System::Com::{
                CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            };
            use windows::Win32::UI::Shell::{
                AO_NONE, ApplicationActivationManager, IApplicationActivationManager,
            };
            use windows::core::{HSTRING, PCWSTR};

            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                    .ok()
                    .map_err(|error| {
                        format!("Could not initialize COM for packaged app activation: {error}")
                    })?;
                let activation_result = (|| {
                    let manager: IApplicationActivationManager =
                        CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)
                            .map_err(|error| {
                                format!(
                                    "Could not create the packaged app activation manager: {error}"
                                )
                            })?;
                    manager
                        .ActivateApplication(
                            &HSTRING::from(app_user_model_id),
                            PCWSTR::null(),
                            AO_NONE,
                        )
                        .map(|_| ())
                        .map_err(|error| {
                            format!("Could not activate packaged application: {error}")
                        })
                })();
                CoUninitialize();
                activation_result
            }
        })
        .await
        .map_err(|error| format!("Packaged app activation task failed: {error}"))?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = app_user_model_id;
        Err("Packaged app activation is only supported on Windows".to_string())
    }
}
