//! Thin, safe wrappers around the system APIs that both processes need.

pub mod logging;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;
#[cfg(windows)]
pub mod autostart;
#[cfg(windows)]
pub mod install;
#[cfg(windows)]
pub mod metrics;
#[cfg(windows)]
pub mod monitors;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;
