//! File logging and diagnostics.
//!
//! Release builds have no console, so errors would otherwise disappear. A
//! small append-only log is written to `%LOCALAPPDATA%\H264toAVI\logs\app.log`.
//! The Diagnostics button in the UI copies a system summary and opens this file.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use log::{LevelFilter, Log, Metadata, Record};

const LOG_LIMIT_BYTES: u64 = 5 * 1024 * 1024;

struct FileLogger {
    file: Mutex<File>,
    level: LevelFilter,
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= self.level
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_secs())
            .unwrap_or_default();
        if let Ok(mut file) = self.file.lock() {
            let _ = writeln!(
                file,
                "[{timestamp}] {:<5} {}: {}",
                record.level(),
                record.target(),
                record.args()
            );
            let _ = file.flush();
        }
    }

    fn flush(&self) {
        if let Ok(mut file) = self.file.lock() {
            let _ = file.flush();
        }
    }
}

/// Default log path. The directory is created by [`init`].
pub fn log_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("H264toAVI").join("logs").join("app.log")
}

/// Initializes the file logger. Returns the path even when the log file could
/// not be opened, so the UI can still open the folder for diagnostics.
pub fn init() -> PathBuf {
    let path = log_path();
    let Some(parent) = path.parent() else {
        return path;
    };
    if fs::create_dir_all(parent).is_err() {
        return path;
    }

    if fs::metadata(&path)
        .map(|metadata| metadata.len() > LOG_LIMIT_BYTES)
        .unwrap_or(false)
    {
        let old = path.with_extension("old.log");
        let _ = fs::remove_file(&old);
        let _ = fs::rename(&path, old);
    }

    let Ok(file) = OpenOptions::new().create(true).append(true).open(&path) else {
        return path;
    };

    let logger = FileLogger {
        file: Mutex::new(file),
        level: LevelFilter::Debug,
    };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(LevelFilter::Debug);
    }
    path
}

/// Log panics and keep the default hook (which also prints in debug builds).
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        default_hook(info);
    }));
}

/// Human-readable diagnostics copied by the UI button.
pub fn diagnostics(log_path: &Path, last_error: Option<&str>) -> String {
    let exe = std::env::current_exe()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "<unknown>".to_owned());
    let cwd = std::env::current_dir()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|_| "<unknown>".to_owned());
    let renderer = std::env::var("H264TOAVI_RENDERER").unwrap_or_else(|_| "wgpu".to_owned());

    format!(
        "H.264 to AVI {version}\n\
         OS: {os} {arch}\n\
         Renderer: {renderer}\n\
         Exe: {exe}\n\
         CWD: {cwd}\n\
         Log: {log}\n\
         Last error: {error}\n",
        version = env!("CARGO_PKG_VERSION"),
        os = std::env::consts::OS,
        arch = std::env::consts::ARCH,
        log = log_path.display(),
        error = last_error.unwrap_or("none"),
    )
}

/// Last part of the log, suitable for pasting into a bug report.
pub fn log_tail(log_path: &Path) -> String {
    let Ok(mut file) = File::open(log_path) else {
        return String::from("<log file not available>");
    };
    let mut bytes = Vec::new();
    let _ = file.read_to_end(&mut bytes);
    let start = bytes.len().saturating_sub(8192);
    String::from_utf8_lossy(&bytes[start..]).into_owned()
}
