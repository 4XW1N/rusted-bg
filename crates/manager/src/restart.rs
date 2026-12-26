//! Stopping the wallpaper process and starting it again, for when its program is replaced.

use anyhow::{Context, Result};
use shared::ipc::{DesiredState, Request};
use std::path::Path;
use std::time::{Duration, Instant};
use storage::{Paths, Session, Settings};

const SYSTEM: &str = if cfg!(windows) { "Windows" } else { "the computer" };

/// Stops the wallpaper process. Returns whether one was running.
pub fn stop_renderer() -> Result<bool> {
    if platform::SingleInstance::acquire("rusted-bg-renderer").is_some() {
        return Ok(false);
    }
    let _ = renderer::ask(&Request::Shutdown);
    let deadline = Instant::now() + Duration::from_secs(8);
    while platform::SingleInstance::acquire("rusted-bg-renderer").is_none() {
        anyhow::ensure!(Instant::now() < deadline, "The wallpaper does not stop. Restart {SYSTEM} and try again.");
        std::thread::sleep(Duration::from_millis(80));
    }
    Ok(true)
}

/// Starts the wallpaper again with the last session.
pub fn resume(exe: &Path, paths: &Paths) -> Result<()> {
    let session = Session::load(paths);
    if session.assignments.is_empty() {
        return Ok(());
    }
    let state = DesiredState { assignments: session.assignments, playback: Settings::load(paths).playback, paused: session.paused };
    let mut command = std::process::Command::new(exe);
    command.arg("--renderer");
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut command, CREATE_NO_WINDOW);
    }
    command.spawn().context("the wallpaper could not be started again")?;
    let deadline = Instant::now() + Duration::from_secs(8);
    while renderer::ask(&Request::SetState { state: state.clone() }).is_err() {
        anyhow::ensure!(Instant::now() < deadline, "the wallpaper could not be started again");
        std::thread::sleep(Duration::from_millis(80));
    }
    Ok(())
}
