//! `--demo`: the full interface with separate, temporary storage. The catalog comes from the
//! example files through a small server on this computer, so browsing and downloading use the
//! same code as the real thing. The desktop is not touched.

use catalog::loopback::{serve, Control};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use storage::Paths;
use url::Url;

pub fn paths() -> anyhow::Result<Paths> {
    let root = std::env::temp_dir().join("rusted-bg-demo");
    let _ = std::fs::remove_dir_all(&root);
    Paths::isolated(&root)
}

fn example_catalog() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("examples").join("catalog")));
    // Started with `cargo run` or from the project folder.
    let source = PathBuf::from("examples/catalog");
    beside.into_iter().chain([source]).find(|p| p.join("catalog.json").exists())
}

/// Serves the example catalog and returns the address of its catalog.json.
pub fn start_server(runtime: &tokio::runtime::Runtime) -> Option<Url> {
    let root = example_catalog()?;
    let control = Arc::new(Control::default());
    // Slow enough to see progress, speed and cancelling.
    control.speed.store(1_500_000, Ordering::Relaxed);
    let base = runtime.block_on(serve(root, control)).ok()?;
    base.join("catalog.json").ok()
}
