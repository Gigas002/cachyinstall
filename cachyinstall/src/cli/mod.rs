//! Command-line definitions. Parsed only in `main`.

use std::path::PathBuf;

use clap::{ArgAction, Parser, Subcommand};

/// TUI installer for a minimal, GUI-less CachyOS with bcachefs.
#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Cli {
    /// Run every screen on a fake machine; nothing is executed.
    #[arg(long, global = true)]
    pub demo: bool,

    /// Detect the real machine, but print the install plan instead of running it.
    #[arg(long, global = true)]
    pub dry_run: bool,

    /// Answers file to start from (TOML; see examples/answers.toml).
    #[arg(long, global = true, value_name = "FILE")]
    pub answers: Option<PathBuf>,

    /// Install from --answers without the TUI.
    #[arg(long, short = 'y', requires = "answers")]
    pub yes: bool,

    /// Package catalog to use instead of the built-in one.
    #[arg(long, global = true, value_name = "FILE")]
    pub catalog: Option<PathBuf>,

    /// Where the new system is mounted.
    #[arg(long, global = true, value_name = "DIR")]
    pub target: Option<String>,

    /// Log file.
    #[arg(long, global = true, value_name = "FILE")]
    pub log: Option<PathBuf>,

    /// Config file (default: ~/.config/cachyinstall/config.toml, if present).
    #[arg(long, global = true, value_name = "FILE", conflicts_with = "no_config")]
    pub config: Option<PathBuf>,

    /// Don't read any config file.
    #[arg(long, global = true)]
    pub no_config: bool,

    /// More detail in the log (-v debug, -vv trace).
    #[arg(short, long, global = true, action = ArgAction::Count)]
    pub verbose: u8,

    /// What to do (default: install).
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Print the install plan for --answers as a bash script.
    Plan,
    /// Show or check the package catalog.
    Catalog {
        /// What to do with it.
        #[command(subcommand)]
        action: CatalogAction,
    },
}

/// `catalog` subcommands.
#[derive(Debug, Subcommand)]
pub enum CatalogAction {
    /// Print the catalog in use (TOML).
    Show,
    /// Check that every repository package of the catalog exists (pacman -Si).
    Check,
}

#[cfg(test)]
mod tests;
