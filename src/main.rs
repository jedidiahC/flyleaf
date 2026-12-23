#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod control;
mod cover;
mod data_dir;
mod endpaper;
mod epub;
mod fetch;
mod gallery;
mod input;
mod library;
mod motion;
mod palette;
mod panel;
mod pdf;
mod pixels;
mod plugin_settings;
mod plugins;
mod read_epub;
mod read_pdf;
mod shelf;
mod system;
mod tabs;
mod theme;
mod timeline;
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
        input::bind_keys(cx);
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
