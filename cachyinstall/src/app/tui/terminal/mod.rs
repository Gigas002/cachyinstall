//! The real terminal: ratatui on crossterm.

use std::io;
use std::time::Duration;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEvent, KeyEventKind};

use crate::screens::wizard::Wizard;
use crate::screens::wizard::view;
use crate::screens::wizard::view_model::WizardVm;

/// The terminal, in the TUI's mode until [`Crossterm::leave`].
pub struct Crossterm {
    term: DefaultTerminal,
}

impl Crossterm {
    /// Takes the terminal: raw mode, the alternate screen.
    ///
    /// # Errors
    ///
    /// When it can't be set up.
    pub fn enter() -> io::Result<Self> {
        Ok(Self {
            term: ratatui::try_init()?,
        })
    }

    /// Gives the terminal back as it was.
    ///
    /// # Errors
    ///
    /// When it can't be restored.
    pub fn leave(self) -> io::Result<()> {
        ratatui::try_restore()
    }
}

impl crate::ui::Terminal for Crossterm {
    fn width(&mut self) -> io::Result<u16> {
        Ok(self.term.size()?.width)
    }

    fn draw(&mut self, w: &Wizard) -> io::Result<()> {
        self.term
            .draw(|f| view::draw(f, &WizardVm::new(w)))
            .map(|_| ())
    }

    fn poll_key(&mut self, timeout: Duration) -> io::Result<Option<KeyEvent>> {
        if event::poll(timeout)?
            && let Event::Key(k) = event::read()?
            && k.kind == KeyEventKind::Press
        {
            return Ok(Some(k));
        }
        Ok(None)
    }

    fn suspend(&mut self, run: &mut dyn FnMut()) -> io::Result<()> {
        ratatui::try_restore()?;
        run();
        self.term = ratatui::try_init()?;
        self.term.clear()
    }
}
