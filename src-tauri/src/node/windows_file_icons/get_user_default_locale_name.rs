use windows::Win32::Globalization::GetUserDefaultLocaleName;

pub(super) fn get_user_default_locale_name() -> Result<Vec<u16>, String> {
    let mut locale_name = vec![0_u16; 85];
    let length = unsafe { GetUserDefaultLocaleName(&mut locale_name) };
    if length <= 0 {
        return Err("Could not read the Windows user locale".to_string());
    }
    locale_name.truncate(length as usize);
    Ok(locale_name)
}
