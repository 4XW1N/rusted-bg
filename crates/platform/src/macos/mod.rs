//! macOS versions of the platform services.

pub mod autostart;
pub mod desktop;
pub mod install;
pub mod metrics;
pub mod monitors;

use objc2_core_foundation::{CFRetained, CFString, CFType};
use std::ffi::{c_int, c_void, CStr};
use std::fs::File;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::ptr::NonNull;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> Option<NonNull<CFType>>;
    fn IOPSGetProvidingPowerSourceType(snapshot: Option<&CFType>) -> Option<NonNull<CFString>>;
}

unsafe extern "C" {
    fn proc_pidpath(pid: c_int, buffer: *mut c_void, size: u32) -> c_int;
}

/// True when the computer runs from its battery.
pub fn on_battery() -> bool {
    // SAFETY: the first call returns an object that we own, the second one borrows from it.
    unsafe {
        let Some(snapshot) = IOPSCopyPowerSourcesInfo() else { return false };
        let snapshot = CFRetained::from_raw(snapshot);
        IOPSGetProvidingPowerSourceType(Some(&snapshot)).is_some_and(|kind| kind.as_ref().to_string() == "Battery Power")
    }
}

/// Held for the life of a process that must be unique per user session.
pub struct SingleInstance {
    _lock: File,
}

impl SingleInstance {
    pub fn acquire(name: &str) -> Option<Self> {
        let path = shared::ipc::runtime_dir().join(format!("{name}{}.lock", shared::profile_suffix()));
        let file = File::options().create(true).truncate(false).write(true).open(path).ok()?;
        // The system drops the lock with the process, however it ends.
        file.try_lock().ok()?;
        Some(Self { _lock: file })
    }
}

/// The file that starts this program again.
pub fn program_path() -> std::io::Result<PathBuf> {
    std::env::current_exe()
}

/// A file or folder in the `Resources` of the app bundle.
pub fn bundled(name: &str) -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.parent()?.parent()?.join("Resources").join(name);
    path.exists().then_some(path)
}

fn path_of(pid: i32) -> Option<PathBuf> {
    let mut buffer = [0u8; 4096];
    // SAFETY: the buffer is as large as stated.
    let length = unsafe { proc_pidpath(pid, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    if length <= 0 {
        return None;
    }
    Some(PathBuf::from(CStr::from_bytes_until_nul(&buffer).ok()?.to_str().ok()?))
}

/// Ends process `pid` if it is this same program, running with one of `flags`.
pub fn end_own_process(pid: u32, flags: &[&str]) -> bool {
    let Ok(id) = i32::try_from(pid) else { return false };
    // An update may have moved the file, so only the names are compared.
    let name = |path: Option<PathBuf>| path.and_then(|p| Some(p.file_name()?.to_owned()));
    let own = name(std::env::current_exe().ok());
    if own.is_none() || name(path_of(id)) != own {
        return false;
    }
    let listing = Command::new("/bin/ps").args(["-ww", "-o", "command=", "-p", &pid.to_string()]).stdin(Stdio::null()).output();
    let Ok(listing) = listing else { return false };
    if !String::from_utf8_lossy(&listing.stdout).split_whitespace().any(|a| flags.contains(&a)) {
        return false;
    }
    let Some(id) = rustix::process::Pid::from_raw(id) else { return false };
    rustix::process::kill_process(id, rustix::process::Signal::KILL).is_ok()
}
