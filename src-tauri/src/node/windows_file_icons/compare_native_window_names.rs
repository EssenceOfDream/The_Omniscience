use windows::{
    Win32::Globalization::{
        COMPARE_STRING_FLAGS, CSTR_EQUAL, CSTR_GREATER_THAN, CSTR_LESS_THAN, CompareStringEx,
    },
    core::PCWSTR,
};

pub(super) fn compare_native_window_names(
    locale_name: &[u16],
    left: &str,
    right: &str,
    failed: &mut bool,
) -> std::cmp::Ordering {
    let left = left.encode_utf16().collect::<Vec<_>>();
    let right = right.encode_utf16().collect::<Vec<_>>();
    match unsafe {
        CompareStringEx(
            PCWSTR(locale_name.as_ptr()),
            COMPARE_STRING_FLAGS(0),
            &left,
            &right,
            None,
            None,
            None,
        )
    } {
        CSTR_LESS_THAN => std::cmp::Ordering::Less,
        CSTR_EQUAL => std::cmp::Ordering::Equal,
        CSTR_GREATER_THAN => std::cmp::Ordering::Greater,
        _ => {
            *failed = true;
            left.cmp(&right)
        }
    }
}
