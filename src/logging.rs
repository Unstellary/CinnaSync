//! Logger writing to `%APPDATA%\CinnaSync\cinnasync.log` (les cinq précédents sont gardés)
//! and stderr.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};

struct Logger {
    file: Mutex<Option<File>>,
    level: LevelFilter,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

/// `nom` : le fichier, sans son extension.
pub fn init(debug: bool, nom: &str) {
    let path = crate::config::path(&format!("{nom}.log"));
    cinnasync_core::journaux::tourner(&path);
    let mut file = OpenOptions::new().create(true).write(true).truncate(true).open(&path).ok();
    // UTF-8 BOM so Notepad and Windows PowerShell 5.1 show "°C" and "…" correctly.
    if let Some(f) = file.as_mut() {
        let _ = f.write_all("\u{feff}".as_bytes());
    }
    let level = if debug { LevelFilter::Debug } else { LevelFilter::Info };
    let logger = LOGGER.get_or_init(|| Logger { file: Mutex::new(file), level });
    if log::set_logger(logger).is_ok() {
        log::set_max_level(level);
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= self.level && metadata.target().starts_with(env!("CARGO_CRATE_NAME"))
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let level = match record.level() {
            Level::Error => "ERROR",
            Level::Warn => "WARN ",
            Level::Info => "INFO ",
            Level::Debug => "DEBUG",
            Level::Trace => "TRACE",
        };
        let line = format!("{} {level} {}", cinnasync_core::journaux::heure(), record.args());
        if let Some(f) = self.file.lock().unwrap().as_mut() {
            let _ = writeln!(f, "{line}");
        }
        eprintln!("{line}");
    }

    fn flush(&self) {
        if let Some(f) = self.file.lock().unwrap().as_mut() {
            let _ = f.flush();
        }
    }
}
