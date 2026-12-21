//! The config file: discovery, reading, deserializing. No precedence here.

use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The config file's contents. Every key is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    /// Package catalog file.
    pub catalog: Option<PathBuf>,
    /// Mount point of the new system.
    pub target: Option<String>,
    /// Log file.
    pub log: Option<PathBuf>,
    /// Log level: error, warn, info, debug, trace.
    pub log_level: Option<String>,
}

/// Config errors.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// The file can't be read.
    #[error("cannot read config {path}: {source}")]
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: std::io::Error,
    },
    /// The file isn't valid.
    #[error("invalid config {path}: {source}")]
    Parse {
        /// The file.
        path: PathBuf,
        /// Why (names the key).
        #[source]
        source: toml::de::Error,
    },
}

/// The default location: `~/.config/cachyinstall/config.toml`.
pub fn default_path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("cachyinstall").join("config.toml"))
}

/// Loads the config: `explicit` must exist; the default path is read only if present;
/// `skip` reads nothing.
pub fn load(explicit: Option<&Path>, skip: bool) -> Result<Option<FileConfig>, ConfigError> {
    if skip {
        return Ok(None);
    }
    let path = match explicit {
        Some(p) => p.to_path_buf(),
        None => match default_path() {
            Some(p) if p.exists() => p,
            _ => return Ok(None),
        },
    };
    let text = std::fs::read_to_string(&path).map_err(|source| ConfigError::Read {
        path: path.clone(),
        source,
    })?;
    parse(&text, &path).map(Some)
}

/// Parses config text; `path` names it in errors.
pub fn parse(text: &str, path: &Path) -> Result<FileConfig, ConfigError> {
    toml::from_str(text).map_err(|source| ConfigError::Parse {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests;
