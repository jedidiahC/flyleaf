//! flyleaf, an ebook reader. Where things are:
//!
//! - `app`: the window. It holds everything on show, loads books and covers, and keeps the tabs.
//! - `shelf`, `gallery`, `reader`, `welcome`: the screens. Each adds its own part to `app::Flyleaf`.
//! - `plugins`, `control`: ways in from outside, for plugins and for agents.
//! - `ui`: the look, the motion, and the pieces screens share.
//! - `books`: files on disk and what's inside them. It never touches the window.
//! - `store`: what's remembered between runs.
//! - `setup`: putting flyleaf on a Windows PC and taking it off again. The installer is this same program.
//!
//! What differs between Windows and macOS is kept in two places: `app::frame` for the window's edges, and
//! the `platform` crate for everything else.
//!
//! `src/bin` has the two programs that run beside it: the MCP server, and the Obsidian plugin.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod books;
mod control;
mod gallery;
mod plugins;
mod reader;
#[cfg(windows)]
mod setup;
mod shelf;
mod store;
mod ui;
mod welcome;

use app::Start;
use door::Door;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, prelude::*, px, size};
use serde_json::json;
use std::{
    borrow::Cow,
    fs::{self, File},
    path::{Path, PathBuf},
    thread::sleep,
    time::{Duration, Instant},
};

/// `flyleaf [book or library folder] [--open <title or path>]`
///
/// On Windows there's also `--uninstall`, and `--quiet` to install or uninstall without a window.
fn main() {
    #[cfg(windows)]
    if setup::wanted() {
        return setup::run();
    }
    platform::move_in();
    let mut start = Start::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--open" {
            start.book = args.next().map(|book| book.to_string_lossy().into_owned());
            continue;
        }
        let path = std::path::absolute(&arg).unwrap_or_else(|_| PathBuf::from(&arg));
        // Anything but a folder is meant as a book, if only so we can say what's wrong with it.
        if path.is_dir() {
            start.library = Some(path);
        } else {
            start.file = Some(path);
        }
    }
    let first = first_one();
    if let Some(file) = &start.file
        && first.is_none()
        && hand_over(file)
    {
        return;
    }
    gpui_platform::application().run(move |cx: &mut App| {
        prepare(cx);
        app::frame::set_up(cx);
        let bounds = Bounds::centered(None, size(px(1440.), px(900.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(900.), px(600.))),
            ..window_options()
        };
        cx.open_window(options, move |window, cx| cx.new(|cx| app::Flyleaf::new(start, window, cx)))
            .detach_and_log_err(cx);
        cx.activate(true);
    });
    drop(first);
}

/// In the data folder, and locked while flyleaf runs.
const RUNNING: &str = "open.lock";

/// Held by the first flyleaf for as long as it runs, so a file opened meanwhile goes to it. Several files
/// opened at once start several copies, and this is how they agree on one before any has a window.
fn first_one() -> Option<File> {
    fs::create_dir_all(store::data_dir()).ok()?;
    let lock = File::create(store::data_dir().join(RUNNING)).ok()?;
    lock.try_lock().is_ok().then_some(lock)
}

/// Have the flyleaf that's already running open this. False if it never answers.
fn hand_over(file: &Path) -> bool {
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(10) {
        if let Some(door) = Door::find() {
            // An error is an answer too: it's on show in that window.
            let _ = door.ask(door::OPEN_FILE, &json!({ "path": file }), Duration::from_secs(10));
            return true;
        }
        sleep(Duration::from_millis(100));
    }
    false
}

/// What any window of ours needs first: the fonts, the keys, and leaving when the last one closes.
fn prepare(cx: &mut App) {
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
        font!("icons/FlyleafIcons"),
    ];
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("fonts: {e:#}");
    }
    ui::input::bind_keys(cx);
    cx.set_reduce_motion(platform::wants_stillness());
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}

/// A window with our own title bar.
fn window_options() -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("flyleaf".into()),
            appears_transparent: true,
            // In the middle of our bar, which is taller than the usual one.
            traffic_light_position: Some(point(px(13.), px((app::frame::BAR - 14.) / 2.))),
        }),
        // Only macOS asks. The bar moves the window itself, so dragging a tab doesn't.
        app_owns_titlebar_drag: true,
        ..Default::default()
    }
}
