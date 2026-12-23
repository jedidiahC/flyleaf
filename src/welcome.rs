//! The first run. A flyleaf is the blank page at the front of a book, where people write their name,
//! so that's what you get: endpaper on the left, four quiet pages on the right.
use crate::{
    app::{COVER_MAX_BYTES, Flyleaf},
    cover::hash,
    endpaper::{Endpaper, tile_count},
    input::TextInput,
    library::{self, Book, Format},
    motion::ease,
    shelf::{commas, count},
    system,
    theme::{Mode, Theme},
};
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, ExternalPaths, Focusable, FontWeight, PathPromptOptions,
    SharedString, Stateful, Window, canvas, div, prelude::*, px,
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant},
};

/// The scan itself is over in a blink; this is how long the count takes, so you can see it happen.
const COUNTING: f32 = 1.8;
/// How long folder suggestions get to turn up. Later ones would shove the page about.
const LOOKING: Duration = Duration::from_millis(900);
const LEAVING: f32 = 0.7;
/// Fewer books than this and a folder isn't worth suggesting.
const WORTH_IT: usize = 5;

#[derive(Clone, Copy, PartialEq)]
enum Leaf {
    Start,
    Read,
    Empty,
    Gone,
    Light,
    Name,
}

struct Found {
    path: PathBuf,
    place: &'static str,
    books: usize,
}

pub struct Welcome {
    leaf: Leaf,
    clock: Instant,
    last_tick: f32,
    /// When this leaf came into view.
    turned: f32,
    /// Folders on this PC that look like libraries. `None` while still looking.
    found: Option<Vec<Found>>,
    cursor: Option<usize>,
    folder: Option<PathBuf>,
    incoming: Option<async_channel::Receiver<Vec<Book>>>,
    /// Books read so far: title, letter, and the top folder they're in.
    arrived: Vec<(String, usize, String)>,
    done: bool,
    /// Books counted on screen, which trails the real thing.
    shown: f32,
    tops: HashMap<String, usize>,
    paper: Endpaper,
    name: Entity<TextInput>,
    leaving: Option<f32>,
}

impl Welcome {
    pub fn new(cx: &mut Context<Flyleaf>) -> Self {
        let looking = cx.background_executor().spawn(async { look_around() });
        cx.spawn(async move |this, cx| {
            let found = looking.await;
            this.update(cx, |this, cx| {
                if let Some(w) = &mut this.welcome {
                    w.found = Some(found);
                    w.turned = w.now();
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        Self {
            leaf: Leaf::Start,
            clock: Instant::now(),
            last_tick: 0.,
            turned: 0.,
            found: None,
            cursor: None,
            folder: None,
            incoming: None,
            arrived: Vec::new(),
            done: false,
            shown: 0.,
            tops: HashMap::new(),
            paper: Endpaper::default(),
            name: cx.new(|cx| TextInput::new("Your name", cx).centred()),
            leaving: None,
        }
    }

    fn now(&self) -> f32 {
        self.clock.elapsed().as_secs_f32()
    }

    fn turn(&mut self, leaf: Leaf) {
        self.leaf = leaf;
        self.turned = self.now();
        self.cursor = None;
    }

    fn forget_books(&mut self) {
        self.incoming = None;
        self.arrived.clear();
        self.done = false;
        self.shown = 0.;
        self.tops.clear();
        self.paper = Endpaper::default();
    }

    /// Everything read and counted.
    fn settled(&self) -> bool {
        self.done && self.shown as usize == self.arrived.len()
    }

    /// Move the count and the tiles along. True while there's more to come.
    fn tick(&mut self, tiles: usize, still: bool) -> bool {
        let now = self.now();
        let dt = (now - self.last_tick).min(0.1);
        self.last_tick = now;
        if let Some(rx) = &self.incoming {
            while let Ok(books) = rx.try_recv() {
                self.arrived.extend(books.into_iter().map(|b| {
                    let top = b.folder.split('/').next().unwrap_or_default().to_string();
                    let letter = b.letter();
                    (b.title, letter, top)
                }));
            }
        }
        let total = self.arrived.len();
        let before = self.shown as usize;
        let step = if still { total as f32 } else { total as f32 / COUNTING * dt };
        self.shown = (self.shown + step).min(total as f32);
        let shown = self.shown as usize;
        for (_, _, top) in &self.arrived[before..shown] {
            *self.tops.entry(top.clone()).or_default() += 1;
        }
        if shown > 0 {
            // Until the last folder is read nobody knows how many are coming, so leave room for more.
            let share = if self.done { self.shown / total as f32 } else { self.shown / (self.shown + 300.) };
            let seen = &self.arrived[..shown];
            self.paper.light((tiles as f32 * share) as usize, now, |k| seen[k * 7919 % shown].1);
        }
        if self.settled() && total > 0 && self.paper.sorted.is_none() {
            let mut letters: Vec<usize> = self.arrived.iter().map(|b| b.1).collect();
            letters.sort_unstable();
            self.paper.sorted = Some((now + 0.45, letters));
        }
        let counting = self.incoming.is_some() && !self.settled();
        !still && (counting || self.paper.moving(now) || now < self.turned + 0.3 || self.leaving.is_some())
            || still && counting
    }
}

impl Flyleaf {
    /// Read a folder's books, showing them as they turn up.
    fn read_shelves(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let Some(w) = &mut self.welcome else { return };
        w.forget_books();
        w.turn(Leaf::Read);
        w.folder = Some(path.clone());
        let (tx, rx) = async_channel::unbounded();
        w.incoming = Some(rx);
        let shelves: library::Shelves = library::load("shelves.json").unwrap_or_default();
        let root = path.clone();
        let scan = cx.background_executor().spawn(async move {
            library::scan_with(&root, &|books| {
                let books = books.iter().cloned().map(|mut b| {
                    b.folder = shelves.folder(&root, &b.path);
                    b
                });
                // Nobody listening means they went back.
                tx.try_send(books.collect()).is_ok()
            })
        });
        cx.spawn(async move |this, cx| {
            let result = scan.await;
            this.update(cx, |this, cx| {
                match &mut this.welcome {
                    Some(w) if w.folder.as_ref() != Some(&path) => return,
                    None if this.state.root.as_ref() != Some(&path) => return,
                    Some(w) => match &result {
                        Ok(books) if books.is_empty() => {
                            w.incoming = None;
                            w.turn(Leaf::Empty);
                        }
                        Ok(_) => w.done = true,
                        // Asked twice and hung up on the first; the second will answer.
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => return,
                        Err(_) => {
                            w.incoming = None;
                            w.turn(Leaf::Gone);
                        }
                    },
                    None => {}
                }
                match result {
                    Ok(books) if !books.is_empty() => {
                        this.state.root = Some(path.clone());
                        this.save_state();
                        if let Err(e) = library::save("shelf.json", &(path, &books)) {
                            eprintln!("saving shelf: {e:#}");
                        }
                        this.set_books(books, cx);
                        // Have the first screen of covers ready by the time you get there.
                        let first: Vec<Book> =
                            this.first.iter().chain(this.books.iter().take(24)).rev().cloned().collect();
                        for b in &first {
                            this.cover_for(b, cx);
                        }
                    }
                    Err(_) if this.welcome.is_none() => this.rescan(cx),
                    _ => {}
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn pick_shelves(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Use this folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            this.update(cx, |this, cx| this.read_shelves(path, cx)).ok();
        })
        .detach();
    }

    fn turn_to(&mut self, leaf: Leaf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = &mut self.welcome else { return };
        if leaf == Leaf::Start {
            w.forget_books();
            w.folder = None;
        } else if leaf == Leaf::Light && self.state.root != w.folder {
            // Going on before the count is done, or with a folder that has nothing in it yet.
            self.state.root = w.folder.clone();
        }
        w.turn(leaf);
        let focus = if leaf == Leaf::Name { w.name.read(cx).focus_handle(cx) } else { self.focus.clone() };
        window.focus(&focus, cx);
        cx.notify();
    }

    fn open_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = &mut self.welcome else { return };
        let name: String = w.name.read(cx).text().trim().chars().take(40).collect();
        w.leaving = Some(w.now());
        self.state.name = name;
        self.save_state();
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The button on this leaf.
    fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = &self.welcome else { return };
        match w.leaf {
            Leaf::Start | Leaf::Empty => self.pick_shelves(cx),
            Leaf::Read => self.turn_to(Leaf::Light, window, cx),
            Leaf::Gone => {
                if let Some(path) = w.folder.clone() {
                    self.read_shelves(path, cx)
                }
            }
            Leaf::Light => self.turn_to(Leaf::Name, window, cx),
            Leaf::Name => self.open_library(window, cx),
        }
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(w) = &self.welcome else { return };
        let to = match w.leaf {
            Leaf::Name => Leaf::Light,
            Leaf::Light if self.books.is_empty() && w.done => Leaf::Start,
            Leaf::Light if w.incoming.is_some() => Leaf::Read,
            _ => Leaf::Start,
        };
        self.turn_to(to, window, cx);
    }

    pub fn welcome_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let mode = self.theme.mode;
        let Some(w) = &mut self.welcome else { return false };
        if w.leaving.is_some() {
            return false;
        }
        let offers = w.found.as_ref().map_or(0, |f| f.len());
        match key {
            "enter" => match (w.cursor, &w.found) {
                (Some(i), Some(found)) => {
                    let path = found[i].path.clone();
                    self.read_shelves(path, cx);
                }
                _ => self.go_on(window, cx),
            },
            "escape" if w.leaf != Leaf::Start => self.go_back(window, cx),
            "down" if w.leaf == Leaf::Start && offers > 0 => {
                w.cursor = Some(w.cursor.map_or(0, |c| (c + 1).min(offers - 1)));
            }
            // Up past the first is back to the button.
            "up" if w.leaf == Leaf::Start => w.cursor = w.cursor.and_then(|c| c.checked_sub(1)),
            "right" if w.leaf == Leaf::Light => self.set_mode(mode.next(), cx),
            "left" if w.leaf == Leaf::Light => self.set_mode(mode.next().next(), cx),
            _ => return false,
        }
        true
    }

    // ---- drawing ----

    pub fn welcome_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(mut w) = self.welcome.take() else { return div().into_any_element() };
        let t = self.theme;
        let still = cx.reduce_motion();
        let view = window.viewport_size();
        let (width, height) = (view.width.as_f32(), view.height.as_f32() - 40.);
        let half = (width * if width > 900. { 0.5 } else { 0.36 }).round();
        if w.tick(tile_count(half, height), still) {
            window.request_animation_frame();
        }
        let now = w.now();

        let paper = w.paper.clone();
        let endpaper = move |opacity: f32| {
            div().h_full().w(px(half)).opacity(opacity).child(
                canvas(|_, _, _| (), move |b, _, window, _| paper.paint(b, now, still, t, window)).size_full(),
            )
        };

        if let Some(from) = w.leaving {
            let p = if still { 1. } else { (now - from) / LEAVING };
            // `welcome` is out of the way, so this is the library itself.
            let library = self.shelf(window, cx);
            if p >= 1. {
                return library;
            }
            self.welcome = Some(w);
            // The endpaper closes down to the width of the sidebar and lets it through.
            let edge = half + (self.sidebar_width(window) - half) * ease(p);
            let fade = 1. - ease((p - 0.35) / 0.65);
            return div()
                .relative()
                .size_full()
                .child(library)
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(px(edge))
                        .overflow_hidden()
                        .child(endpaper(fade)),
                )
                .child(div().absolute().top_0().bottom_0().right_0().left(px(edge)).bg(t.bg).opacity(fade))
                .into_any_element();
        }

        let tight = height < 680.;
        let page = match w.leaf {
            Leaf::Start => self.start_leaf(&w, tight, cx),
            Leaf::Read => self.read_leaf(&w, cx),
            Leaf::Empty => self.empty_leaf(&w, cx),
            Leaf::Gone => self.gone_leaf(&w, cx),
            Leaf::Light => self.light_leaf(tight, cx),
            Leaf::Name => self.name_leaf(&w, cx),
        };
        // The first leaf waits for its suggestions, so nothing jumps when they come.
        let ready = w.leaf != Leaf::Start || w.found.is_some();
        let seen = if !ready { 0. } else if still { 1. } else { ease((now - w.turned) / 0.25) };
        let folio = match w.leaf {
            Leaf::Start => "i",
            Leaf::Read | Leaf::Empty | Leaf::Gone => "ii",
            Leaf::Light => "iii",
            Leaf::Name => "iv",
        };
        let back = w.leaf != Leaf::Start;
        let pad = ((width - half) * 0.11).clamp(40., 120.);
        self.welcome = Some(w);
        div()
            .id("welcome")
            .size_full()
            .flex()
            .bg(t.bg)
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(t.hover))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let Some(path) = paths.paths().first() else { return };
                let folder = if path.is_dir() { Some(path.as_path()) } else { path.parent() };
                if let Some(folder) = folder {
                    this.read_shelves(folder.to_path_buf(), cx);
                }
            }))
            .child(div().flex_none().h_full().border_r_1().border_color(gpui::rgba(0x00000029)).child(endpaper(1.)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(px(pad))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .opacity(seen)
                    .child(page)
                    .child(
                        div()
                            .absolute()
                            .bottom(px(28.))
                            .right(px(40.))
                            .font_family("Literata")
                            .italic()
                            .text_size(px(15.))
                            .text_color(t.ink3)
                            .child(folio),
                    )
                    .when(back, |d| {
                        d.child(
                            div()
                                .id("back")
                                .absolute()
                                .bottom(px(20.))
                                .left(px(28.))
                                .h(px(36.))
                                .px(px(12.))
                                .flex()
                                .items_center()
                                .rounded(px(6.))
                                .text_color(t.ink2)
                                .cursor_pointer()
                                .hover(|s| s.bg(t.hover).text_color(t.ink))
                                .child("Back")
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.go_back(window, cx))),
                        )
                    }),
            )
            .into_any_element()
    }

    fn start_leaf(&self, w: &Welcome, tight: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let found = w.found.as_deref().unwrap_or_default();
        let offers = found.iter().enumerate().map(|(i, f)| {
            let path = f.path.clone();
            div()
                .id(("offer", i))
                .mx(px(-12.))
                .px(px(12.))
                .h(px(if tight { 46. } else { 52. }))
                .flex()
                .items_center()
                .gap(px(12.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(w.cursor == Some(i), |d| d.bg(t.hover))
                .hover(|s| s.bg(t.hover))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().font_weight(FontWeight::SEMIBOLD).child(leaf_name(&f.path)))
                        .child(div().text_size(px(13.)).line_height(px(18.)).text_color(t.ink3).child(f.place)),
                )
                .child(div().flex_none().text_color(t.ink2).child(count(f.books)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.read_shelves(path.clone(), cx)))
        });
        let word = if tight { 44. } else { 56. };
        leaf()
            .child(
                div()
                    .font_family("Literata")
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(word))
                    .line_height(px(word + 4.))
                    .child("flyleaf"),
            )
            .child(
                div()
                    .mt(px(6.))
                    .font_family("Literata")
                    .italic()
                    .text_size(px(17.))
                    .line_height(px(28.))
                    .text_color(t.ink3)
                    .child("noun"),
            )
            .child(passage(t).mt(px(16.)).child(
                "The blank page at the front of a book, before anything has been written.",
            ))
            .when(!found.is_empty(), |d| {
                d.child(
                    div()
                        .mt(px(if tight { 20. } else { 40. }))
                        .mb(px(6.))
                        .text_size(px(13.))
                        .text_color(t.ink3)
                        .child("Found on this PC"),
                )
                .children(offers)
            })
            .child(actions(tight).child(self.next("Choose a folder", cx)).child(aside(t, "or drop one anywhere")))
            .child(small(t).child("Your files are only read. Nothing is moved, copied or changed."))
    }

    fn read_leaf(&self, w: &Welcome, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let settled = w.settled();
        let shown = w.shown as usize;
        let mut tops: Vec<_> = w.tops.iter().collect();
        tops.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let tops = tops.into_iter().take(3).map(|(name, n)| {
            let name = if name.is_empty() { "Not in a folder" } else { name };
            div()
                .h(px(36.))
                .flex()
                .items_center()
                .border_b_1()
                .border_color(t.line)
                .child(div().flex_1().min_w_0().truncate().child(name.to_string()))
                .child(div().flex_none().pl(px(12.)).text_size(px(13.)).text_color(t.ink3).child(commas(*n)))
        });
        let what = match (settled, shown) {
            (true, 1) => "book, on one shelf.",
            (true, _) => "books, on one shelf.",
            (false, 1) => "book so far",
            _ => "books so far",
        };
        let title = match shown {
            _ if settled => "Every colour is a letter. That\u{2019}s your library, A to Z.".to_string(),
            0 => String::new(),
            n => w.arrived[n - 1].0.clone(),
        };
        leaf()
            .child(
                div()
                    .text_size(px(88.))
                    .line_height(px(88.))
                    .font_weight(FontWeight::BOLD)
                    .child(commas(shown)),
            )
            .child(body(t).mt(px(8.)).child(what))
            .child(
                div()
                    .mt(px(20.))
                    .h(px(24.))
                    .truncate()
                    .font_family("Literata")
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .text_color(t.ink2)
                    .child(title),
            )
            // Always room for three, so the button holds still.
            .child(div().mt(px(24.)).h(px(109.)).border_t_1().border_color(t.line).children(tops))
            .child(
                actions(false)
                    .child(self.next("Continue", cx))
                    .when(!settled, |d| d.child(aside(t, "No need to wait."))),
            )
    }

    fn empty_leaf(&self, w: &Welcome, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let name = w.folder.as_deref().map(leaf_name).unwrap_or_default();
        leaf()
            .child(crate::app::heading("No books in there"))
            .child(body(t).mt(px(12.)).child(format!(
                "flyleaf looked through {name} and every folder inside it, and didn\u{2019}t find a PDF or EPUB."
            )))
            .child(actions(false).child(self.next("Choose another folder", cx)).child(
                quiet("anyway", "Use it anyway", t)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.turn_to(Leaf::Light, window, cx))),
            ))
            .child(small(t).child("Books you add later turn up by themselves."))
    }

    fn gone_leaf(&self, w: &Welcome, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let path = w.folder.clone().unwrap_or_default();
        let why = if on_drive(&path) {
            "It\u{2019}s on Google Drive, and Drive isn\u{2019}t answering. Start Drive, then try again.".to_string()
        } else {
            format!("Windows won\u{2019}t open {}. It may have moved, or its drive may be unplugged.", leaf_name(&path))
        };
        leaf()
            .child(crate::app::heading("That folder is out of reach"))
            .child(body(t).mt(px(12.)).child(why))
            .child(actions(false).child(self.next("Try again", cx)).child(
                quiet("other", "Choose another folder", t)
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.pick_shelves(cx))),
            ))
    }

    fn light_leaf(&self, tight: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let cards = Mode::ALL.iter().enumerate().map(|(i, &(mode, name))| {
            let on = mode == t.mode;
            let sheet = Theme::of(mode);
            div()
                .id(("light", i))
                .flex_1()
                .rounded(px(8.))
                .border_2()
                .border_color(if on { t.ink } else { t.line })
                .cursor_pointer()
                .child(
                    div()
                        .h(px(104.))
                        .px(px(16.))
                        .flex()
                        .items_center()
                        .rounded_t(px(6.))
                        .bg(sheet.bg)
                        .text_color(sheet.read)
                        .font_family("Literata")
                        .text_size(px(44.))
                        .line_height(px(60.))
                        .child("Aa"),
                )
                .child(
                    div()
                        .h(px(40.))
                        .px(px(14.))
                        .flex()
                        .items_center()
                        .text_color(if on { t.ink } else { t.ink2 })
                        .font_weight(if on { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                        .child(name),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_mode(mode, cx)))
        });
        leaf()
            .max_w(px(520.))
            .child(crate::app::heading("What light do you read in?"))
            .child(div().mt(px(if tight { 24. } else { 32. })).flex().gap(px(16.)).children(cards))
            .child(passage(t).mt(px(if tight { 20. } else { 32. })).child(
                "The lamp made a small room inside the larger one, and for an hour nothing outside it mattered.",
            ))
            .child(
                actions(tight).child(self.next("Continue", cx)).child(aside(t, "You can change it any time.")),
            )
    }

    fn name_leaf(&self, w: &Welcome, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let blank = w.name.read(cx).text().is_empty();
        let books = w.arrived.len();
        let begun = format!("Begun {}.", system::today());
        let line = if books == 0 { begun } else { format!("{}. {begun}", count(books)) };
        leaf()
            .child(
                // Two rules, like a bookplate.
                div().p(px(5.)).border_1().border_color(t.line).child(
                    div()
                        .px(px(36.))
                        .pt(px(36.))
                        .pb(px(30.))
                        .border_1()
                        .border_color(t.ink3)
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .font_family("Literata")
                                .italic()
                                .text_size(px(17.))
                                .line_height(px(24.))
                                .text_color(t.ink2)
                                .child("This library belongs to"),
                        )
                        .child(
                            div()
                                .mt(px(10.))
                                .w_full()
                                .py(px(6.))
                                .overflow_hidden()
                                .border_b_1()
                                .border_color(t.ink3)
                                .font_family("Literata")
                                .text_size(px(34.))
                                .line_height(px(48.))
                                .child(w.name.clone()),
                        )
                        .child(div().mt(px(18.)).text_size(px(13.)).text_color(t.ink3).child(line)),
                ),
            )
            .child(
                actions(false)
                    .child(self.next("Open the library", cx))
                    .when(blank, |d| d.child(aside(t, "Or leave it blank."))),
            )
    }

    fn next(&self, label: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        button("next", label)
            .bg(t.sel)
            .text_color(t.sel_ink)
            .hover(|s| s.opacity(0.88))
            .active(|s| s.opacity(0.72))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.go_on(window, cx)))
    }
}

fn leaf() -> Div {
    div().w_full().max_w(px(460.)).flex().flex_col()
}
fn passage(t: Theme) -> Div {
    div().font_family("Literata").text_size(px(20.)).line_height(px(33.)).text_color(t.read)
}
fn body(t: Theme) -> Div {
    div().text_size(px(16.)).line_height(px(25.)).text_color(t.ink2)
}
fn small(t: Theme) -> Div {
    div().mt(px(20.)).text_size(px(13.)).text_color(t.ink3)
}
fn aside(t: Theme, text: &'static str) -> Div {
    div().text_color(t.ink3).child(text)
}
fn actions(tight: bool) -> Div {
    div().mt(px(if tight { 20. } else { 32. })).flex().items_center().gap(px(12.))
}
fn button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .px_4()
        .h(px(36.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .child(label)
}
fn quiet(id: &'static str, label: &'static str, t: Theme) -> Stateful<Div> {
    button(id, label).border_1().border_color(t.ink).hover(move |s| s.bg(t.hover))
}

fn leaf_name(path: &Path) -> SharedString {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned()).into()
}

fn on_drive(path: &Path) -> bool {
    path.components().any(|c| matches!(c.as_os_str().to_str(), Some("My Drive" | "Shared drives")))
}

/// Three books to start with, each a different colour, and the same three until one is opened.
/// Small PDFs are mostly papers and slides, so they come last.
pub fn first_books(books: &[Book]) -> Vec<Book> {
    let slight = |b: &Book| b.format == Format::Pdf && b.size < 3 << 20;
    let mut picks: Vec<_> = books.iter().map(|b| (slight(b), b.size > COVER_MAX_BYTES, hash(&b.title), b)).collect();
    picks.sort_unstable_by_key(|p| (p.0, p.1, p.2));
    let mut out: Vec<Book> = Vec::new();
    for (.., b) in picks {
        if out.iter().all(|o| o.letter() != b.letter()) {
            out.push(b.clone());
        }
        if out.len() == 3 {
            break;
        }
    }
    out
}

// ---- finding libraries ----

/// Folders where books tend to live, counted. Gives up on anything slow.
fn look_around() -> Vec<Found> {
    let until = Instant::now() + LOOKING;
    let (tx, rx) = mpsc::channel();
    let try_one = move |path: PathBuf, place: &'static str, tx: mpsc::Sender<Found>| {
        std::thread::spawn(move || {
            if let Ok(books) = library::scan_with(&path, &|_| Instant::now() < until) {
                let _ = tx.send(Found { path, place, books: books.len() });
            }
        });
    };
    if let Some(home) = std::env::home_dir() {
        for (path, place) in [
            ("Books", "Your folder"),
            ("Calibre Library", "Your folder"),
            ("Documents", "This PC"),
            ("Documents/Books", "Documents"),
            ("Documents/Calibre Library", "Documents"),
            ("OneDrive/Documents", "OneDrive"),
            ("OneDrive/Books", "OneDrive"),
            ("Downloads", "This PC"),
        ] {
            try_one(home.join(path), place, tx.clone());
        }
    }
    if let Some(path) = calibre() {
        try_one(path, "Calibre", tx.clone());
    }
    // Drive picks its own letter. A dead network drive can hang, so each gets a thread.
    for letter in 'D'..='Z' {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for path in shelves_in(&PathBuf::from(format!("{letter}:\\My Drive")), until) {
                try_one(path, "Google Drive", tx.clone());
            }
        });
    }
    drop(tx);
    let mut found: Vec<Found> = Vec::new();
    while let Ok(f) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
        if f.books >= WORTH_IT {
            found.push(f);
        }
    }
    best(found)
}

/// The three biggest. A folder steps aside for a library inside it, and nothing is listed twice.
fn best(mut found: Vec<Found>) -> Vec<Found> {
    found.sort_by(|a, b| b.books.cmp(&a.books).then_with(|| a.path.cmp(&b.path)));
    found.dedup_by(|a, b| a.path == b.path);
    let paths: Vec<PathBuf> = found.iter().map(|f| f.path.clone()).collect();
    found.retain(|f| !paths.iter().any(|p| *p != f.path && p.starts_with(&f.path)));
    found.truncate(3);
    found
}

/// Where Calibre says its library is.
fn calibre() -> Option<PathBuf> {
    let file = PathBuf::from(std::env::var_os("APPDATA")?).join("calibre/global.py.json");
    let settings: serde_json::Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    Some(settings.get("library_path")?.as_str()?.into())
}

/// Folders up to three deep that are named like a library.
fn shelves_in(root: &Path, until: Instant) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut level = vec![root.to_path_buf()];
    for _ in 0..3 {
        let mut next = Vec::new();
        for dir in level {
            if Instant::now() > until {
                return found;
            }
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            for e in entries.flatten().filter(|e| e.file_type().is_ok_and(|k| k.is_dir())) {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if name.contains("library") || name.contains("books") {
                    found.push(e.path());
                } else if !name.starts_with('.') {
                    next.push(e.path());
                }
            }
        }
        level = next;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_dont_overlap() {
        let f = |path: &str, books| Found { path: path.into(), place: "", books };
        let out = best(vec![
            f("C:/Me/Documents", 90),
            f("C:/Me/Documents/Books", 80),
            f("C:/Me/Documents/Books", 80),
            f("G:/My Drive/Library", 1700),
            f("C:/Me/Downloads", 6),
            f("C:/Me/Old", 5),
        ]);
        let names: Vec<_> = out.iter().map(|f| f.path.to_str().unwrap()).collect();
        assert_eq!(names, ["G:/My Drive/Library", "C:/Me/Documents/Books", "C:/Me/Downloads"]);
    }
}
