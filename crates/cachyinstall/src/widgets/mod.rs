//! The wizard's widgets. Each is a `Props` (what it shows, as plain values), a `props`
//! function that reads it from the wizard, and a `render` that draws it with the design
//! system (`cachyinstall-tui-ui`).

pub mod bottom;
pub mod form;
pub mod packages;
pub mod popup;
pub mod progress;
pub mod sidebar;
pub mod summary;
pub mod title_bar;
