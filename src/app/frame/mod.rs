//! The edges of the window, where the system's own habits show: who draws the buttons, where they go,
//! how the window is dragged, and what's in the menu bar. Each system answers the same four questions.
//! Everything that doesn't need GPUI is in the `platform` crate instead.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
use macos as os;
#[cfg(windows)]
use windows as os;

pub use os::{buttons, handle, margin, set_up};

/// How tall flyleaf's title bar is.
pub const BAR: f32 = 40.;
