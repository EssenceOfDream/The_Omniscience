use windows::core::GUID;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::UI::Shell::PropertiesSystem::{
    IPropertyStore, SHGetPropertyStoreForWindow,
};

/// Уникальный ключ свойства System.AppUserModel.ID
/// (если по какой-то причине константа недоступна, можно оставить её ручное объявление,
/// но с включённой фичей `Win32_Storage_EnhancedStorage` она должна быть видна)
// const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
//     fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
//     pid: 5,
// };

pub(in crate::windows::program_window) fn set_window_app_user_model_id(
    hwnd: windows::Win32::Foundation::HWND,
    app_id: &str,
) -> Result<(), String> {
    unsafe {
        // 1. Получаем property store для окна
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd)
            .map_err(|e| format!("SHGetPropertyStoreForWindow failed: {e}"))?;

        // 2. Создаём PROPVARIANT из строки (реализация From<&str> доступна)
        let prop_variant = PROPVARIANT::from(app_id);

        // 3. Записываем свойство.
        //    SetValue ожидает *const PROPVARIANT.
        //    Просто берём ссылку на локальную переменную и приводим к указателю.
        store
            .SetValue(
                &PKEY_AppUserModel_ID,
                &prop_variant as *const _ as *const PROPVARIANT,
            )
            .map_err(|e| format!("IPropertyStore::SetValue failed: {e}"))?;

        // 4. Фиксируем изменения
        store
            .Commit()
            .map_err(|e| format!("IPropertyStore::Commit failed: {e}"))?;

        // PROPVARIANT реализует Drop и автоматически очистится при выходе из области видимости
    }
    Ok(())
}