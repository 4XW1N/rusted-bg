//! What installing and removing really do, without any interface.

use anyhow::{Context, Result};
use platform::install;
use shared::ipc::{DesiredState, Request};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use storage::{Paths, Session, Settings};

const EXE: &str = if cfg!(windows) { "rusted-bg.exe" } else { "Rusted_BG.AppImage" };
const SYSTEM: &str = if cfg!(windows) { "Windows" } else { "the computer" };
const NOTICES: &str = "LICENSES.txt";

/// The file to copy: this program, or the AppImage that contains it.
pub fn this_program() -> Result<PathBuf> {
    #[cfg(windows)]
    return Ok(std::env::current_exe()?);
    #[cfg(not(windows))]
    Ok(platform::program_path()?)
}

/// `~/.local/opt/rusted-bg`, on the same drive as the settings and writable without a password.
#[cfg(not(windows))]
pub fn folder() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute()).context("$HOME is not set")?;
    Ok(home.join(".local/opt").join(shared::APP_ID))
}

/// `%LOCALAPPDATA%\Programs\Rusted BG`, the usual place for per-user programs.
#[cfg(windows)]
pub fn folder() -> Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").context("%LOCALAPPDATA% is not set")?;
    Ok(PathBuf::from(base).join("Programs").join("Rusted BG"))
}
pub fn installed_exe() -> Result<PathBuf> {
    Ok(folder()?.join(EXE))
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}
/// True when this process runs from the installed copy.
pub fn is_installed_copy() -> bool {
    matches!((this_program(), installed_exe()), (Ok(me), Ok(exe)) if same_file(&me, &exe))
}
/// True for a downloaded copy. On Linux only the AppImage can be installed: a program from a
/// package or a build folder has files beside it.
pub fn can_install() -> bool {
    (cfg!(windows) || std::env::var_os("APPIMAGE").is_some()) && !is_installed_copy()
}
pub fn window_is_open() -> bool {
    platform::SingleInstance::acquire("rusted-bg-manager").is_none()
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Choices {
    pub desktop: bool,
    pub startup: bool,
    /// Uninstall only.
    pub delete_data: bool,
}

/// Stops the wallpaper process. Returns whether one was running.
fn stop_renderer() -> Result<bool> {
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

fn resume(exe: &Path, paths: &Paths) -> Result<()> {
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

/// For files that something else, such as a virus scanner, holds for a moment.
const PATIENCE: Duration = Duration::from_secs(5);

/// Repeats a file operation while something else still holds the file.
fn patiently(limit: Duration, mut action: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let deadline = Instant::now() + limit;
    loop {
        match action() {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(120)),
            result => return result,
        }
    }
}

const LEFTOVER: &str = "rusted-bg-removed-";

/// Where replaced programs go: the temporary folder, or beside the program folder when the
/// temporary folder is on another drive.
fn away_folders() -> Vec<PathBuf> {
    let beside = folder().ok().and_then(|f| f.parent().map(Path::to_path_buf));
    std::iter::once(std::env::temp_dir()).chain(beside).collect()
}

/// Moves a program out of the way. Windows can keep the file of a program locked long after it
/// ended (more than 20 s was seen), and refuses to replace or delete it, but never to move it.
fn move_away(exe: &Path) -> Result<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
    let mut result = Err(std::io::Error::from(std::io::ErrorKind::NotFound));
    for dir in away_folders() {
        let away = dir.join(format!("{LEFTOVER}{stamp}.exe"));
        result = fs::rename(exe, &away).map(|()| away);
        if result.is_ok() {
            break;
        }
    }
    result.with_context(|| format!("cannot replace {}", exe.display()))
}

/// A running program can simply be replaced here: it keeps the old file until it ends.
#[cfg(not(windows))]
fn place_program(bytes: &[u8], exe: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    place(bytes, exe)?;
    fs::set_permissions(exe, fs::Permissions::from_mode(0o755)).context("cannot make the program executable")
}

/// Puts the new program in place, or leaves the old one there.
#[cfg(windows)]
fn place_program(bytes: &[u8], exe: &Path) -> Result<()> {
    if !exe.exists() {
        return place(bytes, exe);
    }
    let away = move_away(exe)?;
    place(bytes, exe).inspect_err(|_| drop(fs::rename(&away, exe)))
}

/// Replaces `target` only after the new file is complete, so a failure keeps the old version.
fn place(bytes: &[u8], target: &Path) -> Result<()> {
    let part = target.with_extension("new");
    let write = || -> Result<()> {
        fs::write(&part, bytes)?;
        anyhow::ensure!(fs::read(&part)? == bytes, "the copy does not match");
        Ok(patiently(PATIENCE, || fs::rename(&part, target))?)
    };
    write().inspect_err(|_| drop(fs::remove_file(&part))).with_context(|| format!("cannot write {}", target.display()))
}

fn remove_if_there(path: &Path) -> Result<()> {
    match patiently(PATIENCE, || fs::remove_file(path)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e).with_context(|| format!("cannot remove {}", path.display())),
        _ => Ok(()),
    }
}

/// `report` receives the step that starts and the share that is already done.
pub fn install(choices: Choices, report: &dyn Fn(&'static str, f32)) -> Result<()> {
    let paths = Paths::system()?;
    platform::logging::init(&paths.data.join("setup.log"));
    let exe = installed_exe()?;
    let folder = folder()?;
    report("Preparing", 0.0);
    let program = fs::read(this_program()?).context("cannot read this program")?;
    let was_running = stop_renderer()?;

    report("Copying Rusted BG", 0.2);
    let copied = fs::create_dir_all(&folder).with_context(|| format!("cannot create {}", folder.display())).and_then(|()| if is_installed_copy() { Ok(()) } else { place_program(&program, &exe) });
    if copied.is_err() && was_running {
        // Give the wallpaper back before reporting the problem.
        let _ = resume(&this_program()?, &paths);
    }
    copied?;
    place(crate::licenses::text().as_bytes(), &folder.join(NOTICES))?;

    report("Adding shortcuts", 0.6);
    install::create_shortcut(&install::start_menu_shortcut()?, &exe, "Live wallpapers for your desktop")?;
    if choices.desktop {
        install::create_shortcut(&install::desktop_shortcut()?, &exe, "Live wallpapers for your desktop")?;
    }

    report(if cfg!(windows) { "Registering with Windows" } else { "Adding the icon" }, 0.75);
    install::register(&exe, shared::APP_VERSION, (program.len() / 1024) as u32)?;
    let mut settings = Settings::load(&paths);
    platform::autostart::set(choices.startup.then_some((exe.as_path(), "--restore")))?;
    if settings.start_with_windows != choices.startup {
        settings.start_with_windows = choices.startup;
        settings.save(&paths)?;
    }

    report("Finishing", 0.9);
    remove_leftovers();
    if was_running {
        if let Err(e) = resume(&exe, &paths) {
            log::warn!("{e:#}");
        }
    }
    log::info!("version {} installed in {}", shared::APP_VERSION, folder.display());
    Ok(())
}

/// Deletes what [`move_away`] left, except files that are still locked; the next setup gets those.
fn remove_leftovers() {
    for entry in away_folders().into_iter().filter_map(|d| fs::read_dir(d).ok()).flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(LEFTOVER) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(windows)]
fn data_folders() -> Result<[PathBuf; 2]> {
    let var = |name| std::env::var_os(name).map(PathBuf::from).with_context(|| format!("%{name}% is not set"));
    Ok([var("APPDATA")?.join("RustedBG"), var("LOCALAPPDATA")?.join("RustedBG")])
}
#[cfg(not(windows))]
fn data_folders() -> Result<[PathBuf; 2]> {
    let paths = Paths::system()?;
    Ok([paths.config, paths.data])
}

pub fn uninstall(choices: Choices, report: &dyn Fn(&'static str, f32)) -> Result<()> {
    report("Stopping the wallpaper", 0.0);
    stop_renderer()?;
    report("Removing shortcuts", 0.3);
    platform::autostart::set(None)?;
    remove_if_there(&install::start_menu_shortcut()?)?;
    remove_if_there(&install::desktop_shortcut()?)?;

    report("Removing Rusted BG", 0.5);
    let (folder, exe) = (folder()?, installed_exe()?);
    // This may be the running program itself.
    if exe.exists() {
        move_away(&exe)?;
    }
    remove_leftovers();
    remove_if_there(&folder.join(NOTICES))?;
    // Only an empty folder goes: anything else in it was not put there by the setup.
    let _ = fs::remove_dir(&folder);

    if choices.delete_data {
        report("Deleting wallpapers and settings", 0.75);
        for dir in data_folders()? {
            match fs::remove_dir_all(&dir) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e).with_context(|| format!("cannot delete {}", dir.display())),
                _ => {}
            }
        }
    }
    report("Finishing", 0.9);
    install::unregister()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placing_replaces_the_file_and_leaves_no_part() {
        let dir = std::env::temp_dir().join(format!("rusted-bg-place-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.exe");
        fs::write(&file, b"old").unwrap();
        place(b"new version", &file).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new version");
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn waits_for_a_held_file_but_not_for_ever() {
        let denied = || std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        let mut left = 3;
        let freed = patiently(Duration::from_secs(5), || {
            left -= 1;
            if left == 0 { Ok(()) } else { Err(denied()) }
        });
        assert!(freed.is_ok());
        assert!(patiently(Duration::from_millis(200), || Err(denied())).is_err());
    }
}
