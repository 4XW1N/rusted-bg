//! Opening files with the program the user has chosen for them, and replacing the app with a newer one.

use anyhow::{bail, ensure, Context, Result};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn open_file(path: &Path) -> Result<()> {
    let mut child = Command::new("/usr/bin/open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("cannot open the file")?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

const IDENTIFIER: &str = "app.rustedbg";
/// Beside the app, because two folders can only trade places on the same volume.
const STAGING: &str = ".rusted-bg-update";

/// The app bundle this program runs from. `None` for a program from a build folder.
pub fn bundle() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let bundle = program.parent()?.parent()?.parent()?;
    (bundle.extension()? == "app").then(|| bundle.to_owned())
}

fn staging() -> Result<PathBuf> {
    Ok(bundle().context("this is not the app")?.with_file_name(STAGING))
}

/// Makes the folder in which the new app is prepared. An error says why the app cannot be replaced.
pub fn prepare() -> Result<PathBuf> {
    let app = bundle().context("Rusted BG was not started as an app")?;
    // macOS runs a downloaded app from a hidden read-only copy until it is moved.
    if app.starts_with("/Volumes") || app.components().any(|c| c.as_os_str() == "AppTranslocation") {
        bail!("Move Rusted BG to your Applications folder first, then open it from there");
    }
    clean();
    let staging = staging()?;
    std::fs::create_dir(&staging).with_context(|| {
        format!("Rusted BG may not change {}. Install the new version by hand", app.parent().unwrap_or(&app).display())
    })?;
    Ok(staging)
}

/// Deletes what an earlier update left behind.
pub fn clean() {
    if let Ok(staging) = staging() {
        let _ = std::fs::remove_dir_all(staging);
    }
}

fn run(program: &str, arguments: &[&std::ffi::OsStr]) -> Result<String> {
    let output = Command::new(program).args(arguments).stdin(Stdio::null()).output().with_context(|| format!("cannot start {program}"))?;
    ensure!(output.status.success(), "{program}: {}", String::from_utf8_lossy(&output.stderr).trim());
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Copies the app out of a disk image and checks it. Returns the copy, ready for [`swap`].
pub fn stage(image: &Path) -> Result<PathBuf> {
    let staging = prepare()?;
    let volume = staging.join("image");
    std::fs::create_dir(&volume)?;
    run("/usr/bin/hdiutil", &["attach".as_ref(), "-nobrowse".as_ref(), "-readonly".as_ref(), "-noautoopen".as_ref(), "-mountpoint".as_ref(), volume.as_ref(), image.as_ref()])?;
    let staged = staging.join("Rusted BG.app");
    let copied = run("/usr/bin/ditto", &[volume.join("Rusted BG.app").as_ref(), staged.as_ref()]);
    let detached = run("/usr/bin/hdiutil", &["detach".as_ref(), "-force".as_ref(), volume.as_ref()]);
    copied?;
    if let Err(e) = detached {
        log::warn!("the disk image stays open: {e:#}");
    }
    run("/usr/bin/codesign", &["--verify".as_ref(), "--deep".as_ref(), "--strict".as_ref(), staged.as_ref()])?;
    let about = staged.join("Contents/Info.plist");
    let read = |key: &str| run("/usr/libexec/PlistBuddy", &["-c".as_ref(), format!("Print :{key}").as_ref(), about.as_ref()]);
    ensure!(read("CFBundleIdentifier")? == IDENTIFIER, "The download is not Rusted BG");
    // Otherwise the same update would be offered again and again.
    ensure!(read("CFBundleShortVersionString")? != shared::APP_VERSION, "The download is the version you already have");
    Ok(staged)
}

/// Lets the prepared app and this one trade places in a single step, so there is always a whole app.
/// Returns the program of the new one.
pub fn swap(staged: &Path) -> Result<PathBuf> {
    use rustix::fs::{renameat_with, RenameFlags, CWD};
    let app = bundle().context("this is not the app")?;
    renameat_with(CWD, staged, CWD, &app, RenameFlags::EXCHANGE).context("macOS did not allow replacing the app")?;
    Ok(app.join("Contents/MacOS/rusted-bg"))
}
