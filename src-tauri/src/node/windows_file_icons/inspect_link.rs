use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use windows::{
    Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
    Win32::UI::Shell::{IShellLinkW, ShellLink},
    core::{Interface, PCWSTR},
};

use super::{
    decode_wide_path::decode_wide_path, expand_environment_variables::expand_environment_variables,
    resolve_candidate_path::resolve_candidate_path, types::IconCandidate,
};

pub(super) fn inspect_link(path: &Path) -> Result<Vec<IconCandidate>, String> {
    let path_wide = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let link: IShellLinkW = unsafe {
        CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|error| format!("Could not open shortcut {}: {error}", path.display()))?
    };
    let persist: IPersistFile = link
        .cast()
        .map_err(|error| format!("Could not load shortcut {}: {error}", path.display()))?;
    unsafe {
        persist
            .Load(PCWSTR(path_wide.as_ptr()), STGM_READ)
            .map_err(|error| format!("Could not read shortcut {}: {error}", path.display()))?;
    }

    let mut candidates = Vec::new();
    let mut icon_path = vec![0_u16; 32768];
    let mut icon_index = 0;
    if unsafe { link.GetIconLocation(&mut icon_path, &mut icon_index) }.is_ok()
        && let Some(icon_path) = decode_wide_path(&icon_path)
    {
        let icon_path = PathBuf::from(expand_environment_variables(&icon_path));
        let icon_path = resolve_candidate_path(path, icon_path);
        if !icon_path.as_os_str().is_empty() {
            candidates.push(IconCandidate {
                path: icon_path,
                index: icon_index,
            });
        }
    }

    let mut target_path = vec![0_u16; 32768];
    if unsafe { link.GetPath(&mut target_path, std::ptr::null_mut(), 0) }.is_ok()
        && let Some(target_path) = decode_wide_path(&target_path)
    {
        let target_path = PathBuf::from(expand_environment_variables(&target_path));
        candidates.push(IconCandidate {
            path: resolve_candidate_path(path, target_path),
            index: 0,
        });
    }

    Ok(candidates)
}
