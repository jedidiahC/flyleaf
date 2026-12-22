//! State, loading and the window frame. Screens live in shelf.rs, read_pdf.rs and read_epub.rs.
use crate::{
    epub::{self, EpubBook},
    input::TextInput,
    library::{self, Book, Format, Progress, State},
    pdf::PdfEngine,
    pixels,
    read_epub::EpubReader,
    read_pdf::PdfReader,
    theme::{Mode, Theme, Tint, bar},
};
use anyhow::{Result, anyhow};
use gpui::{
    AnyElement, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, ListAlignment,
    ListState, PathPromptOptions, RenderImage, Rgba, SharedString, Stateful, Subscription, Window,
    WindowControlArea, div, prelude::*, px, relative,
};
use std::{
    collections::HashMap,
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
/// Drive copes well with a few reads at once, badly with fifty.
const COVER_JOBS: usize = 4;
/// Don't pull a huge file off Drive just to decorate a shelf.
const COVER_MAX_BYTES: u64 = 80 << 20;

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
    Fetching(Fetch),
    Failed(SharedString),
    Pdf(PdfReader),
    Epub(EpubReader),
}

pub struct Folio {
    pub books: Vec<Book>,
    pub shown: Vec<usize>,
    pub folders: Vec<(String, usize)>,
    /// `None` is every book; `Some("")` is loose files.
    pub folder: Option<String>,
    pub format: Option<Format>,
    pub search: Entity<TextInput>,
    pub state: State,
    pub theme: Theme,
    pub screen: Screen,
    pub book: Option<Book>,
    pub covers: HashMap<String, CoverState>,
    /// Titles learned from inside EPUBs, applied the next time the shelf is sorted.
    names: HashMap<String, epub::Names>,
    cover_queue: Vec<Book>,
    cover_running: usize,
    tick: u64,
    pub notice: Option<SharedString>,
    pub hovered: Option<usize>,
    pub cursor: Option<usize>,
    pub grid: ListState,
    pub grid_shape: (usize, usize),
    pub engine: PdfEngine,
    pub focus: FocusHandle,
    open_on_start: Option<String>,
    _subs: Vec<Subscription>,
}

impl Folio {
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
        let theme = Theme::of(Mode::from_name(&state.theme));
        let search = cx.new(|cx| TextInput::new("Search", cx));
        let subs = vec![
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
            names: library::load("names.json").unwrap_or_default(),
            cover_queue: Vec::new(),
            cover_running: 0,
            tick: 0,
            notice: None,
            hovered: None,
            cursor: None,
            grid: ListState::new(0, ListAlignment::Top, px(600.)),
            grid_shape: (0, 0),
            engine: PdfEngine::start(),
            focus,
            open_on_start: open,
            _subs: subs,
        };
        // Last known shelf first, so the window is never empty while Drive wakes up.
        if let Some((root, books)) = library::load::<(PathBuf, Vec<Book>)>("shelf.json")
            && Some(&root) == this.state.root.as_ref()
        {
            this.set_books(books, cx);
        }
        this.rescan(cx);
        this
    }

    // ---- shelf ----

    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.state.root.clone() else { return };
        let at = root.clone();
        let scan = cx.background_executor().spawn(async move { library::scan(&at) });
        cx.spawn(async move |this, cx| {
            let found = scan.await;
            this.update(cx, |this, cx| {
                match found {
                    Ok(books) => {
                        this.notice = None;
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

    fn set_books(&mut self, mut books: Vec<Book>, cx: &mut Context<Self>) {
        for b in &mut books {
            if let Some((title, author)) = self.names.get(&b.key()) {
                b.title = title.clone();
                b.author = author.clone().or(b.author.take());
            }
        }
        library::sort(&mut books);
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for b in &books {
            *counts.entry(&b.folder).or_default() += 1;
        }
        let mut folders: Vec<_> = counts.into_iter().map(|(f, n)| (f.to_string(), n)).collect();
        // Biggest first, loose files last.
        folders.sort_by(|a, b| {
            (a.0.is_empty(), std::cmp::Reverse(a.1), &a.0).cmp(&(b.0.is_empty(), std::cmp::Reverse(b.1), &b.0))
        });
        self.folders = folders;
        self.books = books;
        self.refilter(cx);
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

    pub fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).text().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        self.shown = (0..self.books.len())
            .filter(|&i| {
                let b = &self.books[i];
                if self.folder.as_ref().is_some_and(|f| *f != b.folder)
                    || self.format.is_some_and(|f| f != b.format)
                {
                    return false;
                }
                if words.is_empty() {
                    return true;
                }
                let name = b.path.file_name().unwrap_or_default().to_string_lossy();
                let hay = format!("{} {} {name}", b.title, b.author.as_deref().unwrap_or("")).to_lowercase();
                words.iter().all(|w| hay.contains(w))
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
                while self.cover_queue.len() > 60 {
                    let old = self.cover_queue.remove(0);
                    self.covers.remove(&old.key());
                }
                cx.defer_in_view();
                None
            }
        }
    }

    pub fn pump_covers(&mut self, cx: &mut Context<Self>) {
        while self.cover_running < COVER_JOBS {
            // Newest request first: that's what's on screen now.
            let Some(book) = self.cover_queue.pop() else { return };
            self.cover_running += 1;
            let engine = self.engine.clone();
            let key = book.key();
            let job = cx.background_executor().spawn(async move { load_cover(&book, &engine).await });
            cx.spawn(async move |this, cx| {
                let result = job.await;
                this.update(cx, |this, cx| {
                    this.cover_running -= 1;
                    let state = match result {
                        Ok((image, names)) => {
                            this.learn(&key, names);
                            image.map_or(CoverState::None, |i| CoverState::Ready(i, this.tick))
                        }
                        Err(e) => {
                            eprintln!("cover: {e:#}");
                            CoverState::None
                        }
                    };
                    this.covers.insert(key, state);
                    this.trim_covers(cx);
                    this.pump_covers(cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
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
        self.leave(cx);
        let fetch = Fetch {
            done: Arc::default(),
            cancel: Arc::default(),
            started: Instant::now(),
        };
        let (done, cancel) = (fetch.done.clone(), fetch.cancel.clone());
        let ticket = fetch.cancel.clone();
        self.screen = Screen::Fetching(fetch);
        self.book = Some(book.clone());
        cx.notify();

        // Keep the byte count moving while the file comes down.
        let watching = ticket.clone();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(80)).await;
                let live = this.update(cx, |this, cx| {
                    let live = matches!(&this.screen, Screen::Fetching(f) if Arc::ptr_eq(&f.cancel, &watching));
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
        let job = cx.background_executor().spawn(async move {
            let bytes = read_file(&path, &done, &cancel)?;
            if bytes.is_empty() {
                return Err(anyhow!("The file is empty, so the upload to Drive probably never finished."));
            }
            Ok(match format {
                Format::Pdf => Loaded::Pdf(engine.open(bytes).await?),
                Format::Epub => Loaded::Epub(EpubBook::read(bytes)?),
            })
        });
        cx.spawn(async move |this, cx| {
            let loaded = job.await;
            this.update(cx, |this, cx| {
                // Cancelled, or another book was opened meanwhile.
                if !matches!(&this.screen, Screen::Fetching(f) if Arc::ptr_eq(&f.cancel, &ticket)) {
                    return;
                }
                let progress = this.state.progress.entry(book.key()).or_default();
                progress.opened_at =
                    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let at = progress.item;
                let mut learned = None;
                this.screen = match loaded {
                    Ok(Loaded::Pdf(sizes)) if !sizes.is_empty() => {
                        progress.total = sizes.len();
                        Screen::Pdf(PdfReader::new(sizes, at))
                    }
                    Ok(Loaded::Epub(e)) if !e.blocks.is_empty() => {
                        progress.total = e.blocks.len();
                        learned = e.names.clone();
                        Screen::Epub(EpubReader::new(e, at))
                    }
                    Ok(_) => Screen::Failed("There's nothing inside it to show.".into()),
                    Err(e) => Screen::Failed(format!("{e:#}").into()),
                };
                if let (Some(names), Some(b)) = (&learned, &mut this.book) {
                    b.title = names.0.clone();
                }
                this.learn(&book.key(), learned);
                if matches!(this.screen, Screen::Failed(_)) {
                    this.state.progress.remove(&book.key());
                }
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
        if let Some(p) = self.state.progress.get_mut(&book.key()) {
            p.item = item;
            p.quote = quote;
        }
        self.save_state();
    }

    /// Put the current book down: save the place, free its memory.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.remember_place();
        match std::mem::replace(&mut self.screen, Screen::Library) {
            Screen::Pdf(r) => {
                r.release(cx);
                self.engine.close();
            }
            Screen::Epub(r) => r.release(cx),
            Screen::Fetching(f) => f.cancel.store(true, Relaxed),
            _ => {}
        }
        self.book = None;
    }

    pub fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn save_state(&self) {
        if let Err(e) = library::save("state.json", &self.state) {
            eprintln!("saving state: {e:#}");
        }
    }

    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.state.theme = mode.name().into();
        self.theme = Theme::of(mode);
        self.save_state();
        cx.notify();
    }

    pub fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        self.state.font_size = size.clamp(14., 32.);
        self.save_state();
        if let Screen::Epub(r) = &self.screen {
            r.list.remeasure();
        }
        cx.notify();
    }

    pub fn choose_folder(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Use this folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            this.update(cx, |this, cx| {
                this.state.root = paths.into_iter().next();
                this.save_state();
                this.set_books(Vec::new(), cx);
                this.rescan(cx);
            })
            .ok();
        })
        .detach();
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
        let handled = match &self.screen {
            Screen::Library => self.library_key(&k.key, m.control, typing, window, cx),
            _ if k.key == "escape" => {
                self.back(window, cx);
                true
            }
            _ if k.key == "d" && !m.control => {
                self.set_mode(self.theme.mode.next(), cx);
                true
            }
            Screen::Pdf(_) => self.pdf_key(&k.key, m.shift, window, cx),
            Screen::Epub(_) => self.epub_key(&k.key, m.shift, window, cx),
            _ => false,
        };
        if handled {
            cx.stop_propagation();
            cx.notify();
        }
    }

    // ---- frame ----

    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let (bg, ink) = match &self.screen {
            Screen::Library => (t.sunk, t.ink),
            Screen::Pdf(_) => (t.desk2, t.desk_ink),
            Screen::Epub(_) => (t.bg, t.ink2),
            Screen::Fetching(_) | Screen::Failed(_) => {
                let tint = Tint::field(self.letter(), t.mode);
                (tint.ground, tint.ink)
            }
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
        let label = match (&self.screen, &self.book) {
            (Screen::Library, _) | (_, None) => "folio".to_string(),
            (_, Some(b)) => b.title.clone(),
        };
        let in_library = matches!(self.screen, Screen::Library);
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(40.))
            .w_full()
            .bg(bg)
            .text_color(ink)
            .when(!in_library, |d| {
                d.child(
                    icon_button("back", "\u{E72B}", ink, hover)
                        .ml_1()
                        .on_click(cx.listener(|this, _, window, cx| this.back(window, cx))),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .pl(px(if in_library { 16. } else { 8. }))
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        div()
                            .truncate()
                            .text_size(px(if in_library { 15. } else { 13. }))
                            .font_weight(if in_library { FontWeight::BOLD } else { FontWeight::MEDIUM })
                            .child(label),
                    ),
            )
            .child(button("min", "\u{E921}", WindowControlArea::Min, hover))
            .child(button(
                "max",
                if window.is_maximized() { "\u{E923}" } else { "\u{E922}" },
                WindowControlArea::Max,
                hover,
            ))
            .child(button("close", "\u{E8BB}", WindowControlArea::Close, gpui::rgb(0xC42B1C)))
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
        let tint = Tint::field(book.letter(), self.theme.mode);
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
                    .child(button("cancel", "Cancel").on_click(cx.listener(|this, _, w, cx| this.back(w, cx))))
            }
            Screen::Failed(why) => div()
                .flex()
                .flex_col()
                .items_start()
                .child(heading("This one won't open"))
                .child(div().mt_3().max_w(px(420.)).child(why.clone()))
                .child(button("leave", "Back to the shelf").on_click(cx.listener(|this, _, w, cx| this.back(w, cx)))),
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

    pub fn bar(&self) -> Rgba {
        bar(self.letter(), self.theme.mode)
    }
}

impl Render for Folio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let bar = self.title_bar(window, cx);
        let body = match self.screen {
            Screen::Library => self.shelf(window, cx),
            Screen::Fetching(_) | Screen::Failed(_) => self.waiting(cx),
            Screen::Pdf(_) => self.pdf_view(window, cx),
            Screen::Epub(_) => self.epub_view(window, cx),
        };
        div()
            .id("folio")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg)
            .text_color(t.ink)
            .font_family("Schibsted Grotesk")
            .text_size(px(14.))
            .line_height(px(20.))
            .child(bar)
            .child(div().flex_1().min_h_0().w_full().child(body))
    }
}

pub fn heading(text: &'static str) -> Div {
    div().text_size(px(32.)).line_height(px(36.)).font_weight(FontWeight::BOLD).child(text)
}

pub fn icon_button(id: &'static str, icon: &'static str, ink: Rgba, hover: Rgba) -> Stateful<Div> {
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
        .child(icon)
}

/// Covers asked for while drawing are started once that frame is done.
trait DeferPump {
    fn defer_in_view(&mut self);
}
impl DeferPump for Context<'_, Folio> {
    fn defer_in_view(&mut self) {
        let this = self.weak_entity();
        self.defer(move |cx| {
            this.update(cx, |this, cx| this.pump_covers(cx)).ok();
        });
    }
}

enum Loaded {
    Pdf(Vec<(f32, f32)>),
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

async fn load_cover(book: &Book, engine: &PdfEngine) -> Result<Art> {
    let dir = library::data_dir().join("covers");
    let cached = dir.join(format!("{}.jpg", book.key()));
    if let Ok(bytes) = fs::read(&cached)
        && let Ok(image) = image::load_from_memory(&bytes)
    {
        return Ok((pixels::to_render(pixels::from_image(image)), None));
    }
    if book.size > COVER_MAX_BYTES {
        return Ok((None, None));
    }
    let mut names = None;
    let bytes = fs::read(&book.path)?;
    let bitmap = match book.format {
        Format::Pdf => engine.cover(bytes, COVER_WIDTH).await?,
        Format::Epub => {
            let (art, found) = epub::cover(bytes)?;
            names = found;
            let Some(bytes) = art else { return Ok((None, names)) };
            let image = image::load_from_memory(&bytes)?;
            pixels::from_image(image.thumbnail(COVER_WIDTH, COVER_WIDTH * 2))
        }
    };
    fs::create_dir_all(&dir)?;
    let rgb: Vec<u8> = bitmap.bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
    if let Some(jpg) = image::RgbImage::from_raw(bitmap.width, bitmap.height, rgb) {
        jpg.save(&cached)?;
    }
    Ok((pixels::to_render(bitmap), names))
}
