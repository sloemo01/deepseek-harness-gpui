//! Environment and shell discovery for the native Windows desktop.

use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    io,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
    ptr::null_mut,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW,
};

fn string_value(key: HKEY, branch: &str, name: &str) -> Option<OsString> {
    let branch = OsStr::new(branch).encode_wide().chain([0]).collect::<Vec<_>>();
    let name = OsStr::new(name).encode_wide().chain([0]).collect::<Vec<_>>();
    let mut value = vec![0u16; 32_768];
    let mut bytes = (value.len() * size_of::<u16>()) as u32;
    let status = unsafe {
        RegGetValueW(
            key,
            branch.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    let length = value.iter().position(|unit| *unit == 0).unwrap_or(value.len());
    Some(OsString::from_wide(&value[..length]))
}

/// Preserve inherited entries for explicit launches and pick up newly
/// installed tools from the Windows machine and user environment keys.
pub fn desktop_path() -> io::Result<OsString> {
    let values = [
        std::env::var_os("PATH"),
        string_value(
            HKEY_LOCAL_MACHINE,
            r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
            "Path",
        ),
        string_value(HKEY_CURRENT_USER, "Environment", "Path"),
    ];
    let mut seen = HashSet::new();
    let entries = values.iter().flatten().flat_map(std::env::split_paths).filter(|path| {
        path.is_absolute() && seen.insert(path.as_os_str().to_string_lossy().to_lowercase())
    });
    std::env::join_paths(entries).map_err(io::Error::other)
}

pub fn git_bash() -> Option<PathBuf> {
    let installs = [
        string_value(HKEY_CURRENT_USER, r"Software\GitForWindows", "InstallPath"),
        string_value(HKEY_LOCAL_MACHINE, r"Software\GitForWindows", "InstallPath"),
        std::env::var_os("ProgramFiles").map(|root| PathBuf::from(root).join("Git").into()),
    ];
    installs
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .map(|root| root.join("bin/bash.exe"))
        .find(|path| path.is_file())
}
