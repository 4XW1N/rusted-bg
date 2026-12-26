//! Draws wallpapers behind the desktop icons. Runs without a window of its own and is
//! controlled by the manager over a local pipe or socket. It is part of the main program but
//! always runs as a process of its own, so a crash here never takes the window down.

mod coverage;
#[cfg(windows)]
mod desktop;
mod ipc;
mod render;
#[cfg_attr(unix, path = "window_linux.rs")]
mod window;

use anyhow::Result;
use shared::ipc::{pipe_name, DesiredState, Request, Response};
use std::io::{BufRead, BufReader, Write};
use std::time::Instant;
use storage::{Paths, Session, Settings};

/// Options that make the program act as the renderer instead of opening the window.
pub const FLAGS: [&str; 4] = ["--renderer", "--restore", "--status", "--stop"];

pub fn run(args: &[String]) -> Result<()> {
    let start = Instant::now();
    let has = |flag: &str| args.iter().any(|a| a == flag);
    if has("--status") {
        println!("{}", serde_json::to_string_pretty(&ask(&Request::GetStatus)?)?);
        return Ok(());
    }
    if has("--stop") {
        ask(&Request::Shutdown)?;
        return Ok(());
    }

    let Some(_guard) = platform::SingleInstance::acquire("rusted-bg-renderer") else {
        return Ok(());
    };
    let paths = Paths::system()?;
    platform::logging::init(&paths.data.join("renderer.log"));
    log::info!("renderer {} starting", shared::APP_VERSION);

    let mut desired = DesiredState::default();
    if has("--restore") {
        let settings = Settings::load(&paths);
        let session = Session::load(&paths);
        if !settings.restore_wallpaper || session.assignments.is_empty() {
            log::info!("nothing to restore");
            return Ok(());
        }
        desired = DesiredState { assignments: session.assignments, playback: settings.playback, paused: session.paused };
    }
    let result = window::run(desired, start);
    if let Err(error) = &result {
        log::error!("{error:#}");
    }
    result
}

/// One request to the running renderer.
pub fn ask(request: &Request) -> Result<Response> {
    #[cfg(windows)]
    let mut pipe = std::fs::OpenOptions::new().read(true).write(true).open(pipe_name())?;
    #[cfg(unix)]
    let mut pipe = std::os::unix::net::UnixStream::connect(pipe_name())?;
    writeln!(pipe, "{}", serde_json::to_string(request)?)?;
    let mut line = String::new();
    BufReader::new(pipe).read_line(&mut line)?;
    Ok(serde_json::from_str(&line)?)
}
