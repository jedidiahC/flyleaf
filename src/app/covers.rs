//! Real covers: found on this computer or taken out of the book, a few at a time, for books on screen.
use crate::{
    app::Flyleaf,
    books::{epub, fetch, library::{Book, Format}, pdf::PdfEngine, pixels},
    store,
    ui::motion::{self, Arrive, within},
};
use anyhow::{Result, anyhow};
use gpui::{AnimationExt, Context, Div, RenderImage, SharedString, div, prelude::*, px};
use std::{collections::HashMap, fs, path::PathBuf, sync::Arc, time::{Duration, Instant}};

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

type Art = (Option<Arc<RenderImage>>, Option<epub::Names>);

impl Flyleaf {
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
        let top = crate::ui::cover::cover(book, w, real);
        if !fresh || cx.reduce_motion() {
            return top;
        }
        let under = crate::ui::cover::cover(book, w, None);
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

/// Whatever scrolled past long ago can ask again if it comes back.
fn forget_oldest(queue: &mut Vec<Book>, covers: &mut HashMap<String, CoverState>) {
    let extra = queue.len().saturating_sub(COVERS_WAITING);
    for old in queue.drain(..extra) {
        covers.remove(&old.key());
    }
}

fn cover_file(key: &str) -> PathBuf {
    store::data_dir().join("covers").join(format!("{key}.jpg"))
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
    let rgb: Vec<u8> = bitmap.bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
    if let Some(jpg) = image::RgbImage::from_raw(bitmap.width, bitmap.height, rgb) {
        jpg.save(file)?;
    }
    Ok((pixels::to_render(bitmap), names))
}
