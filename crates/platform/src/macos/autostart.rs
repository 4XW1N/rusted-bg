//! Starting after signing in, through a launch agent of the user.

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

fn label() -> String {
    format!("app.rustedbg.renderer{}", shared::profile_suffix())
}

fn file() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute())?;
    Some(home.join("Library/LaunchAgents").join(format!("{}.plist", label())))
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn agent(program: &str, arguments: &str) -> String {
    let list: String = std::iter::once(program)
        .chain(arguments.split_whitespace())
        .map(|a| format!("        <string>{}</string>\n", escaped(a)))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{}</string>
    <key>ProgramArguments</key>
    <array>
{list}    </array>
    <key>RunAtLoad</key>
    <true/>
    <key>LimitLoadToSessionType</key>
    <string>Aqua</string>
    <key>ProcessType</key>
    <string>Interactive</string>
</dict>
</plist>
"#,
        escaped(&label())
    )
}

/// Starts `command` after every sign-in, or stops doing so.
pub fn set(command: Option<(&Path, &str)>) -> Result<()> {
    let file = file().context("$HOME is not set")?;
    match command {
        Some((program, arguments)) => {
            let program = program.to_str().context("the path of the program is not valid text")?;
            std::fs::create_dir_all(file.parent().context("no folder for launch agents")?)?;
            std::fs::write(&file, agent(program, arguments)).context("cannot write the launch agent")
        }
        None => match std::fs::remove_file(&file) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error).context("cannot remove the launch agent"),
            _ => Ok(()),
        },
    }
}

pub fn is_enabled() -> bool {
    file().is_some_and(|f| f.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_escaped() {
        let text = agent("/Applications/A & B/rusted-bg", "--restore");
        assert!(text.contains("<string>/Applications/A &amp; B/rusted-bg</string>"));
        assert!(text.contains("<string>--restore</string>"));
    }
}
