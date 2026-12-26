//! Minimal file logger. Both processes run without a console.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::Instant;

struct Logger {
    file: Mutex<File>,
    start: Instant,
}

impl log::Log for Logger {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        // Graphics libraries are chatty below warnings.
        let ours = ["manager", "renderer", "rusted_bg", "media", "storage", "catalog", "platform", "procedural"];
        metadata.level() <= log::Level::Warn || ours.iter().any(|o| metadata.target().starts_with(o))
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            if let Ok(mut file) = self.file.lock() {
                let _ = writeln!(file, "{:9.3} {:5} {}", self.start.elapsed().as_secs_f32(), record.level(), record.args());
            }
        }
    }
    fn flush(&self) {}
}

/// Logs to `path`, starting over when it has grown past 1 MB, and records panics.
pub fn init(path: &Path) {
    let large = std::fs::metadata(path).is_ok_and(|m| m.len() > 1_000_000);
    let file = OpenOptions::new().create(true).write(true).append(!large).truncate(large).open(path);
    if let Ok(file) = file {
        let logger = Logger { file: Mutex::new(file), start: Instant::now() };
        if log::set_boxed_logger(Box::new(logger)).is_ok() {
            log::set_max_level(log::LevelFilter::Info);
        }
    }
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        default(info);
    }));
}
