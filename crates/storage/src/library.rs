use crate::{load_json, save_json, Paths};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use shared::{Content, ProcParams, ShaderId};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportMode {
    #[default]
    Copy,
    Link,
}

/// Where an entry came from, which decides what removing it may delete.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum Source {
    Builtin,
    Preset,
    /// Our own copy: deleting the entry may delete the file.
    Managed,
    /// The user's original file: never deleted.
    Linked,
    /// Downloaded from the catalog into managed storage.
    Catalog { catalog_id: String, author: String },
}

impl Source {
    pub fn label(&self) -> &'static str {
        match self {
            Source::Builtin => "Built in",
            Source::Preset => "Custom preset",
            Source::Managed => "Imported copy",
            Source::Linked => "Linked file",
            Source::Catalog { .. } => "Discover",
        }
    }

    pub fn owns_file(&self) -> bool {
        matches!(self, Source::Managed | Source::Catalog { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub id: String,
    pub name: String,
    pub content: Content,
    #[serde(flatten)]
    pub source: Source,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub duration_seconds: f64,
    #[serde(default)]
    pub size_bytes: u64,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub added_at: u64,
}

impl LibraryEntry {
    pub fn resolution_label(&self) -> String {
        match (&self.content, self.width) {
            (Content::Procedural { .. }, _) => "Any resolution".into(),
            (_, 0) => "Unknown".into(),
            _ => format!("{} × {}", self.width, self.height),
        }
    }

    pub fn missing(&self) -> bool {
        self.content.path().is_some_and(|p| !p.exists())
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RemoveOutcome {
    /// The managed copy was deleted too.
    FileDeleted,
    /// Only the entry is gone; no file was touched.
    EntryOnly,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub entries: Vec<LibraryEntry>,
}

impl Library {
    /// Loads the library and makes sure every built-in wallpaper is present.
    pub fn load(paths: &Paths) -> Self {
        let mut library: Library = load_json(&paths.library_file()).unwrap_or_default();
        for shader in ShaderId::ALL {
            let id = format!("builtin:{}", shader.spec().slug);
            if library.get(&id).is_none() {
                library.entries.push(LibraryEntry {
                    id,
                    name: shader.spec().name.into(),
                    content: Content::Procedural { shader, params: ProcParams::for_shader(shader) },
                    source: Source::Builtin,
                    width: 0,
                    height: 0,
                    duration_seconds: 0.0,
                    size_bytes: 0,
                    favorite: false,
                    added_at: 0,
                });
            }
        }
        library
    }

    pub fn save(&self, paths: &Paths) -> Result<()> {
        save_json(&paths.library_file(), self)
    }

    pub fn get(&self, id: &str) -> Option<&LibraryEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut LibraryEntry> {
        self.entries.iter_mut().find(|e| e.id == id)
    }

    pub fn by_catalog_id(&self, catalog_id: &str) -> Option<&LibraryEntry> {
        self.entries.iter().find(
            |e| matches!(&e.source, Source::Catalog { catalog_id: id, .. } if id == catalog_id),
        )
    }

    /// Adds an entry, replacing one with the same id so ids stay unique.
    pub fn upsert(&mut self, entry: LibraryEntry) {
        match self.get_mut(&entry.id) {
            Some(existing) => {
                let favorite = existing.favorite;
                *existing = LibraryEntry { favorite, ..entry };
            }
            None => self.entries.push(entry),
        }
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<()> {
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(80).collect();
        if name.is_empty() {
            bail!("The name cannot be empty");
        }
        self.get_mut(id).context("This wallpaper is no longer in the library")?.name = name;
        Ok(())
    }

    /// Removes an entry. A file is deleted only when the entry owns it *and* it sits
    /// inside `media_dir`; linked originals are never touched.
    pub fn remove(&mut self, id: &str, media_dirs: &[PathBuf]) -> Result<RemoveOutcome> {
        let index = self
            .entries
            .iter()
            .position(|e| e.id == id)
            .context("This wallpaper is no longer in the library")?;
        let entry = &self.entries[index];
        if entry.source == Source::Builtin {
            bail!("Built-in wallpapers cannot be removed");
        }
        let mut outcome = RemoveOutcome::EntryOnly;
        if let Some(path) = entry.content.path().filter(|_| entry.source.owns_file()) {
            let shared = self.entries.iter().filter(|e| e.content.path() == Some(path)).count() > 1;
            if !shared && media_dirs.iter().any(|dir| is_inside(path, dir)) {
                fs::remove_file(path).with_context(|| format!("cannot delete {}", path.display()))?;
                outcome = RemoveOutcome::FileDeleted;
            }
        }
        self.entries.remove(index);
        Ok(outcome)
    }

    pub fn managed_bytes(&self) -> u64 {
        self.entries.iter().filter(|e| e.source.owns_file()).map(|e| e.size_bytes).sum()
    }
}

/// True when `path` is an existing file below `dir`, after resolving links and `..`.
fn is_inside(path: &Path, dir: &Path) -> bool {
    match (path.canonicalize(), dir.canonicalize()) {
        (Ok(path), Ok(dir)) => path.starts_with(dir),
        _ => false,
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A unique id for something created on this machine.
pub fn new_id(prefix: &str) -> String {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{prefix}:{nanos:x}-{:x}", COUNTER.fetch_add(1, Ordering::Relaxed))
}

/// Copies a file into managed storage through a temporary name, reporting progress in bytes.
pub fn copy_into(source: &Path, dir: &Path, extension: &str, mut progress: impl FnMut(u64)) -> Result<PathBuf> {
    use std::io::{Read, Write};
    fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let stem: String = source
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_alphanumeric() || "-_ ".contains(c) { c } else { '_' })
        .take(60)
        .collect();
    let stem = if stem.trim().is_empty() { "wallpaper".to_owned() } else { stem.trim().to_owned() };
    let target = (1..)
        .map(|n| dir.join(if n == 1 { format!("{stem}.{extension}") } else { format!("{stem} ({n}).{extension}") }))
        .find(|p| !p.exists())
        .expect("unbounded search");
    let temp = dir.join(format!("{}.part", new_id("copy").replace(':', "-")));
    let mut copy = || -> std::io::Result<()> {
        let mut input = fs::File::open(source)?;
        let mut output = fs::File::create(&temp)?;
        let mut buffer = vec![0u8; 1 << 20];
        let mut done = 0;
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            output.write_all(&buffer[..read])?;
            done += read as u64;
            progress(done);
        }
        output.sync_all()?;
        drop(output);
        fs::rename(&temp, &target)
    };
    if let Err(error) = copy() {
        let _ = fs::remove_file(&temp);
        return Err(error).with_context(|| format!("cannot copy {}", source.display()));
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, path: PathBuf, source: Source) -> LibraryEntry {
        LibraryEntry {
            id: id.into(),
            name: id.into(),
            content: Content::Video { path },
            source,
            width: 1920,
            height: 1080,
            duration_seconds: 3.0,
            size_bytes: 5,
            favorite: false,
            added_at: 1,
        }
    }

    #[test]
    fn builtins_are_always_present_and_state_survives() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::isolated(dir.path()).unwrap();
        let mut library = Library::load(&paths);
        assert_eq!(library.entries.len(), 6);
        library.get_mut("builtin:ember-waves").unwrap().favorite = true;
        library.upsert(entry("c", "x.mp4".into(), Source::Catalog { catalog_id: "neon".into(), author: "A".into() }));
        library.save(&paths).unwrap();
        let again = Library::load(&paths);
        assert_eq!(again, library);
        assert_eq!(again.by_catalog_id("neon").unwrap().id, "c");
    }

    #[test]
    fn linked_originals_are_never_deleted() {
        let dir = tempfile::tempdir().unwrap();
        // Even when the original happens to sit inside managed storage.
        let original = dir.path().join("mine.mp4");
        fs::write(&original, b"12345").unwrap();
        let mut library = Library { entries: vec![entry("l", original.clone(), Source::Linked)] };
        assert_eq!(library.remove("l", &[dir.path().into()]).unwrap(), RemoveOutcome::EntryOnly);
        assert!(original.exists());
        assert!(library.entries.is_empty());
    }

    #[test]
    fn managed_copies_are_deleted_only_inside_storage() {
        let store = tempfile::tempdir().unwrap();
        let elsewhere = tempfile::tempdir().unwrap();
        let inside = store.path().join("a.mp4");
        let outside = elsewhere.path().join("b.mp4");
        fs::write(&inside, b"1").unwrap();
        fs::write(&outside, b"1").unwrap();
        let sneaky = store.path().join("..").join(elsewhere.path().file_name().unwrap()).join("b.mp4");
        let mut library = Library {
            entries: vec![
                entry("in", inside.clone(), Source::Managed),
                entry("out", outside.clone(), Source::Managed),
                entry("sneaky", sneaky, Source::Managed),
            ],
        };
        let dirs = [store.path().to_path_buf()];
        assert_eq!(library.remove("in", &dirs).unwrap(), RemoveOutcome::FileDeleted);
        assert_eq!(library.remove("out", &dirs).unwrap(), RemoveOutcome::EntryOnly);
        assert_eq!(library.remove("sneaky", &dirs).unwrap(), RemoveOutcome::EntryOnly);
        assert!(!inside.exists() && outside.exists());
    }

    #[test]
    fn builtins_cannot_be_removed_and_names_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        let mut library = Library::load(&Paths::isolated(dir.path()).unwrap());
        assert!(library.remove("builtin:solar-dust", &[]).is_err());
        assert!(library.rename("builtin:solar-dust", "   ").is_err());
        library.rename("builtin:solar-dust", " Dust\n ").unwrap();
        assert_eq!(library.get("builtin:solar-dust").unwrap().name, "Dust");
    }

    #[test]
    fn copies_get_unique_names_and_leave_no_temporaries() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("my:clip.mp4".replace(':', "+"));
        fs::write(&source, vec![7u8; 3000]).unwrap();
        let store = dir.path().join("store");
        let mut seen = 0;
        let a = copy_into(&source, &store, "mp4", |n| seen = n).unwrap();
        let b = copy_into(&source, &store, "mp4", |_| {}).unwrap();
        assert_ne!(a, b);
        assert_eq!(seen, 3000);
        assert_eq!(fs::read_dir(&store).unwrap().count(), 2);
        assert!(copy_into(&dir.path().join("missing"), &store, "mp4", |_| {}).is_err());
        assert_eq!(fs::read_dir(&store).unwrap().count(), 2);
    }
}
