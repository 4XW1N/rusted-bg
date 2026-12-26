//! The licence texts of Rusted BG and of everything it contains.

const LICENSE: &str = include_str!("../../../LICENSE");
const THIRD_PARTY: &str = include_str!("../../../THIRD-PARTY-LICENSES.txt");

pub fn text() -> String {
    let text = format!("Rusted BG\n\n{LICENSE}\n\n{THIRD_PARTY}{}", bundled()).replace("\r\n", "\n");
    if cfg!(windows) {
        text.replace('\n', "\r\n")
    } else {
        text
    }
}

/// The AppImage and the Mac app also contain separate programs, libraries and fonts with their own licences.
#[cfg(unix)]
fn bundled() -> String {
    let Some(folder) = platform::bundled("share/licenses/rusted-bg") else { return String::new() };
    let mut files: Vec<_> = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|f| f.path()).collect();
    files.sort();
    let part = |file: &std::path::PathBuf| {
        let name = file.file_stem()?.to_string_lossy().into_owned();
        Some(format!("\n\n==== {name} ====\n\n{}", std::fs::read_to_string(file).ok()?))
    };
    files.iter().filter_map(part).collect()
}
#[cfg(windows)]
fn bundled() -> &'static str {
    ""
}

#[test]
fn includes_both_parts() {
    let text = text();
    assert!(text.contains("MIT License") && text.contains("4XW1N") && text.len() > 100_000);
}
