//! cachyinstall: TUI installer for a minimal, GUI-less CachyOS with bcachefs.

use std::process::ExitCode;

use clap::Parser;

mod app;
mod cli;
mod config;
mod logger;
#[cfg(feature = "tui")]
mod screens;
mod settings;
#[cfg(all(test, feature = "tui"))]
mod testing;
#[cfg(feature = "tui")]
mod ui;
#[cfg(feature = "tui")]
mod widgets;

fn main() -> ExitCode {
    let cli = cli::Cli::parse();
    let fail = |code: u8, msg: &dyn std::fmt::Display| {
        eprintln!("error: {msg}");
        ExitCode::from(code)
    };
    let file = match config::load(cli.config.as_deref(), cli.no_config) {
        Ok(f) => f,
        Err(e) => return fail(2, &e),
    };
    let settings = match settings::resolve(&cli, file) {
        Ok(s) => s,
        Err(e) => return fail(2, &e),
    };
    if let Err(e) = logger::init(&settings) {
        return fail(1, &e);
    }
    match app::run(&settings, &mut std::io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e}");
            fail(e.code(), &e)
        }
    }
}
