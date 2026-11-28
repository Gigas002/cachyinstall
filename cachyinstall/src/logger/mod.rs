//! Logging to a file. The terminal belongs to the TUI, so nothing is logged there.

use std::fs::OpenOptions;
use std::sync::Mutex;

use crate::settings::Settings;

/// Starts logging to the settings' log file; does nothing without one.
pub fn init(s: &Settings) -> Result<(), String> {
    let Some(path) = &s.log else { return Ok(()) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("cannot open log {}: {e}", path.display()))?;
    tracing_subscriber::fmt()
        .with_writer(Mutex::new(file))
        .with_ansi(false)
        .with_target(false)
        .with_max_level(s.log_level)
        .try_init()
        .map_err(|e| format!("cannot start logging: {e}"))
}
