//! "Start with Windows", through the per-user Run key. No administrator rights needed.

use crate::wide;
use anyhow::{Context, Result};
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::*;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE: &str = "RustedBG";

/// Registers `exe args` to run at sign-in, or removes the registration.
pub fn set(command: Option<(&Path, &str)>) -> Result<()> {
    let key = wide(RUN_KEY);
    let value = wide(format!("{VALUE}{}", shared::profile_suffix()));
    match command {
        Some((exe, args)) => {
            let text = wide(format!("\"{}\" {args}", exe.display()));
            // SAFETY: all strings are NUL-terminated; the size covers the whole buffer in bytes.
            unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    PCWSTR(key.as_ptr()),
                    PCWSTR(value.as_ptr()),
                    REG_SZ.0,
                    Some(text.as_ptr().cast()),
                    (text.len() * 2) as u32,
                )
            }
            .ok()
            .context("Windows refused to register the startup entry")
        }
        None => {
            // SAFETY: both strings are NUL-terminated.
            let result = unsafe {
                RegDeleteKeyValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()))
            };
            if result == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            result.ok().context("Windows refused to remove the startup entry")
        }
    }
}

pub fn is_enabled() -> bool {
    let key = wide(RUN_KEY);
    let value = wide(format!("{VALUE}{}", shared::profile_suffix()));
    // SAFETY: strings are NUL-terminated; no output buffers are requested.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        )
    }
    .is_ok()
}
