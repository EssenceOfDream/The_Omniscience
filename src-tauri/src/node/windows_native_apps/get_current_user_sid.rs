use windows::Win32::{
    Foundation::{CloseHandle, HLOCAL, LocalFree},
    Security::{
        Authorization::ConvertSidToStringSidW, GetTokenInformation, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};
use windows::core::PWSTR;

pub(super) fn get_current_user_sid() -> Result<String, String> {
    unsafe {
        let mut token = windows::Win32::Foundation::HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|error| format!("Could not open the current user token: {error}"))?;

        let mut buffer = vec![0_u8; 1024];
        let mut required_size = 0;
        let token_information_result = GetTokenInformation(
            token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            buffer.len() as u32,
            &mut required_size,
        );
        let close_token_result = CloseHandle(token);
        token_information_result
            .map_err(|error| format!("Could not read the current user SID: {error}"))?;
        close_token_result
            .map_err(|error| format!("Could not close the current user token: {error}"))?;

        let token_user = &*(buffer.as_ptr().cast::<TOKEN_USER>());
        let mut sid_pointer = PWSTR::null();
        ConvertSidToStringSidW(token_user.User.Sid, &mut sid_pointer)
            .map_err(|error| format!("Could not format the current user SID: {error}"))?;

        let sid_result = sid_pointer
            .to_string()
            .map_err(|error| format!("The current user SID is not valid UTF-16: {error}"));
        let _ = LocalFree(Some(HLOCAL(sid_pointer.0 as _)));
        sid_result
    }
}
