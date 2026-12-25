//! Shortcuts and the entry in Windows' list of installed apps. Everything is per user, so no
//! administrator rights are needed.

use crate::{from_wide, wide};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use windows::core::{Interface, GUID, PCWSTR};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn uninstall_key() -> Vec<u16> {
    wide(format!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\RustedBG{}", shared::profile_suffix()))
}

fn known_folder(id: &GUID) -> Result<PathBuf> {
    // SAFETY: the returned string is copied and then freed exactly once.
    unsafe {
        let text = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).context("Windows did not name a system folder")?;
        let path = PathBuf::from(from_wide(text.as_wide()));
        CoTaskMemFree(Some(text.0 as *const _));
        Ok(path)
    }
}

fn shortcut_name() -> String {
    format!("Rusted BG{}.lnk", shared::profile_suffix())
}
pub fn start_menu_shortcut() -> Result<PathBuf> {
    Ok(known_folder(&FOLDERID_Programs)?.join(shortcut_name()))
}
pub fn desktop_shortcut() -> Result<PathBuf> {
    Ok(known_folder(&FOLDERID_Desktop)?.join(shortcut_name()))
}

/// Writes a shortcut that opens `target`.
pub fn create_shortcut(shortcut: &Path, target: &Path, description: &str) -> Result<()> {
    let (file, exe, text) = (wide(shortcut), wide(target), wide(description));
    let folder = wide(target.parent().unwrap_or(target));
    // SAFETY: COM is initialised on this thread for the duration of the calls and all strings
    // are NUL-terminated and outlive them.
    unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let write = || -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(PCWSTR(exe.as_ptr()))?;
            link.SetWorkingDirectory(PCWSTR(folder.as_ptr()))?;
            link.SetDescription(PCWSTR(text.as_ptr()))?;
            link.cast::<IPersistFile>()?.Save(PCWSTR(file.as_ptr()), true)
        };
        let result = write();
        if com.is_ok() {
            CoUninitialize();
        }
        result.with_context(|| format!("cannot create {}", shortcut.display()))
    }
}

/// Adds or updates the app in Settings > Apps > Installed apps.
pub fn register(exe: &Path, version: &str, size_kb: u32) -> Result<()> {
    let folder = exe.parent().unwrap_or(exe).display().to_string();
    let exe = exe.display().to_string();
    let texts = [
        ("DisplayName", format!("Rusted BG{}", shared::profile_suffix())),
        ("DisplayVersion", version.to_owned()),
        ("Publisher", "4XW1N".to_owned()),
        ("DisplayIcon", exe.clone()),
        ("InstallLocation", folder),
        ("UninstallString", format!("\"{exe}\" --uninstall")),
        ("URLInfoAbout", "https://github.com/4XW1N/rusted-bg-catalog".to_owned()),
    ];
    let key = uninstall_key();
    let set = |name: &str, kind: REG_VALUE_TYPE, bytes: *const u8, size: usize| {
        let name = wide(name);
        // SAFETY: `bytes` points to `size` readable bytes and the strings are NUL-terminated.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), kind.0, Some(bytes.cast()), size as u32) }
            .ok()
            .context("Windows refused to register the app")
    };
    for (name, text) in texts {
        let text = wide(text);
        set(name, REG_SZ, text.as_ptr().cast(), text.len() * 2)?;
    }
    for (name, number) in [("EstimatedSize", size_kb), ("NoModify", 1), ("NoRepair", 1)] {
        set(name, REG_DWORD, (&number as *const u32).cast(), 4)?;
    }
    Ok(())
}

pub fn unregister() -> Result<()> {
    let key = uninstall_key();
    // SAFETY: the key name is NUL-terminated and always names our own key.
    let result = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr())) };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    result.ok().context("Windows refused to remove the app from its list")
}

/// Version of the installed copy, if there is one.
pub fn registered_version() -> Option<String> {
    let (key, name) = (uninstall_key(), wide("DisplayVersion"));
    let mut text = [0u16; 64];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the buffer is writable and `size` holds its length in bytes.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(name.as_ptr()), RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()), Some(&mut size))
    }
    .is_ok()
    .then(|| from_wide(&text))
}

/// Opens a document in its usual program.
pub fn open_file(path: &Path) -> Result<()> {
    let (verb, file) = (wide("open"), wide(path));
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let result = unsafe { ShellExecuteW(None, PCWSTR(verb.as_ptr()), PCWSTR(file.as_ptr()), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
    anyhow::ensure!(result.0 as usize > 32, "Windows cannot open {}", path.display());
    Ok(())
}
