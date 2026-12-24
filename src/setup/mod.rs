//! Putting flyleaf on a PC, and taking it off again. The installer is flyleaf itself with the rest of what
//! it needs on its end, so it looks like flyleaf because it is. It opens on the same endpaper as the first
//! run, and the tiles take their colours as the files go in.
//!
//! `payload` is what setup carries, `files` puts it in place, and `platform::install` tells Windows.
mod files;
mod payload;

use crate::{
    app::frame,
    store,
    ui::{
        endpaper::{Endpaper, tile_count},
        icons,
        motion::ease,
        page::{actions, body, leaf, passage, primary, quiet, small},
        theme::{Mode, Theme},
        widgets::{heading, logomark, switch},
    },
};
use anyhow::{Context as _, Result};
use door::Door;
use gpui::{
    App, Bounds, ClickEvent, Context, Div, FocusHandle, FontWeight, KeyDownEvent, SharedString, Window, WindowBounds,
    WindowOptions, canvas, div, prelude::*, px, size,
};
use payload::Payload;
use platform::{Reader, install::Install};
use serde_json::json;
use std::{
    fs::File,
    thread::sleep,
    time::{Duration, Instant},
};

const VERSION: &str = env!("CARGO_PKG_VERSION");
/// It's quicker than this really; this is how long it takes to watch.
const WORKING: f32 = 1.8;
const SIZE: (f32, f32) = (920., 620.);
const PAPER: f32 = 440.;

fn has(arg: &str) -> bool {
    std::env::args_os().skip(1).any(|a| a == arg)
}

/// Is this setup, or flyleaf being asked to leave, rather than flyleaf?
pub fn wanted() -> bool {
    has("--uninstall") || Payload::find().is_some()
}

pub fn run() {
    // Standing in the folder would keep it from being removed.
    let _ = std::env::set_current_dir(std::env::temp_dir());
    let Some(install) = Install::here() else { return eprintln!("Windows didn't say where programs go") };
    let job = if has("--uninstall") { Job::Remove { forget: false } } else { Job::Install };
    if has("--quiet") {
        if let Err(e) = job.run(&install, |_, _| {}) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    gpui_platform::application().run(move |cx: &mut App| {
        crate::prepare(cx);
        let bounds = Bounds::centered(None, size(px(SIZE.0), px(SIZE.1)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            is_resizable: false,
            ..crate::window_options()
        };
        cx.open_window(options, move |window, cx| cx.new(|cx| Setup::new(install, job, window, cx)))
            .detach_and_log_err(cx);
        cx.activate(true);
    });
}

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Install,
    Remove {
        /// Everything flyleaf remembers goes too.
        forget: bool,
    },
}

impl Job {
    fn run(self, install: &Install, mut say: impl FnMut(&'static str, f32)) -> Result<()> {
        close_flyleaf();
        match self {
            Job::Install => {
                let payload = Payload::find().context("There\u{2019}s nothing in this installer")?;
                let bytes = files::put(&payload, &install.dir, |name, at| say(about(name), at * 0.9))?;
                say("A place in Start", 0.95);
                install.register(VERSION, bytes).context("Windows wouldn\u{2019}t add flyleaf to its list of apps")
            }
            Job::Remove { forget } => {
                let left = files::take_away(&install.dir, |name, at| say(about(name), at))?;
                install.unregister();
                if forget {
                    let _ = std::fs::remove_dir_all(store::data_dir());
                }
                if let Some(left) = left {
                    platform::install::delete_later(&left)?;
                }
                Ok(())
            }
        }
    }
}

/// Ask the flyleaf that's open to keep your place and close, and wait for it to finish.
fn close_flyleaf() {
    if let Some(door) = Door::find() {
        let _ = door.ask(door::QUIT, &json!({}), Duration::from_secs(5));
    }
    let since = Instant::now();
    while since.elapsed() < Duration::from_secs(5)
        && File::open(store::data_dir().join(crate::RUNNING)).is_ok_and(|lock| lock.try_lock().is_err())
    {
        sleep(Duration::from_millis(50));
    }
}

/// What a file is, to someone who only wants to read.
fn about(name: &str) -> &'static str {
    match name.split(['/', '\\']).next().unwrap_or_default() {
        "flyleaf.exe" => "flyleaf itself",
        "pdfium.dll" => "PDFium, which draws the pages of a PDF",
        "flyleaf-mcp.exe" => "The way in for assistants",
        "flyleaf-obsidian.exe" | "plugins" => "Plugins",
        "LICENSE" | "licenses" => "Thanks to everyone it\u{2019}s built on",
        _ => "Odds and ends",
    }
}

#[derive(Clone, PartialEq)]
enum Page {
    /// Nothing has happened yet.
    Ask,
    Working,
    Done,
    Failed(SharedString),
}

enum News {
    Next(&'static str, f32),
    Finished(Result<()>),
}

struct Setup {
    job: Job,
    page: Page,
    /// What was here before, if anything.
    was: Option<String>,
    theme: Theme,
    clock: Instant,
    last_tick: f32,
    /// When this page came into view.
    turned: f32,
    news: Option<async_channel::Receiver<News>>,
    /// Each thing that's gone in or out, and how far along that was.
    steps: Vec<(f32, &'static str)>,
    finished: Option<Result<()>>,
    /// How far along it looks, which trails the real thing.
    shown: f32,
    paper: Endpaper,
    readers: Vec<Reader>,
    focus: FocusHandle,
}

impl Setup {
    fn new(install: Install, job: Job, window: &mut Window, cx: &mut Context<Self>) -> Self {
        use gpui::WindowAppearance::{Dark, VibrantDark};
        let dark = matches!(window.appearance(), Dark | VibrantDark);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let me = cx.weak_entity();
        // Halfway through isn't a place to stop.
        window.on_window_should_close(cx, move |_, cx| {
            me.read_with(cx, |this, _| this.page != Page::Working).unwrap_or(true)
        });
        let mut paper = Endpaper::default();
        if job != Job::Install {
            // Long since filled in.
            paper.light(tile_count(PAPER, SIZE.1), -10., |k| k % 26);
            paper.sorted = Some((-10., (0..26).collect()));
        }
        Self {
            job,
            page: Page::Ask,
            was: install.version(),
            theme: Theme::of(if dark { Mode::Night } else { Mode::Day }),
            clock: Instant::now(),
            last_tick: 0.,
            turned: 0.,
            news: None,
            steps: Vec::new(),
            finished: None,
            shown: 0.,
            paper,
            readers: Vec::new(),
            focus,
        }
    }

    fn now(&self) -> f32 {
        self.clock.elapsed().as_secs_f32()
    }

    fn turn(&mut self, page: Page) {
        self.page = page;
        self.turned = self.now();
    }

    fn begin(&mut self, cx: &mut Context<Self>) {
        let (tx, rx) = async_channel::unbounded();
        let job = self.job;
        cx.background_executor()
            .spawn(async move {
                let done = Install::here().context("Windows didn\u{2019}t say where programs go").and_then(|install| {
                    job.run(&install, |what, at| {
                        let _ = tx.try_send(News::Next(what, at));
                    })
                });
                let _ = tx.try_send(News::Finished(done));
            })
            .detach();
        self.news = Some(rx);
        self.steps.clear();
        self.finished = None;
        self.shown = 0.;
        if job == Job::Install {
            self.paper = Endpaper::default();
        } else {
            self.paper.cleared.clear();
        }
        self.last_tick = self.now();
        self.turn(Page::Working);
        cx.notify();
    }

    /// Move the count and the tiles along. True while there's more to come.
    fn tick(&mut self, still: bool, cx: &mut Context<Self>) -> bool {
        let now = self.now();
        let dt = (now - self.last_tick).min(0.1);
        self.last_tick = now;
        if self.page == Page::Working {
            while let Some(Ok(news)) = self.news.as_ref().map(|rx| rx.try_recv()) {
                match news {
                    News::Next(what, at) => self.steps.push((at, what)),
                    News::Finished(done) => self.finished = Some(done),
                }
            }
            let real = match &self.finished {
                Some(_) => 1.,
                None => self.steps.last().map_or(0., |s| s.0),
            };
            self.shown = if still { real } else { (self.shown + dt / WORKING).min(real) };
            let tiles = (tile_count(PAPER, SIZE.1 - frame::BAR) as f32 * self.shown) as usize;
            match self.job {
                Job::Install => self.paper.light(tiles, now, |k| k * 11 % 26),
                Job::Remove { .. } => self.paper.clear(tiles, now),
            }
            match &self.finished {
                // No reason to finish counting something that didn't work.
                Some(Err(e)) => {
                    let mut why = format!("{e:#}");
                    if !why.ends_with('.') {
                        why.push('.');
                    }
                    self.paper = Endpaper::default();
                    self.turn(Page::Failed(why.into()));
                }
                Some(Ok(())) if self.shown >= 1. => {
                    if self.job == Job::Install {
                        self.paper.sorted = Some((now + 0.2, (0..26).collect()));
                        self.watch_readers(cx);
                    }
                    self.turn(Page::Done);
                }
                _ => {}
            }
        }
        self.page == Page::Working || !still && (self.paper.moving(now) || now < self.turned + 0.3)
    }

    /// Keep up with the choice being made in Settings.
    fn watch_readers(&mut self, cx: &mut Context<Self>) {
        self.readers = platform::install::who_opens();
        cx.spawn(async move |this, cx| {
            loop {
                let readers = cx.background_executor().spawn(async { platform::install::who_opens() }).await;
                let on = this.update(cx, |this, cx| {
                    if this.readers != readers {
                        this.readers = readers;
                        cx.notify();
                    }
                });
                if on.is_err() {
                    break;
                }
                cx.background_executor().timer(Duration::from_millis(700)).await;
            }
        })
        .detach();
    }

    fn all_ours(&self) -> bool {
        self.readers.iter().all(|r| r.ours)
    }

    fn open_flyleaf(&mut self, window: &mut Window) {
        if let Some(install) = Install::here()
            && let Err(e) = platform::start_app(&install.exe())
        {
            eprintln!("starting flyleaf: {e}");
        }
        window.remove_window();
    }

    /// The button on this page.
    fn go_on(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match (&self.page, self.job) {
            (Page::Ask | Page::Failed(_), _) => self.begin(cx),
            (Page::Working, _) => {}
            (Page::Done, Job::Install) if self.all_ours() => self.open_flyleaf(window),
            (Page::Done, Job::Install) => platform::choose_reader(),
            (Page::Done, _) => window.remove_window(),
        }
    }

    fn on_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match e.keystroke.key.as_str() {
            "enter" => self.go_on(window, cx),
            "escape" if self.page != Page::Working => window.remove_window(),
            _ => {}
        }
    }

    // ---- drawing ----

    fn next(&self, label: &'static str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        primary("next", label, self.theme)
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.go_on(window, cx)))
    }

    fn leave(&self, label: &'static str) -> impl IntoElement + use<> {
        quiet("leave", label, self.theme).on_click(|_, window, _| window.remove_window())
    }

    fn ask_page(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        if let Job::Remove { forget } = self.job {
            return leaf()
                .child(heading("Remove flyleaf?"))
                .child(body(t).mt(px(12.)).child("Your books stay exactly where they are."))
                .child(
                    div()
                        .id("forget")
                        .mt(px(24.))
                        .mx(px(-12.))
                        .p(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|s| s.bg(t.hover))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().font_weight(FontWeight::SEMIBOLD).child("Forget my library too"))
                                .child(
                                    div()
                                        .text_size(px(13.))
                                        .text_color(t.ink2)
                                        .child("Places, marks, galleries, settings, plugins."),
                                ),
                        )
                        .child(switch(forget, t))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.job = Job::Remove { forget: !forget };
                            cx.notify();
                        })),
                )
                .child(actions(false).child(self.next("Remove flyleaf", cx)).child(self.leave("Keep it")));
        }
        let (words, button) = match self.was.as_deref() {
            None => ("A quiet place to read PDFs and EPUBs.".to_string(), "Install"),
            Some(VERSION) => ("This version is already here. Installing it again puts back anything missing.".into(), "Install again"),
            Some(was) => (format!("You have {was}. This brings you to {VERSION}."), "Update"),
        };
        let note = if self.was.is_some() {
            "If flyleaf is open, it closes and keeps your place.".to_string()
        } else {
            format!("Version {VERSION}. Just for you, so no administrator needed.")
        };
        leaf()
            .child(
                div()
                    .font_family("Literata")
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(56.))
                    .line_height(px(60.))
                    .child("flyleaf"),
            )
            .child(passage(t).mt(px(12.)).child(words))
            .child(actions(false).child(self.next(button, cx)))
            .child(small(t).child(note))
    }

    fn working_page(&self) -> Div {
        let t = self.theme;
        let installing = self.job == Job::Install;
        let share = (self.shown * 100.).round() as u32;
        let step = self.steps.iter().rev().find(|s| s.0 <= self.shown).map_or("", |s| s.1);
        leaf()
            .child(
                div()
                    .text_size(px(88.))
                    .line_height(px(88.))
                    .font_weight(FontWeight::BOLD)
                    .child(if installing { share } else { 100 - share }.to_string()),
            )
            .child(body(t).mt(px(8.)).child(if installing { "per cent in place" } else { "per cent left" }))
            .child(
                div()
                    .mt(px(20.))
                    .h(px(24.))
                    .truncate()
                    .font_family("Literata")
                    .text_size(px(16.))
                    .line_height(px(24.))
                    .text_color(t.ink2)
                    .child(step),
            )
    }

    fn done_page(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        if let Job::Remove { forget } = self.job {
            return leaf()
                .child(heading("flyleaf is gone"))
                .child(body(t).mt(px(12.)).child(if forget {
                    "Your books are where you left them."
                } else {
                    "Your books are where you left them. Your places in them are kept, in case you come back."
                }))
                .child(actions(false).child(self.next("Close", cx)));
        }
        let rows = self.readers.iter().map(|r| {
            let app = if r.ours { "flyleaf" } else { r.app.as_deref().unwrap_or("Nothing yet") };
            div()
                .h(px(44.))
                .flex()
                .items_center()
                .gap(px(8.))
                .border_b_1()
                .border_color(t.line)
                .child(div().flex_1().child(r.kind))
                .when(r.ours, |d| d.child(div().font_family(icons::FONT).text_size(px(12.)).child(icons::TICK)))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(if r.ours { t.ink } else { t.ink3 })
                        .when(r.ours, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(app.to_string()),
                )
        });
        let ours = self.all_ours();
        let (title, words) = if ours {
            ("Ready to read", "Double-click a book anywhere on this PC and it opens here.")
        } else {
            ("Open your books here?", "Windows leaves that choice to you. In Settings, pick flyleaf for each kind of book.")
        };
        leaf()
            .child(heading(title))
            .child(body(t).mt(px(12.)).child(words))
            .child(div().mt(px(24.)).border_t_1().border_color(t.line).children(rows))
            .child(
                actions(false).child(self.next(if ours { "Open flyleaf" } else { "Choose in Settings" }, cx)).when(!ours, |d| {
                    d.child(
                        quiet("open", "Open flyleaf", t)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, _| this.open_flyleaf(window))),
                    )
                }),
            )
    }

    fn failed_page(&self, why: SharedString, cx: &mut Context<Self>) -> Div {
        let title = if self.job == Job::Install { "It didn\u{2019}t go in" } else { "It won\u{2019}t come off" };
        leaf()
            .child(heading(title))
            .child(body(self.theme).mt(px(12.)).child(why))
            .child(actions(false).child(self.next("Try again", cx)).child(self.leave("Close")))
    }
}

impl Render for Setup {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let still = cx.reduce_motion();
        if self.tick(still, cx) {
            window.request_animation_frame();
        }
        let now = self.now();
        let seen = if still { 1. } else { ease((now - self.turned) / 0.25) };
        let (page, folio) = match self.page.clone() {
            Page::Ask => (self.ask_page(cx), "i"),
            Page::Working => (self.working_page(), "ii"),
            Page::Failed(why) => (self.failed_page(why, cx), "ii"),
            Page::Done => (self.done_page(cx), "iii"),
        };
        let paper = self.paper.clone();
        let endpaper = canvas(|_, _, _| (), move |b, _, window, _| paper.paint(b, now, still, t, window)).size_full();
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(frame::BAR))
            .w_full()
            .bg(t.sunk)
            .child(div().ml(px(16.)).child(logomark(t.ink, 1.)))
            .child(frame::handle().flex_1().h_full())
            .children(frame::buttons(window, t.ink));
        div()
            .id("setup")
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
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .child(
                        div()
                            .flex_none()
                            .w(px(PAPER))
                            .h_full()
                            .border_r_1()
                            .border_color(gpui::rgba(0x00000029))
                            .child(endpaper),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .px(px(56.))
                            .flex()
                            .flex_col()
                            .justify_center()
                            .opacity(seen)
                            .child(page)
                            .child(
                                div()
                                    .absolute()
                                    .bottom(px(24.))
                                    .right(px(32.))
                                    .font_family("Literata")
                                    .italic()
                                    .text_size(px(15.))
                                    .text_color(t.ink3)
                                    .child(folio),
                            ),
                    ),
            )
    }
}
