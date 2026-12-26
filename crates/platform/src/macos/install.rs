//! Opening files with the program the user has chosen for them.

use anyhow::{Context, Result};
use std::path::Path;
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
