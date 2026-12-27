//! Logger writing to `%APPDATA%\CinnaSync\cinnasync.log` (previous run kept as `.old.log`)
//! and stderr.

use log::{Level, LevelFilter, Log, Metadata, Record};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

struct Logger {
    file: Mutex<Option<File>>,
    level: LevelFilter,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

pub fn init(debug: bool) {
    let path = crate::config::path("cinnasync.log");
    let _ = std::fs::rename(&path, crate::config::path("cinnasync.old.log"));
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

fn timestamp() -> String {
    // UTC wall clock without pulling in a date crate.
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    format!("{h:02}:{m:02}:{s:02}Z")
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
        let line = format!("{} {level} {}", timestamp(), record.args());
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
