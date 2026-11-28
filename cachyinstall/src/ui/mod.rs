//! The interactive installer.

use crate::app::Session;

/// Runs the TUI.
pub fn run(_session: Session) -> std::io::Result<()> {
    Err(std::io::Error::other("TUI not written yet"))
}
