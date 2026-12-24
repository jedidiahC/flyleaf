//! The icons flyleaf draws, from its own small font, so they're the same on every system.
//!
//! Each sits at the character Segoe Fluent Icons gives it, which is how plugins name theirs. To add one,
//! add it to assets/fonts/icons/build.py and run that.
use gpui::SharedString;

pub const FONT: &str = "Flyleaf Icons";

pub const ADD: &str = "\u{E710}";
pub const BIGGER: &str = "\u{E8E8}";
pub const CHAT: &str = "\u{E8F2}";
pub const CLOSE: &str = "\u{E711}";
pub const CONTENTS: &str = "\u{E700}";
pub const DELETE: &str = "\u{E74D}";
pub const DOWN: &str = "\u{E70D}";
pub const LIGHT: &str = "\u{E793}";
pub const ONE_PAGE: &str = "\u{E7C3}";
pub const PUZZLE: &str = "\u{EA86}";
pub const REFRESH: &str = "\u{E72C}";
pub const RIGHT: &str = "\u{E76C}";
pub const SEARCH: &str = "\u{E721}";
pub const SETTINGS: &str = "\u{E713}";
pub const SMALLER: &str = "\u{E8E7}";
pub const SUBTRACT: &str = "\u{E738}";
pub const TICK: &str = "\u{E73E}";
pub const TWO_PAGES: &str = "\u{E89A}";
pub const UP: &str = "\u{E70E}";
pub const WARNING: &str = "\u{E7BA}";
/// Only plugins use these so far.
const FOR_PLUGINS: [&str; 3] = ["\u{E70B}", "\u{E71B}", "\u{E76E}"];

const ALL: [&str; 23] = [
    ADD, BIGGER, CHAT, CLOSE, CONTENTS, DELETE, DOWN, LIGHT, ONE_PAGE, PUZZLE, REFRESH, RIGHT, SEARCH, SETTINGS,
    SMALLER, SUBTRACT, TICK, TWO_PAGES, UP, WARNING, FOR_PLUGINS[0], FOR_PLUGINS[1], FOR_PLUGINS[2],
];

/// The font and character for an icon a plugin asked for. Windows 11 has every Segoe one. Elsewhere, one
/// that flyleaf doesn't draw becomes the puzzle piece.
pub fn from_plugin(icon: &str) -> (&'static str, SharedString) {
    match ALL.iter().find(|ours| **ours == icon) {
        Some(ours) => (FONT, (*ours).into()),
        None if cfg!(windows) => ("Segoe Fluent Icons", icon.to_string().into()),
        None => (FONT, PUZZLE.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `m` too: without one a Mac won't load the font, and draws a question mark for every icon.
    #[test]
    fn the_font_has_them_all() {
        let font = include_bytes!("../../assets/fonts/icons/FlyleafIcons.ttf");
        let font = ttf_parser::Face::parse(font, 0).unwrap();
        for icon in ALL.into_iter().chain(["m"]) {
            assert!(font.glyph_index(icon.chars().next().unwrap()).is_some(), "{}", icon.escape_unicode());
        }
    }

    #[test]
    fn plugins_get_ours_when_we_have_it() {
        assert_eq!(from_plugin("\u{E70B}").0, FONT);
        let (font, icon) = from_plugin("\u{E774}");
        assert_eq!((font, icon.as_ref()) == (FONT, PUZZLE), !cfg!(windows));
    }
}
