//! The window: what it holds, the keys, and which screen is on show.
mod catalog;
pub mod covers;
pub mod frame;
pub mod opening;
pub mod tabs;
mod title_bar;

use crate::{
    app::{covers::CoverState, opening::Fetch, tabs::Tab},
    books::{epub, fetch::Fetchers, library::{Book, Format}, pdf::PdfEngine},
    control,
    gallery::Galleries,
    plugins::{self, Plugin, panel::Panel, settings::Settings},
    reader::{epub::EpubReader, pdf::PdfReader, timeline::Nav},
    store::{self, Progress, State},
    ui::{input::TextInput, motion::{self, Arrive, along, within}, scroll::Scroller, theme::{Mode, Theme, Tint}},
    welcome::Welcome,
};
use gpui::{
    Context, Entity, FocusHandle, KeyDownEvent, ListAlignment, ListState, Rgba, SharedString, Subscription,
    Window, div, prelude::*, px,
};
use std::{collections::HashMap, path::PathBuf, time::Instant};

pub enum Screen {
    Library,
    /// A tab from last time, not loaded until you look at it.
    Asleep,
    Fetching(Fetch),
    Failed(SharedString),
    Pdf(PdfReader),
    Epub(EpubReader),
}

/// What flyleaf was started with.
#[derive(Default)]
pub struct Start {
    /// The folder to use as the library from now on.
    pub library: Option<PathBuf>,
    /// A book on the shelf, by title or path.
    pub book: Option<String>,
    /// A file from anywhere.
    pub file: Option<PathBuf>,
}

pub struct Flyleaf {
    pub books: Vec<Book>,
    pub shown: Vec<usize>,
    /// The whole tree, parents before children: "Design", "Design/Type".
    pub folders: Vec<(String, usize)>,
    /// `None` is every book; `Some("")` is loose files. Takes in the folders below it.
    pub folder: Option<String>,
    pub format: Option<Format>,
    pub search: Entity<TextInput>,
    pub state: State,
    pub theme: Theme,
    pub screen: Screen,
    pub book: Option<Book>,
    pub covers: HashMap<String, CoverState>,
    /// Covers that have only just arrived, and are still fading in.
    fresh: HashMap<String, Instant>,
    /// Titles learned from inside EPUBs, applied the next time the shelf is sorted.
    names: HashMap<String, epub::Names>,
    /// Covers to look for on this PC, then the ones that have to come out of the book itself.
    cover_queue: Vec<Book>,
    cover_looking: usize,
    fetch_queue: Vec<Book>,
    cover_fetching: usize,
    fetchers: Fetchers,
    tick: u64,
    pub notice: Option<SharedString>,
    /// Said in the status bar for a moment, then gone.
    pub said: Option<(SharedString, Instant)>,
    /// The folder that was just unfolded, so its rows can slide out.
    pub unfolded: Option<(String, Instant)>,
    /// The theme and title bar colours being left behind, while they change.
    was_theme: Option<(Theme, Instant)>,
    bar_now: Option<(Rgba, Rgba, Rgba)>,
    bar_was: Option<((Rgba, Rgba, Rgba), Instant)>,
    /// The pointer is on the logomark.
    home_hover: bool,
    pub hovered: Option<usize>,
    /// The letter under the pointer on the A to Z rail.
    pub rail_hover: Option<usize>,
    pub cursor: Option<usize>,
    pub grid: ListState,
    pub grid_scroll: Scroller,
    pub grid_shape: (usize, usize),
    pub nav: Nav,
    pub tabs: Vec<Tab>,
    /// The tab on show. Its screen, book and nav live in the fields above, not in the tab.
    pub active: Option<usize>,
    pub next_tab: u64,
    /// Last session's tabs still have to be put back.
    pub restoring: bool,
    pub galleries: Galleries,
    pub plugins: Vec<Plugin>,
    /// The plugin panel over the book on show.
    pub panel: Option<Panel>,
    pub panel_search: Entity<TextInput>,
    pub plugin_ticket: u64,
    /// The sheet for turning plugins on and off is open.
    pub managing: bool,
    /// Which app opens PDFs and EPUBs, as of when the sheet opened or the window last came to the front.
    pub readers: Option<Vec<platform::Reader>>,
    /// Settings on that sheet, by plugin.
    pub settings: HashMap<String, Settings>,
    /// First `g` of `gg` on the shelf.
    pub shelf_g: bool,
    pub engine: PdfEngine,
    pub focus: FocusHandle,
    /// The first run, until you have a library.
    pub welcome: Option<Welcome>,
    /// What to suggest until a book has been opened.
    pub first: Vec<Book>,
    open_on_start: Option<String>,
    _subs: Vec<Subscription>,
}

impl Flyleaf {
    pub fn new(
        start: Start,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut state: State = store::load("state.json").unwrap_or_default();
        if start.library.is_some() {
            state.root = start.library;
        }
        if state.font_size < 14. {
            state.font_size = 20.;
        }
        if state.theme.is_empty() {
            // Start in whatever light the system is already using.
            use gpui::WindowAppearance::{Dark, VibrantDark};
            let dark = matches!(window.appearance(), Dark | VibrantDark);
            state.theme = if dark { Mode::Night } else { Mode::Day }.name().into();
        }
        let theme = Theme::of(Mode::from_name(&state.theme));
        let search = cx.new(|cx| TextInput::new("Search", cx));
        let panel_search = cx.new(|cx| TextInput::new("Search", cx));
        let subs = vec![
            cx.observe(&panel_search, |this, _, cx| this.panel_typed(cx)),
            cx.observe(&search, |this, _, cx| this.refilter(cx)),
            // You may be back from choosing in Settings.
            cx.observe_window_activation(window, |this, window, cx| {
                if this.managing && window.is_window_active() {
                    this.readers = platform::readers();
                    cx.notify();
                }
            }),
            cx.on_app_quit(|this, _| {
                this.remember_place();
                control::close();
                async {}
            }),
        ];
        // Closing the window drops this view before the app quits, so save the place first.
        let me = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            me.update(cx, |this, _| this.remember_place()).ok();
            control::close();
            true
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut this = Self {
            books: Vec::new(),
            shown: Vec::new(),
            folders: Vec::new(),
            folder: None,
            format: None,
            search,
            state,
            theme,
            screen: Screen::Library,
            book: None,
            covers: HashMap::new(),
            fresh: HashMap::new(),
            names: store::load("names.json").unwrap_or_default(),
            cover_queue: Vec::new(),
            cover_looking: 0,
            fetch_queue: Vec::new(),
            cover_fetching: 0,
            fetchers: Fetchers::start(),
            tick: 0,
            notice: None,
            said: None,
            unfolded: None,
            was_theme: None,
            bar_now: None,
            bar_was: None,
            home_hover: false,
            hovered: None,
            rail_hover: None,
            cursor: None,
            grid: ListState::new(0, ListAlignment::Top, px(600.)),
            grid_scroll: Scroller::default(),
            grid_shape: (0, 0),
            nav: Nav::default(),
            tabs: Vec::new(),
            active: None,
            next_tab: 1,
            restoring: true,
            galleries: Galleries::load(),
            plugins: plugins::find(Vec::new()),
            panel: None,
            panel_search,
            plugin_ticket: 0,
            managing: false,
            readers: None,
            settings: HashMap::new(),
            shelf_g: false,
            engine: PdfEngine::start(),
            focus,
            welcome: None,
            first: Vec::new(),
            open_on_start: start.book,
            _subs: subs,
        };
        if this.state.root.is_none() {
            this.welcome = Some(Welcome::new(cx));
        }
        // Last known shelf first, so the window is never empty while Drive wakes up.
        if let Some((root, books)) = store::load::<(PathBuf, Vec<Book>)>("shelf.json")
            && Some(&root) == this.state.root.as_ref()
        {
            this.set_books(books, cx);
        }
        if let Some(file) = &start.file {
            let _ = this.open_file(file, cx);
        }
        this.rescan(cx);
        match control::listen() {
            Ok(calls) => cx.spawn_in(window, async move |this, cx| control::run(this, calls, cx).await).detach(),
            // Reading works without it.
            Err(e) => eprintln!("agents can't connect: {e:#}"),
        }
        this
    }

    pub fn save_state(&mut self) {
        if !self.restoring {
            self.state.tabs = self.tabs.iter().map(|t| t.book.key()).collect();
            let shelved = |t: &&Tab| self.books.iter().any(|b| b.path == t.book.path);
            self.state.visitors =
                self.tabs.iter().filter(|t| !shelved(t)).map(|t| t.book.path.clone()).collect();
            if let Some(b) = &self.book {
                self.state.last_tab = Some(b.key());
            }
        }
        if let Err(e) = store::save("state.json", &self.state) {
            eprintln!("saving state: {e:#}");
        }
    }

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if mode != self.theme.mode {
            self.was_theme = (!cx.reduce_motion()).then(|| (self.theme, Instant::now()));
        }
        self.state.theme = mode.name().into();
        self.theme = Theme::of(mode);
        self.save_state();
        cx.notify();
    }

    pub fn font_size(&self) -> f32 {
        let own = self.book.as_ref().and_then(|b| self.progress(b)?.font_size);
        own.unwrap_or(self.state.font_size)
    }

    pub fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        let size = size.clamp(14., 32.);
        // This book keeps it, and books you haven't adjusted follow the latest choice.
        self.state.font_size = size;
        if let Some(p) = self.book.as_ref().and_then(|b| self.state.progress.get_mut(&b.key())) {
            p.font_size = Some(size);
        }
        self.save_state();
        if let Screen::Epub(r) = &self.screen {
            r.list.remeasure();
        }
        cx.notify();
    }

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        let typing = gpui::Focusable::focus_handle(self.search.read(cx), cx).is_focused(window);
        if k.key == "f11" {
            window.toggle_fullscreen();
            return;
        }
        // Shortcuts are on Cmd on a Mac and Ctrl on Windows. The Vim keys are on Ctrl on both.
        let command = m.secondary(cx);
        if m.alt || (m.platform && !command) {
            return;
        }
        if self.tab_key(e, window, cx) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // The shelf underneath mustn't hear what's typed into the sheet.
        if self.managing {
            if k.key == "escape" {
                self.managing = false;
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        if let Some(ours) = self.panel_key(e, window, cx) {
            if ours {
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        // Cmd isn't Ctrl to the readers, and `d` with Cmd held isn't `d`. All they want it for is zooming.
        if m.platform && !matches!(self.screen, Screen::Library) && !matches!(k.key.as_str(), "+" | "=" | "-") {
            return;
        }
        let handled = match &self.screen {
            Screen::Library if self.welcome.is_some() => self.welcome_key(&k.key, window, cx),
            Screen::Library => self.library_key(&k.key, command || m.control, m.shift, typing, window, cx),
            Screen::Pdf(_) => {
                self.reader_key(e, window, cx)
                    || self.pdf_key(&k.key, m.shift, window, cx)
                    || self.plugin_key(e, window, cx)
            }
            Screen::Epub(_) => {
                self.reader_key(e, window, cx)
                    || self.epub_key(&k.key, m.shift, window, cx)
                    || self.plugin_key(e, window, cx)
            }
            _ if matches!(k.key.as_str(), "escape" | "q") => {
                self.close_active(window, cx);
                true
            }
            _ => false,
        };
        if handled {
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// A book's colours for a large area, keeping step while the theme changes.
    pub fn field(&self, letter: usize) -> Tint {
        let to = Tint::field(letter, self.theme.mode);
        match &self.was_theme {
            Some((was, at)) => Tint::between(Tint::field(letter, was.mode), to, along(*at, motion::LIGHT)),
            None => to,
        }
    }

    pub fn letter(&self) -> usize {
        self.book.as_ref().map_or(26, |b| b.letter())
    }

    pub fn progress(&self, book: &Book) -> Option<&Progress> {
        self.state.progress.get(&book.key())
    }
}

impl Render for Flyleaf {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Mid-change `theme` is a blend; its mode is always the one we're heading for.
        let settled = Theme::of(self.theme.mode);
        if let Some((was, at)) = self.was_theme {
            if within(at, motion::LIGHT) {
                window.request_animation_frame();
                self.theme = Theme::between(&was, &settled, along(at, motion::LIGHT));
            } else {
                self.was_theme = None;
                self.theme = settled;
            }
        }
        let t = self.theme;
        let bar = self.title_bar(window, cx);
        let reading = matches!(self.screen, Screen::Pdf(_) | Screen::Epub(_));
        let mut panels = if reading { self.panels(window, cx) } else { Vec::new() };
        panels.extend(self.panel_view(window, cx));
        if matches!(self.screen, Screen::Library) {
            panels.extend(self.settings_sheet(window, cx));
        }
        if !self.managing && !self.settings.is_empty() {
            self.settings.clear();
            window.focus(&self.focus, cx);
        }
        // A panel that closed under your hands leaves the keys to the window.
        if self.panel.is_none() && gpui::Focusable::focus_handle(self.panel_search.read(cx), cx).is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let body = match self.screen {
            Screen::Library | Screen::Asleep => self.shelf(window, cx),
            Screen::Fetching(_) | Screen::Failed(_) => self.waiting(cx),
            Screen::Pdf(_) => self.pdf_view(window, cx),
            Screen::Epub(_) => self.epub_view(window, cx),
        };
        let view: SharedString = match (&self.screen, self.active.and_then(|i| self.tabs.get(i))) {
            (Screen::Fetching(_), Some(tab)) => format!("fetching {}", tab.id).into(),
            (Screen::Pdf(_) | Screen::Epub(_) | Screen::Failed(_), Some(tab)) => format!("tab {}", tab.id).into(),
            _ => "library".into(),
        };
        let body = div().size_full().child(body).arrive(view, motion::VIEW);
        div()
            .id("flyleaf")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_move(cx.listener(Self::scrub_move))
            .on_mouse_up(gpui::MouseButton::Left, cx.listener(Self::scrub_end))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.ink)
            .font_family("Schibsted Grotesk")
            .text_size(px(14.))
            .line_height(px(20.))
            .child(bar)
            .child(div().relative().flex_1().min_h_0().w_full().child(body).children(panels))
    }
}
