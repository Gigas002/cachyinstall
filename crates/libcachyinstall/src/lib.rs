//! Library of cachyinstall: the catalog, the answers, hardware probing parsers, and the
//! install plan they produce. No UI.

pub mod answers;
pub mod bcachefs;
pub mod catalog;
pub mod disk;
pub mod error;
pub mod hardware;
pub mod mkfs;
pub mod pacman;
pub mod plan;
pub mod query;
pub mod runner;
pub mod stage;
pub mod system;

pub use error::{Error, Result};
