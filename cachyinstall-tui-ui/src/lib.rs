//! cachyinstall's terminal design system, on `ratatui`: the look and the reusable pieces,
//! taking plain values (text, flags, an index). It knows nothing of installing.
//!
//! Only the 16 basic colours and ASCII markers, so it looks the same on the Linux console
//! as in a terminal emulator. Three levels, each built from those below: [`tokens`] (the
//! theme), [`atoms`] (a titled block, a centred area, text fitting, markers, one-line
//! messages), [`molecules`] (the title bar, a menu, a form row, a dialog, a text view, a
//! list popup, a grid).

pub mod atoms;
pub mod molecules;
pub mod tokens;
