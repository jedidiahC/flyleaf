//! Opening a book, and what you see while it comes down or when it won't.
use crate::{
    app::{Flyleaf, Screen, tabs::Tab},
    books::{epub::EpubBook, library::{Book, Format}, pdf::Opened},
    reader::{epub::EpubReader, pdf::PdfReader, timeline::Nav},
    ui::widgets::heading,
};
use anyhow::{Result, anyhow};
use gpui::{AnyElement, Context, FontWeight, Rgba, div, prelude::*, px, relative};
use std::{
    fs, io::Read, path::Path, sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct Fetch {
    pub done: Arc<AtomicU64>,
    pub cancel: Arc<AtomicBool>,
    pub started: Instant,
}

enum Loaded {
    Pdf(Opened),
    Epub(EpubBook),
}

impl Flyleaf {
    pub fn open(&mut self, book: Book, cx: &mut Context<Self>) {
        self.open_at(book, None, cx);
    }

    /// Open a file from anywhere. One that isn't on the shelf gets a tab, and stays off the shelf.
    /// If it won't do, the shelf says why.
    pub fn open_file(&mut self, path: &Path, cx: &mut Context<Self>) -> Result<()> {
        let done = self.try_file(path, cx);
        if let Err(e) = &done {
            self.park(cx);
            self.say(format!("{e:#}"), cx);
        }
        done
    }

    fn try_file(&mut self, path: &Path, cx: &mut Context<Self>) -> Result<()> {
        let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
        let shelved = self.books.iter().find(|b| b.path == path).cloned();
        let book = shelved.or_else(|| Book::from_file(path)).ok_or_else(|| {
            anyhow!(if path.is_file() { format!("{name} isn\u{2019}t a PDF or EPUB") } else { format!("{name} isn\u{2019}t there") })
        })?;
        self.open(book, cx);
        Ok(())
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

    /// Fetching and failure share a room: the book, on its own colour.
    pub fn waiting(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
                crate::ui::cover::cover(&book, 220., real)
                    .shadow(self.theme.cover_shadow())
                    .border_1()
                    .border_color(Rgba { a: 0.32, ..tint.ink }),
            )
            .child(body)
            .into_any_element()
    }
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
