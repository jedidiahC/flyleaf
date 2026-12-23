//! State, loading and the window frame. Screens live in shelf.rs, read_pdf.rs and read_epub.rs.
use crate::{
    control,
    epub::{self, EpubBook},
    fetch::{self, Fetchers},
    gallery::Galleries,
    input::TextInput,
    library::{self, Book, Format, Progress, State},
    motion::{self, Arrive, along, tip, within},
    panel::Panel,
    pdf::{Opened, PdfEngine},
    pixels,
    plugin_settings::Settings,
    plugins::{self, Plugin},
    read_epub::EpubReader,
    read_pdf::PdfReader,
    theme::{Mode, Theme, Tint, mix},
    tabs::Tab,
    timeline::Nav,
    welcome::{self, Welcome},
};
use anyhow::{Result, anyhow};
use gpui::{
    AnimationExt, AnyElement, Context, Div, ElementId, Entity, FocusHandle, FontWeight, KeyDownEvent, ListAlignment,
    ListState, RenderImage, Rgba, SharedString, Stateful, Subscription, Window,
    WindowControlArea, div, prelude::*, px, relative,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const COVER_WIDTH: u32 = 400;
/// Decoded covers kept in memory (roughly 1 MB each).
const COVERS_KEPT: usize = 220;
/// Saved covers decoded at once. They take under a millisecond.
const COVER_LOOKS: usize = 8;
/// Covers waiting their turn. Any more have scrolled past.
const COVERS_WAITING: usize = 60;
/// Don't pull a huge file off Drive just to decorate a shelf.
pub const COVER_MAX_BYTES: u64 = 80 << 20;

pub enum CoverState {
    Queued,
    Ready(Arc<RenderImage>, u64),
    None,
}

pub struct Fetch {
    pub done: Arc<AtomicU64>,
    pub cancel: Arc<AtomicBool>,
    pub started: Instant,
}

pub enum Screen {
    Library,
    /// A tab from last time, not loaded until you look at it.
    Asleep,
    Fetching(Fetch),
    Failed(SharedString),
    Pdf(PdfReader),
    Epub(EpubReader),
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
    bar_now: Option<(Rgba, Rgba)>,
    bar_was: Option<((Rgba, Rgba), Instant)>,
    pub hovered: Option<usize>,
    /// The letter under the pointer on the A to Z rail.
    pub rail_hover: Option<usize>,
    pub cursor: Option<usize>,
    pub grid: ListState,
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

/// "Design/Type" is in "Design", which is in nothing.
pub fn parent(folder: &str) -> Option<String> {
    folder.rsplit_once('/').map(|(up, _)| up.to_string())
}

impl Flyleaf {
    pub fn new(
        root: Option<PathBuf>,
        open: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut state: State = library::load("state.json").unwrap_or_default();
        if root.is_some() {
            state.root = root;
        }
        if state.font_size < 14. {
            state.font_size = 20.;
        }
        if state.theme.is_empty() {
            // Start in whatever light Windows is already using.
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
            cx.on_app_quit(|this, _| {
                this.remember_place();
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
            names: library::load("names.json").unwrap_or_default(),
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
            hovered: None,
            rail_hover: None,
            cursor: None,
            grid: ListState::new(0, ListAlignment::Top, px(600.)),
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
            settings: HashMap::new(),
            shelf_g: false,
            engine: PdfEngine::start(),
            focus,
            welcome: None,
            first: Vec::new(),
            open_on_start: open,
            _subs: subs,
        };
        if this.state.root.is_none() {
            this.welcome = Some(Welcome::new(cx));
        }
        // Last known shelf first, so the window is never empty while Drive wakes up.
        if let Some((root, books)) = library::load::<(PathBuf, Vec<Book>)>("shelf.json")
            && Some(&root) == this.state.root.as_ref()
        {
            this.set_books(books, cx);
        }
        this.rescan(cx);
        match control::listen() {
            Ok(calls) => cx.spawn_in(window, async move |this, cx| control::run(this, calls, cx).await).detach(),
            // Reading works without it.
            Err(e) => eprintln!("agents can't connect: {e:#}"),
        }
        this
    }

    // ---- shelf ----

    /// Look again because someone asked, so say what came of it.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        self.look_again(true, cx);
    }

    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        self.look_again(false, cx);
    }

    fn say(&mut self, what: String, cx: &mut Context<Self>) {
        const LONG: Duration = Duration::from_secs(4);
        self.said = Some((what.into(), Instant::now()));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LONG).await;
            this.update(cx, |this, cx| {
                if this.said.as_ref().is_some_and(|s| s.1.elapsed() >= LONG) {
                    this.said = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn look_again(&mut self, asked: bool, cx: &mut Context<Self>) {
        let Some(root) = self.state.root.clone() else { return };
        let at = root.clone();
        let scan = cx.background_executor().spawn(async move { library::scan(&at) });
        cx.spawn(async move |this, cx| {
            let found = scan.await;
            this.update(cx, |this, cx| {
                match found {
                    Ok(books) => {
                        this.notice = None;
                        if !this.books.is_empty() {
                            let had: HashSet<&Path> = this.books.iter().map(|b| b.path.as_path()).collect();
                            let new = books.iter().filter(|b| !had.contains(b.path.as_path())).count();
                            let gone = (had.len() + new).saturating_sub(books.len());
                            if let Some(news) = news(new, gone, asked) {
                                this.say(news, cx);
                            }
                        }
                        if let Err(e) = library::save("shelf.json", &(root, &books)) {
                            eprintln!("saving shelf: {e:#}");
                        }
                        this.set_books(books, cx);
                    }
                    Err(_) => {
                        this.notice = Some(
                            format!("Can't reach {}. Is Google Drive running?", root.display()).into(),
                        )
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn learn(&mut self, key: &str, names: Option<epub::Names>) {
        let Some(names) = names else { return };
        if self.names.get(key) != Some(&names) {
            self.names.insert(key.to_string(), names);
            if let Err(e) = library::save("names.json", &self.names) {
                eprintln!("saving names: {e:#}");
            }
        }
    }

    pub fn set_books(&mut self, mut books: Vec<Book>, cx: &mut Context<Self>) {
        // Read again each time, so refreshing the shelf picks up changes.
        let shelves: library::Shelves = library::load("shelves.json").unwrap_or_default();
        let root = self.state.root.clone().unwrap_or_default();
        for b in &mut books {
            b.folder = shelves.folder(&root, &b.path);
            if let Some((title, author)) = self.names.get(&b.key()) {
                b.title = title.clone();
                b.author = author.clone().or(b.author.take());
            }
        }
        library::sort(&mut books);
        self.folders = library::folders(&books);
        // The folder on show may have gone since the last look.
        while let Some(f) = self.folder.take() {
            if self.folders.iter().any(|x| x.0 == f) {
                self.folder = Some(f);
                break;
            }
            self.folder = parent(&f);
        }
        self.first = if self.state.progress.is_empty() { welcome::first_books(&books) } else { Vec::new() };
        self.books = books;
        self.refilter(cx);
        self.resolve_gallery();
        if self.restoring && !self.books.is_empty() {
            self.restoring = false;
            self.restore_tabs(self.open_on_start.is_none(), cx);
        }
        if let Some(want) = self.open_on_start.take() {
            let low = want.to_lowercase();
            let found = self
                .books
                .iter()
                .find(|b| b.path == Path::new(&want) || b.title.to_lowercase().contains(&low))
                .cloned();
            match found {
                Some(book) => self.open(book, cx),
                None => self.open_on_start = Some(want),
            }
        }
    }

    /// Show a folder, unfolding the sidebar down to it.
    pub fn show_folder(&mut self, folder: Option<String>, cx: &mut Context<Self>) {
        let mut up = folder.as_deref().and_then(parent);
        let mut changed = false;
        while let Some(f) = up {
            up = parent(&f);
            changed |= self.state.open_folders.insert(f);
        }
        if changed {
            self.save_state();
        }
        self.folder = folder;
        self.refilter(cx);
    }

    pub fn fold(&mut self, folder: &str, open: bool, cx: &mut Context<Self>) {
        let changed = if open {
            self.unfolded = Some((folder.to_string(), Instant::now()));
            self.state.open_folders.insert(folder.to_string())
        } else {
            self.state.open_folders.remove(folder)
        };
        if changed {
            self.save_state();
            cx.notify();
        }
    }

    pub fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).text().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        self.shown = (0..self.books.len())
            .filter(|&i| {
                let b = &self.books[i];
                if self.folder.as_ref().is_some_and(|f| !b.is_in(f))
                    || self.format.is_some_and(|f| f != b.format)
                {
                    return false;
                }
                b.matches(&words)
            })
            .collect();
        self.cursor = None;
        self.hovered = None;
        self.grid_shape = (0, 0);
        cx.notify();
    }

    pub fn searching(&self, cx: &gpui::App) -> bool {
        !self.search.read(cx).text().is_empty()
    }

    // ---- covers ----

    /// Called while drawing, so only books you can actually see are ever fetched.
    pub fn cover_for(&mut self, book: &Book, cx: &mut Context<Self>) -> Option<Arc<RenderImage>> {
        self.tick += 1;
        let key = book.key();
        match self.covers.get_mut(&key) {
            Some(CoverState::Ready(image, used)) => {
                *used = self.tick;
                Some(image.clone())
            }
            Some(_) => None,
            None => {
                self.covers.insert(key, CoverState::Queued);
                self.cover_queue.push(book.clone());
                // Whatever scrolled past long ago can ask again if it comes back.
                forget_oldest(&mut self.cover_queue, &mut self.covers);
                cx.defer_in_view();
                None
            }
        }
    }

    /// The drawn cover, with the real one fading in over it when it turns up.
    pub fn book_cover(&mut self, book: &Book, w: f32, cx: &mut Context<Self>) -> Div {
        let real = self.cover_for(book, cx);
        let key = book.key();
        let fresh = real.is_some() && self.fresh.get(&key).is_some_and(|at| within(*at, motion::ART));
        let top = crate::cover::cover(book, w, real);
        if !fresh || cx.reduce_motion() {
            return top;
        }
        let under = crate::cover::cover(book, w, None);
        let fade = |ms| gpui::Animation::new(Duration::from_millis(ms)).with_easing(motion::ease);
        div()
            .relative()
            .w(px(w))
            .h(px(w * 1.5))
            // Leaves later than the real one comes, so the shelf never shows through.
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .child(under)
                    .with_animation(SharedString::from(format!("{key}-under")), fade(motion::ART), |d, p| d.opacity(1. - p * p)),
            )
            .child(div().absolute().bottom_0().left_0().child(top).arrive(SharedString::from(key), motion::ART))
    }

    /// Newest request first in both queues: that's what's on screen now.
    pub fn pump_covers(&mut self, cx: &mut Context<Self>) {
        while self.cover_looking < COVER_LOOKS
            && let Some(book) = self.cover_queue.pop()
        {
            self.cover_looking += 1;
            let key = book.key();
            let look = cx.background_executor().spawn(async move { saved_cover(&key) });
            cx.spawn(async move |this, cx| {
                let saved = look.await;
                this.update(cx, |this, cx| {
                    this.cover_looking -= 1;
                    match saved {
                        Some(image) => this.cover_done(&book.key(), Ok((Some(image), None)), cx),
                        None => {
                            this.fetch_queue.push(book);
                            forget_oldest(&mut this.fetch_queue, &mut this.covers);
                            this.pump_covers(cx);
                        }
                    }
                })
                .ok();
            })
            .detach();
        }
        while self.cover_fetching < fetch::AT_ONCE
            && let Some(book) = self.fetch_queue.pop()
        {
            self.cover_fetching += 1;
            let engine = self.engine.clone();
            let key = book.key();
            let size = if book.size > COVER_MAX_BYTES { 0 } else { book.size };
            let job = self.fetchers.run(size, move || fetch_cover(&book, &engine));
            cx.spawn(async move |this, cx| {
                let result = job.recv().await.unwrap_or_else(|_| Err(anyhow!("this book broke the cover maker")));
                this.update(cx, |this, cx| {
                    this.cover_fetching -= 1;
                    this.cover_done(&key, result, cx);
                })
                .ok();
            })
            .detach();
        }
    }

    fn cover_done(&mut self, key: &str, result: Result<Art>, cx: &mut Context<Self>) {
        let state = match result {
            Ok((image, names)) => {
                self.learn(key, names);
                self.fresh.retain(|_, at| within(*at, motion::ART));
                self.fresh.insert(key.to_string(), Instant::now());
                image.map_or(CoverState::None, |i| CoverState::Ready(i, self.tick))
            }
            Err(e) => {
                eprintln!("cover: {e:#}");
                CoverState::None
            }
        };
        self.covers.insert(key.to_string(), state);
        self.trim_covers(cx);
        self.pump_covers(cx);
        cx.notify();
    }

    fn trim_covers(&mut self, cx: &mut Context<Self>) {
        let mut ready: Vec<(u64, String)> = self
            .covers
            .iter()
            .filter_map(|(k, s)| match s {
                CoverState::Ready(_, used) => Some((*used, k.clone())),
                _ => None,
            })
            .collect();
        if ready.len() <= COVERS_KEPT {
            return;
        }
        ready.sort();
        for (_, key) in ready.into_iter().take(20) {
            if let Some(CoverState::Ready(image, _)) = self.covers.remove(&key) {
                cx.drop_image(image, None);
            }
        }
    }

    // ---- opening and closing ----

    pub fn open(&mut self, book: Book, cx: &mut Context<Self>) {
        self.open_at(book, None, cx);
    }

    /// Open at a page or block, or where you left off.
    pub fn open_at(&mut self, book: Book, start: Option<usize>, cx: &mut Context<Self>) {
        let key = book.key();
        if let Some(i) = self.tabs.iter().position(|t| t.book.key() == key) {
            if matches!(self.tabs[i].screen, Screen::Asleep) {
                self.tabs[i].start = start;
                self.show_tab(i, cx);
            } else {
                self.show_tab(i, cx);
                if let Some(at) = start.filter(|_| matches!(self.screen, Screen::Pdf(_) | Screen::Epub(_))) {
                    self.jump(at);
                }
            }
            cx.notify();
            return;
        }
        let id = self.next_tab;
        self.next_tab += 1;
        // Next to the tab you came from, like a browser.
        let at = self.active.map_or(self.tabs.len(), |i| i + 1);
        self.park(cx);
        self.tabs.insert(at, Tab { id, book, screen: Screen::Asleep, nav: Nav::default(), start });
        self.show_tab(at, cx);
    }

    /// Read the active tab's file in.
    pub fn load(&mut self, start: Option<usize>, cx: &mut Context<Self>) {
        let (Some(i), Some(book)) = (self.active, self.book.clone()) else { return };
        let tab = self.tabs[i].id;
        let fetch = Fetch {
            done: Arc::default(),
            cancel: Arc::default(),
            started: Instant::now(),
        };
        let (done, cancel) = (fetch.done.clone(), fetch.cancel.clone());
        let ticket = fetch.cancel.clone();
        self.screen = Screen::Fetching(fetch);
        cx.notify();

        // Keep the byte count moving while the file comes down.
        let watching = ticket.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(80)).await;
                let live = this.update(cx, |this, cx| {
                    let live = matches!(this.screen_of(tab), Some(Screen::Fetching(f)) if Arc::ptr_eq(&f.cancel, &watching));
                    if live {
                        cx.notify();
                    }
                    live
                });
                if !matches!(live, Ok(true)) {
                    break;
                }
            }
        })
        .detach();

        let engine = self.engine.clone();
        let format = book.format;
        let path = book.path.clone();
        let key = book.key();
        let job = cx.background_executor().spawn(async move {
            let bytes = read_file(&path, &done, &cancel)?;
            if bytes.is_empty() {
                return Err(anyhow!("The file is empty, so the upload to Drive probably never finished."));
            }
            Ok(match format {
                Format::Pdf => Loaded::Pdf(engine.open(tab, bytes).await?),
                Format::Epub => Loaded::Epub(EpubBook::read(bytes)?),
            })
        });
        cx.spawn(async move |this, cx| {
            let loaded = job.await;
            this.update(cx, |this, cx| {
                // Cancelled, or its tab was closed meanwhile.
                if !matches!(this.screen_of(tab), Some(Screen::Fetching(f)) if Arc::ptr_eq(&f.cancel, &ticket)) {
                    this.engine.close(tab);
                    return;
                }
                let mut progress = this.state.progress.get(&key).cloned().unwrap_or_default();
                progress.opened_at =
                    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let left_off = progress.item;
                let at = start.unwrap_or(left_off);
                let mut learned = None;
                let screen = match loaded {
                    Ok(Loaded::Pdf(pdf)) if !pdf.sizes.is_empty() => {
                        progress.total = pdf.sizes.len();
                        Screen::Pdf(PdfReader::new(pdf, at, progress.view))
                    }
                    Ok(Loaded::Epub(e)) if !e.blocks.is_empty() => {
                        progress.total = e.blocks.len();
                        learned = e.names.clone();
                        Screen::Epub(EpubReader::new(e, at))
                    }
                    Ok(_) => Screen::Failed("There's nothing inside it to show.".into()),
                    Err(e) => Screen::Failed(format!("{e:#}").into()),
                };
                // A book that wouldn't open today keeps the place it had.
                if !matches!(screen, Screen::Failed(_)) {
                    this.state.progress.insert(key.clone(), progress);
                }
                let jumped = at != left_off && left_off > 0;
                this.arrive(tab, screen, jumped.then_some(left_off), learned.as_ref().map(|n| n.0.clone()));
                this.learn(&key, learned);
                this.save_state();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn remember_place(&mut self) {
        let Some(book) = &self.book else { return };
        let (item, quote) = match &self.screen {
            Screen::Pdf(r) => (r.current(), None),
            Screen::Epub(r) => (r.current(), r.quote()),
            _ => return,
        };
        let view = if let Screen::Pdf(r) = &self.screen { Some(r.view) } else { None };
        if let Some(p) = self.state.progress.get_mut(&book.key()) {
            p.item = item;
            p.quote = quote;
            p.view = view.unwrap_or_default();
        }
        self.save_state();
    }

    pub fn save_state(&mut self) {
        if !self.restoring {
            self.state.tabs = self.tabs.iter().map(|t| t.book.key()).collect();
            if let Some(b) = &self.book {
                self.state.last_tab = Some(b.key());
            }
        }
        if let Err(e) = library::save("state.json", &self.state) {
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

    // ---- keys ----

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        let typing = gpui::Focusable::focus_handle(self.search.read(cx), cx).is_focused(window);
        if k.key == "f11" {
            window.toggle_fullscreen();
            return;
        }
        if m.alt || m.platform {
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
        let handled = match &self.screen {
            Screen::Library if self.welcome.is_some() => self.welcome_key(&k.key, window, cx),
            Screen::Library => self.library_key(&k.key, m.control, m.shift, typing, window, cx),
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

    // ---- frame ----

    fn title_bar(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let (bg, ink) = match &self.screen {
            Screen::Library | Screen::Asleep => (t.sunk, t.ink),
            Screen::Pdf(_) => (t.desk2, t.desk_ink),
            Screen::Epub(_) => (t.bg, t.ink2),
            Screen::Fetching(_) | Screen::Failed(_) => {
                let tint = self.field(self.letter());
                (tint.ground, tint.ink)
            }
        };
        // Each book colours the bar, so changing books blends rather than blinks.
        if self.bar_now.is_some_and(|c| c != (bg, ink)) && self.was_theme.is_none() && !cx.reduce_motion() {
            self.bar_was = self.bar_now.map(|c| (c, Instant::now()));
        }
        self.bar_now = Some((bg, ink));
        let (bg, ink) = match self.bar_was {
            Some((was, at)) if within(at, motion::LIGHT) => {
                window.request_animation_frame();
                let k = along(at, motion::LIGHT);
                (mix(was.0, bg, k), mix(was.1, ink, k))
            }
            _ => (bg, ink),
        };
        let hover = Rgba { a: 0.12, ..ink };
        let button = |id: &'static str, icon: &'static str, area: WindowControlArea, hover: Rgba| {
            div()
                .id(id)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(10.))
                .font_family("Segoe Fluent Icons")
                .occlude()
                .window_control_area(area)
                .hover(move |s| s.bg(hover))
                .child(icon)
        };
        let shelf = matches!(self.screen, Screen::Library);
        let home = div()
            .id("home")
            .flex_none()
            .h(px(32.))
            .ml(px(6.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .occlude()
            .text_size(px(15.))
            .font_weight(FontWeight::BOLD)
            .child("flyleaf")
            // The same word everywhere, so the tabs beside it never shift. In a book it's the way back.
            .when(!shelf, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(Rgba { a: 0.2, ..hover }))
                    .tooltip(tip("Back to the library", "Esc", t))
                    .on_click(cx.listener(|this, _, window, cx| this.to_library(window, cx)))
            });
        let tabs = self.tab_strip(ink, cx);
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(40.))
            .w_full()
            .bg(bg)
            .text_color(ink)
            .child(home)
            .when(shelf && self.welcome.is_none() && self.tabs.is_empty() && !self.state.name.is_empty(), |d| {
                d.child(div().max_w(px(420.)).truncate().text_color(t.ink2).child(format!("{}\u{2019}s library", self.state.name)))
            })
            .child(tabs)
            .child(div().flex_1().min_w(px(48.)).h_full().window_control_area(WindowControlArea::Drag))
            .child(button("min", "\u{E921}", WindowControlArea::Min, hover))
            .child(button(
                "max",
                if window.is_maximized() { "\u{E923}" } else { "\u{E922}" },
                WindowControlArea::Max,
                hover,
            ))
            .child(button("close", "\u{E8BB}", WindowControlArea::Close, gpui::rgb(0xC42B1C)))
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

    /// Fetching and failure share a room: the book, on its own colour.
    fn waiting(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(book) = self.book.clone() else { return div().into_any_element() };
        let tint = self.field(book.letter());
        let real = self.cover_for(&book, cx);
        let button = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .mt(px(24.))
                .px_4()
                .h(px(36.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .bg(tint.ink)
                .text_color(tint.ground)
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|s| s.opacity(0.88))
                .active(|s| s.opacity(0.72))
                .child(label)
        };
        let body = match &self.screen {
            Screen::Fetching(f) => {
                // Cached files open almost at once; don't flash a loading screen at people.
                if f.started.elapsed() < Duration::from_millis(150) {
                    return div().size_full().bg(tint.ground).into_any_element();
                }
                let done = f.done.load(Relaxed);
                let share = done as f32 / book.size.max(1) as f32;
                let mb = |b: u64| b as f64 / 1_048_576.;
                let slow = f.started.elapsed() > Duration::from_secs(4);
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .child(heading(if share >= 1. { "Opening" } else { "Fetching from Drive" }))
                    .child(div().mt_3().child(format!("{:.1} of {:.1} MB", mb(done), mb(book.size))))
                    .child(
                        div()
                            .mt_4()
                            .w(px(320.))
                            .h(px(4.))
                            .rounded(px(2.))
                            .bg(Rgba { a: 0.22, ..tint.ink })
                            .child(div().h_full().rounded(px(2.)).bg(tint.ink).w(relative(share.min(1.)))),
                    )
                    .child(div().mt_4().max_w(px(360.)).child(if slow {
                        "Drive is being slow today. Still going."
                    } else {
                        "After this it opens straight away."
                    }))
                    .child(button("cancel", "Cancel").on_click(cx.listener(|this, _, w, cx| this.close_active(w, cx))))
            }
            Screen::Failed(why) => div()
                .flex()
                .flex_col()
                .items_start()
                .child(heading("This one won't open"))
                .child(div().mt_3().max_w(px(420.)).child(why.clone()))
                .child(button("leave", "Close").on_click(cx.listener(|this, _, w, cx| this.close_active(w, cx)))),
            _ => div(),
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(56.))
            .bg(tint.ground)
            .text_color(tint.ink)
            .text_size(px(16.))
            .line_height(px(25.))
            .child(
                crate::cover::cover(&book, 220., real)
                    .shadow(self.theme.cover_shadow())
                    .border_1()
                    .border_color(Rgba { a: 0.32, ..tint.ink }),
            )
            .child(body)
            .into_any_element()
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
            panels.extend(self.plugins_view(window, cx));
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

pub fn heading(text: &'static str) -> Div {
    div().text_size(px(32.)).line_height(px(36.)).font_weight(FontWeight::BOLD).child(text)
}

/// How many books came and went, if that's worth saying.
fn news(new: usize, gone: usize, asked: bool) -> Option<String> {
    use crate::shelf::count;
    match (new, gone) {
        (0, 0) => asked.then(|| "Nothing new. The shelf is up to date.".into()),
        (n, 0) => Some(format!("{} new on the shelf", count(n))),
        (0, g) => Some(format!("{} no longer in the folder", count(g))),
        (n, g) => Some(format!("{} new on the shelf, {} gone", count(n), crate::shelf::commas(g))),
    }
}

pub fn icon_button(id: impl Into<ElementId>, icon: impl Into<SharedString>, ink: Rgba, hover: Rgba) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(32.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .text_color(ink)
        .text_size(px(14.))
        .font_family("Segoe Fluent Icons")
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(|s| s.opacity(0.6))
        .child(icon.into())
}

/// Covers asked for while drawing are started once that frame is done.
trait DeferPump {
    fn defer_in_view(&mut self);
}
impl DeferPump for Context<'_, Flyleaf> {
    fn defer_in_view(&mut self) {
        let this = self.weak_entity();
        self.defer(move |cx| {
            this.update(cx, |this, cx| this.pump_covers(cx)).ok();
        });
    }
}

enum Loaded {
    Pdf(Opened),
    Epub(EpubBook),
}

fn read_file(path: &Path, done: &AtomicU64, cancel: &AtomicBool) -> Result<Vec<u8>> {
    let mut file = fs::File::open(path).map_err(|e| anyhow!("Couldn't reach the file. {e}"))?;
    let mut bytes = Vec::with_capacity(file.metadata().map_or(0, |m| m.len() as usize));
    let mut chunk = vec![0; 256 << 10];
    loop {
        if cancel.load(Relaxed) {
            return Err(anyhow!("cancelled"));
        }
        let n = file.read(&mut chunk)?;
        if n == 0 {
            return Ok(bytes);
        }
        bytes.extend_from_slice(&chunk[..n]);
        done.store(bytes.len() as u64, Relaxed);
    }
}

type Art = (Option<Arc<RenderImage>>, Option<epub::Names>);

/// Whatever scrolled past long ago can ask again if it comes back.
fn forget_oldest(queue: &mut Vec<Book>, covers: &mut HashMap<String, CoverState>) {
    let extra = queue.len().saturating_sub(COVERS_WAITING);
    for old in queue.drain(..extra) {
        covers.remove(&old.key());
    }
}

fn cover_file(key: &str) -> PathBuf {
    library::data_dir().join("covers").join(format!("{key}.jpg"))
}

fn saved_cover(key: &str) -> Option<Arc<RenderImage>> {
    let image = image::load_from_memory(&fs::read(cover_file(key)).ok()?).ok()?;
    pixels::to_render(pixels::from_image(image))
}

/// Read the whole book for its cover, and keep a copy. Runs on a fetch thread, so it may block.
fn fetch_cover(book: &Book, engine: &PdfEngine) -> Result<Art> {
    if book.size > COVER_MAX_BYTES {
        return Ok((None, None));
    }
    let mut names = None;
    let bytes = fs::read(&book.path)?;
    let bitmap = match book.format {
        Format::Pdf => engine.cover(bytes, COVER_WIDTH)?,
        Format::Epub => {
            let (art, found) = epub::cover(bytes)?;
            names = found;
            let Some(bytes) = art else { return Ok((None, names)) };
            let image = image::load_from_memory(&bytes)?;
            pixels::from_image(image.thumbnail(COVER_WIDTH, COVER_WIDTH * 2))
        }
    };
    let file = cover_file(&book.key());
    fs::create_dir_all(file.parent().unwrap())?;
    let rgb: Vec<u8> = bitmap.bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
    if let Some(jpg) = image::RgbImage::from_raw(bitmap.width, bitmap.height, rgb) {
        jpg.save(file)?;
    }
    Ok((pixels::to_render(bitmap), names))
}
