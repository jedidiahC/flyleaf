//! flyleaf, an ebook reader. Where things are:
//!
//! - `app`: the window. It holds everything on show, loads books and covers, and keeps the tabs.
//! - `shelf`, `gallery`, `reader`, `welcome`: the screens. Each adds its own part to `app::Flyleaf`.
//! - `plugins`, `control`: ways in from outside, for plugins and for agents.
//! - `ui`: the look, the motion, and the pieces screens share.
//! - `books`: files on disk and what's inside them. It never touches the window.
//! - `store`: what's remembered between runs.
//!
//! `src/bin` has the two programs that run beside it: the MCP server, and the Obsidian plugin.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod books;
mod control;
mod data_dir;
mod gallery;
mod plugins;
mod reader;
mod shelf;
mod store;
mod system;
mod ui;
mod welcome;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use std::{borrow::Cow, path::PathBuf};

/// `flyleaf [library folder] [--open <title or path>]`
fn main() {
    data_dir::move_in();
    let mut root = None;
    let mut open = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--open" {
            open = args.next();
        } else {
            root = Some(PathBuf::from(arg));
        }
    }
    gpui_platform::application().run(move |cx: &mut App| {
        macro_rules! font {
            ($name:literal) => {
                Cow::Borrowed(&include_bytes!(concat!("../assets/fonts/", $name, ".ttf"))[..])
            };
        }
        let fonts = vec![
            font!("SchibstedGrotesk-400"),
            font!("SchibstedGrotesk-500"),
            font!("SchibstedGrotesk-600"),
            font!("SchibstedGrotesk-700"),
            font!("Literata-400"),
            font!("Literata-400i"),
            font!("Literata-600"),
            font!("Literata-600i"),
        ];
        if let Err(e) = cx.text_system().add_fonts(fonts) {
            eprintln!("fonts: {e:#}");
        }
        ui::input::bind_keys(cx);
        cx.set_reduce_motion(system::wants_stillness());
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(900.), px(600.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("flyleaf".into()),
                    appears_transparent: true,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            move |window, cx| cx.new(|cx| app::Flyleaf::new(root, open, window, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
