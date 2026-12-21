//! The library's error type.

use std::path::PathBuf;

/// Everything the library can fail with. Messages name the input that was wrong.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A TOML document (catalog, answers) could not be parsed.
    #[error("cannot parse {what}: {source}")]
    Toml {
        /// What was parsed: "catalog /path", "answers", ...
        what: String,
        /// The parser's error, which names the key and line.
        #[source]
        source: toml::de::Error,
    },

    /// A catalog parsed but breaks a rule (duplicate ids, empty category, ...).
    #[error("invalid catalog: {0}")]
    Catalog(String),

    /// Answers parsed but can't be installed as given. Each entry is one problem.
    #[error("invalid answers:\n  - {}", .0.join("\n  - "))]
    Answers(Vec<String>),

    /// Output of a system tool (lsblk, /proc/cpuinfo, ...) could not be understood.
    #[error("cannot understand {what}: {detail}")]
    Probe {
        /// The tool or file.
        what: String,
        /// What was wrong with it.
        detail: String,
    },

    /// A package lookup (pacman, the AUR) failed.
    #[error("package lookup: {0}")]
    Lookup(String),

    /// A file could not be read or written.
    #[error("{action} {path}: {source}")]
    Io {
        /// "cannot read", "cannot write", ...
        action: &'static str,
        /// The file.
        path: PathBuf,
        /// The OS error.
        #[source]
        source: std::io::Error,
    },

    /// An external command could not be started or failed.
    #[error("command failed: {command}: {detail}")]
    Command {
        /// The command line, secrets redacted.
        command: String,
        /// Exit status or start error.
        detail: String,
    },
}

/// Shorthand for results with [`Error`].
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// An [`Error::Io`] for `path`.
    pub fn io(action: &'static str, path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        Self::Io {
            action,
            path: path.into(),
            source,
        }
    }
}

#[cfg(test)]
mod tests;
