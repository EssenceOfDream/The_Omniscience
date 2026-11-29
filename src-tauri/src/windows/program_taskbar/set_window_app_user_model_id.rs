use std::mem::{ManuallyDrop, size_of};

use windows::{
    Win32::{
        Foundation::{HWND, RPC_E_CHANGED_MODE},
        Storage::EnhancedStorage::PKEY_AppUserModel_ID,
        System::{
            Com::StructuredStorage::{
                PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0, PropVariantClear,
            },
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemAlloc, CoUninitialize},
            Variant::VT_LPWSTR,
        },
        UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow},
    },
    core::PWSTR,
};

pub(crate) fn set_window_app_user_model_id(
    hwnd: HWND,
    app_user_model_id: &str,
) -> Result<(), String> {
    let initialization = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if initialization.is_err() && initialization != RPC_E_CHANGED_MODE {
        return Err(format!(
            "Could not initialize COM for the Explorer taskbar: {initialization}"
        ));
    }
    let should_uninitialize = initialization.is_ok();

    let result = (|| {
        let property_store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(hwnd) }
            .map_err(|error| format!("Could not access Explorer taskbar properties: {error}"))?;
        let wide_value = app_user_model_id
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let value_size = wide_value
            .len()
            .checked_mul(size_of::<u16>())
            .ok_or_else(|| "Explorer taskbar identity is too long".to_string())?;
        let value_string = unsafe { CoTaskMemAlloc(value_size) } as *mut u16;
        if value_string.is_null() {
            return Err("Could not allocate the Explorer taskbar identity".to_string());
        }
        unsafe {
            std::ptr::copy_nonoverlapping(wide_value.as_ptr(), value_string, wide_value.len());
        }

        let mut value = PROPVARIANT::default();
        value.Anonymous = PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_LPWSTR,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    pwszVal: PWSTR(value_string),
                },
            }),
        };

        let set_result = unsafe {
            property_store
                .SetValue(&PKEY_AppUserModel_ID, &value)
                .and_then(|_| property_store.Commit())
        };
        let clear_result = unsafe { PropVariantClear(&mut value) };
        set_result.map_err(|error| {
            format!("Could not assign a unique Explorer taskbar identity: {error}")
        })?;
        clear_result
            .map_err(|error| format!("Could not release the Explorer taskbar identity: {error}"))
    })();

    if should_uninitialize {
        unsafe { CoUninitialize() };
    }
    result
}
