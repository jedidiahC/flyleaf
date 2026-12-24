//! The EPUB reader. The type is the interface; everything else gets out of the way.
use crate::{
    app::{Flyleaf, Screen},
    books::{epub::{Block, EpubBook, Kind}, pixels},
    reader::timeline::RAIL,
    ui::{cover::motif, motion::{VIEW, along, tip}, scroll::{wheel, wheel_layer}, theme::alpha, widgets::icon_button},
};
use gpui::{
    AnyElement, ClickEvent, Context, FontStyle, FontWeight, HighlightStyle, ListAlignment, ListOffset,
    ListState, MouseMoveEvent, ObjectFit, RenderImage, SharedString, StyledText, Window, div, img, list,
    prelude::*, px, relative,
};
use std::{collections::{HashMap, HashSet}, sync::Arc, time::{Duration, Instant}};

const COLUMN: f32 = 640.;
/// A section this short is front matter, not a chapter; it doesn't get a full-colour opener.
const CHAPTER_CHARS: usize = 1500;

enum Picture {
    Loading,
    Ready(Arc<RenderImage>),
    Broken,
}

pub struct EpubReader {
    book: Arc<EpubBook>,
    pub list: ListState,
    /// Block → chapter title, for blocks that open a real chapter.
    openers: HashMap<usize, String>,
    /// Headings that would only repeat the opener above them.
    repeated: HashSet<usize>,
    /// Characters before each block.
    before: Vec<usize>,
    chars: usize,
    pictures: HashMap<String, Picture>,
    bars: bool,
    /// When the bars last came or went, and when the pointer last wanted them.
    turned: Instant,
    wanted: Instant,
    /// Something is already waiting to put the bars away.
    waiting: bool,
}

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl EpubReader {
    fn show_bars(&mut self, on: bool) {
        if self.bars != on {
            self.bars = on;
            self.turned = Instant::now();
        }
    }

    pub fn new(book: EpubBook, at: usize) -> Self {
        let mut before = Vec::with_capacity(book.blocks.len());
        let mut chars = 0;
        for b in &book.blocks {
            before.push(chars);
            chars += if let Block::Text { text, .. } = b { text.len() } else { 1 };
        }
        let tops: Vec<_> = book.toc.iter().filter(|c| c.depth == 0).collect();
        let mut openers = HashMap::new();
        let mut repeated = HashSet::new();
        for (i, c) in tops.iter().enumerate() {
            let end = tops.get(i + 1).map_or(chars, |n| before[n.block]);
            if end.saturating_sub(before[c.block]) < CHAPTER_CHARS || c.label.is_empty() {
                continue;
            }
            openers.insert(c.block, c.label.clone());
            let label = letters(&c.label);
            for ix in c.block..(c.block + 4).min(book.blocks.len()) {
                let Block::Text { kind, text, .. } = &book.blocks[ix] else { continue };
                // Some publishers set the chapter title as an ordinary paragraph.
                let text = letters(text);
                if text == label || (matches!(kind, Kind::Heading(_)) && label.contains(&text)) {
                    repeated.insert(ix);
                }
            }
        }
        let list = ListState::new(book.blocks.len(), ListAlignment::Top, px(800.));
        list.scroll_to(ListOffset { item_ix: at.min(book.blocks.len() - 1), offset_in_item: px(0.) });
        Self {
            book: Arc::new(book),
            list,
            openers,
            repeated,
            before,
            chars,
            pictures: HashMap::new(),
            bars: true,
            turned: Instant::now(),
            wanted: Instant::now(),
            waiting: false,
        }
    }

    pub fn current(&self) -> usize {
        self.list.logical_scroll_top().item_ix.min(self.book.blocks.len() - 1)
    }

    /// A sentence near where you stopped, to greet you with next time.
    pub fn quote(&self) -> Option<String> {
        self.book.blocks[self.current()..].iter().take(12).find_map(|b| {
            let Block::Text { kind: Kind::Para | Kind::Quote, text, .. } = b else { return None };
            text.split_inclusive(['.', '!', '?'])
                .map(str::trim)
                .find(|s| {
                    (50..=125).contains(&s.chars().count())
                        && s.chars().next().is_some_and(char::is_uppercase)
                        && s.ends_with(['.', '!', '?'])
                })
                .map(str::to_string)
        })
    }

    pub fn release(self, cx: &mut Context<Flyleaf>) {
        for (_, p) in self.pictures {
            if let Picture::Ready(image) = p {
                cx.drop_image(image, None);
            }
        }
    }

    /// Pictures still loading won't find their way back once another tab is in front.
    pub fn rest(&mut self) {
        self.waiting = false;
        self.pictures.retain(|_, p| !matches!(p, Picture::Loading));
    }

    /// A block as plain text.
    pub fn plain(&self, item: usize) -> String {
        match &self.book.blocks[item] {
            Block::Text { kind: Kind::Heading(_), text, .. } => format!("# {text}"),
            Block::Text { text, .. } => text.clone(),
            Block::Image(_) => "(picture)".into(),
            Block::Rule => "---".into(),
        }
    }

    pub fn share_of(&self, item: usize) -> f32 {
        self.before.get(item).map_or(1., |b| *b as f32 / self.chars.max(1) as f32)
    }

    pub fn item_at(&self, share: f32) -> usize {
        let at = (share * self.chars as f32) as usize;
        self.before.partition_point(|b| *b <= at).saturating_sub(1)
    }

    pub fn outline(&self) -> Vec<(SharedString, usize, usize)> {
        self.book.toc.iter().map(|c| (c.label.clone().into(), c.depth, c.block)).collect()
    }

    pub fn share(&self) -> f32 {
        if self.list.is_scrolled_to_end() == Some(true) {
            return 1.;
        }
        self.before[self.current()] as f32 / self.chars.max(1) as f32
    }

    fn chapter(&self) -> Option<usize> {
        let at = self.current();
        self.book.toc.iter().rposition(|c| c.block <= at)
    }
}

impl Flyleaf {
    fn epub(&mut self) -> Option<&mut EpubReader> {
        match &mut self.screen {
            Screen::Epub(r) => Some(r),
            _ => None,
        }
    }

    pub fn epub_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        self.glide_on(window, cx);
        let timeline = self.timeline(window, cx);
        let plugins = self.plugin_buttons(t.ink2, t.hover, cx);
        // Bars stay while something hangs from them.
        let contents = self.nav.contents || self.panel.is_some();
        let size = self.font_size();
        let opener = (window.viewport_size().height.as_f32() * 0.46).min(420.);
        let this = cx.entity();
        let Some(r) = self.epub() else { return div().into_any_element() };
        let share = r.share();
        let here = r.chapter();
        let chapter = here.map(|i| r.book.toc[i].label.clone()).unwrap_or_default();
        let wait = r.bars && !std::mem::replace(&mut r.waiting, r.bars);
        let still = cx.reduce_motion();
        let turning = if still { 1. } else { along(r.turned, VIEW) };
        let shown = if contents { 1. } else if r.bars { turning } else { 1. - turning };
        let bars = shown > 0.;
        if turning < 1. {
            window.request_animation_frame();
        }
        let minutes = (r.chars as f32 * (1. - share) / 5.7 / 240.).ceil() as usize;
        let left = match minutes {
            0 => "Finished".to_string(),
            1..60 => format!("{minutes} min left"),
            _ => format!("about {} h left", (minutes + 30) / 60),
        };
        let text = list(r.list.clone(), move |ix, window, cx| {
            this.update(cx, |this, cx| this.epub_block(ix, size, opener, window, cx))
        })
        .size_full();

        let key = |this: &mut Self, k: &str, w: &mut Window, cx: &mut Context<Self>| {
            this.epub_key(k, false, w, cx);
            cx.notify();
        };
        if wait {
            self.put_bars_away(cx);
        }
        let glass = alpha(t.bg, 0.96);
        div()
            .size_full()
            .relative()
            .bg(t.bg)
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                let y = e.position.y;
                let near = y < px(130.) || y > window.viewport_size().height - px(70.);
                if let Some(r) = this.epub()
                    && near
                {
                    r.wanted = Instant::now();
                    if !r.bars {
                        r.show_bars(true);
                        cx.notify();
                    }
                }
            }))
            .on_scroll(cx.listener(|this, _: &gpui::ScrollEvent, _, cx| {
                if let Some(r) = this.epub()
                    && r.bars
                {
                    r.show_bars(false);
                    cx.notify();
                }
            }))
            .child(
                div()
                    .size_full()
                    .flex()
                    .child(div().relative().flex_1().min_w_0().h_full().child(text).child(wheel_layer(cx.listener(
                        |this, e: &gpui::ScrollEvent, _, cx| {
                            let by = wheel(e);
                            if by == 0. {
                                return;
                            }
                            this.nav.scroll.by(by);
                            if let Some(r) = this.epub() {
                                r.show_bars(false);
                            }
                            cx.stop_propagation();
                            cx.notify();
                        },
                    ))))
                    .child(timeline),
            )
            .when(bars, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right(px(RAIL))
                        .h(px(48.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .bg(glass)
                        .opacity(shown)
                        .text_color(t.ink2)
                        .child(
                            icon_button("contents", "\u{E700}", t.ink2, t.hover)
                                .tooltip(tip("Contents", "t", t))
                                .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| {
                                    let _ = w;
                                    this.nav.contents = !this.nav.contents;
                                    cx.notify();
                                })),
                        )
                        .child(div().flex_1().min_w_0().truncate().text_center().child(chapter))
                        .children(plugins)
                        .child(
                            icon_button("smaller", "\u{E8E7}", t.ink2, t.hover)
                                .tooltip(tip("Smaller text", "-", t))
                                .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| key(this, "-", w, cx))),
                        )
                        .child(
                            icon_button("larger", "\u{E8E8}", t.ink2, t.hover)
                                .tooltip(tip("Larger text", "+", t))
                                .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| key(this, "+", w, cx))),
                        )
                        .child(
                            icon_button("theme", "\u{E793}", t.ink2, t.hover).tooltip(tip("Change the light", "c", t)).on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| this.set_mode(this.theme.mode.next(), cx),
                            )),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right(px(RAIL))
                        .h(px(40.))
                        .px(px(20.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .bg(glass)
                        .opacity(shown)
                        .text_size(px(13.))
                        .text_color(t.ink3)
                        .child(format!("{:.0}%", share * 100.))
                        .child(left),
                )
            })
            .into_any_element()
    }

    /// Hide the bars once the pointer has been still, or away, for a while.
    fn put_bars_away(&mut self, cx: &mut Context<Self>) {
        const IDLE: Duration = Duration::from_millis(2600);
        let doc = self.doc();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(IDLE).await;
                let again = this.update(cx, |this, cx| {
                    let open = this.nav.contents || this.panel.is_some();
                    // Another tab has its own; `rest` lets this one start afresh.
                    if this.doc() != doc {
                        return false;
                    }
                    let Some(r) = this.epub() else { return false };
                    if r.bars && (open || r.wanted.elapsed() < IDLE) {
                        return true;
                    }
                    r.waiting = false;
                    r.show_bars(false);
                    cx.notify();
                    false
                });
                if !again.unwrap_or(false) {
                    return;
                }
            }
        })
        .detach();
    }

    fn epub_block(
        &mut self,
        ix: usize,
        size: f32,
        opener_h: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let t = self.theme;
        let tint = self.field(self.letter());
        let title = self.book.as_ref().map(|b| b.title.clone()).unwrap_or_default();
        let Some(r) = self.epub() else { return div().into_any_element() };
        let book = r.book.clone();
        let leading = (size * 1.65).round();
        let column = COLUMN.min(window.viewport_size().width.as_f32() - RAIL - 80.);

        let opener = r.openers.get(&ix).map(|label| {
            div()
                .relative()
                .w_full()
                .h(px(opener_h))
                .mb(px(56.))
                .when(ix > 0, |d| d.mt(px(96.)))
                .bg(tint.ground)
                .text_color(tint.ink)
                .font_family("Schibsted Grotesk")
                .overflow_hidden()
                .flex()
                .justify_center()
                .items_end()
                .child(div().absolute().right_0().bottom_0().child(motif(
                    &format!("{title}{ix}"),
                    tint,
                    opener_h * 4. / 3.,
                )))
                .child(
                    div().w(px(column)).pb(px(40.)).child(
                        div()
                            .max_w(px(460.))
                            .text_size(px(if label.chars().count() > 40 { 38. } else { 54. }))
                            .line_height(relative(1.06))
                            .font_weight(FontWeight::BOLD)
                            .child(label.clone()),
                    ),
                )
        });
        let hidden = r.repeated.contains(&ix);
        let after_para = ix > 0
            && !r.repeated.contains(&(ix - 1))
            && !r.openers.contains_key(&ix)
            && matches!(&book.blocks[ix - 1], Block::Text { kind: Kind::Para, .. });
        let first = ix == 0;
        let last = ix + 1 == book.blocks.len();

        let body = match &book.blocks[ix] {
            _ if hidden => div(),
            Block::Rule => div().py(px(leading)).flex().justify_center().child(div().w(px(64.)).h(px(1.)).bg(t.line)),
            Block::Image(path) => {
                let picture = match r.pictures.get(path) {
                    Some(Picture::Ready(image)) => Some(image.clone()),
                    Some(_) => None,
                    None => {
                        r.pictures.insert(path.clone(), Picture::Loading);
                        self.load_picture(ix, path.clone(), book.clone(), cx);
                        None
                    }
                };
                match picture {
                    Some(image) => {
                        let s = image.size(0);
                        let (iw, ih) = (s.width.0 as f32, s.height.0.max(1) as f32);
                        let tallest = (window.viewport_size().height.as_f32() - 160.).max(240.);
                        // Never blow a small picture up, never let a tall one leave the screen.
                        let k = (column / iw).min(tallest / ih).min(1.);
                        div().py(px(leading * 0.6)).flex().justify_center().child(
                            img(image).w(px(iw * k)).h(px(ih * k)).object_fit(ObjectFit::Contain),
                        )
                    }
                    None => div().h(px(leading)),
                }
            }
            Block::Text { kind, text, spans } => {
                // GPUI has no first-line indent, so a paragraph starts with an em of space.
                let indent = if *kind == Kind::Para && after_para { "\u{2003}\u{2005}" } else { "" };
                let text: SharedString = format!("{indent}{text}").into();
                let mut marks: Vec<(std::ops::Range<usize>, HighlightStyle)> = Vec::new();
                for (range, s) in spans {
                    let range = range.start + indent.len()..range.end + indent.len();
                    if marks.last().is_some_and(|l| l.0.end > range.start) {
                        continue;
                    }
                    marks.push((
                        range,
                        HighlightStyle {
                            font_weight: s.bold.then_some(FontWeight::SEMIBOLD),
                            font_style: s.italic.then_some(FontStyle::Italic),
                            background_color: s.code.then(|| t.hover.into()),
                            ..Default::default()
                        },
                    ));
                }
                let styled = StyledText::new(text).with_highlights(marks);
                let base = div().text_color(t.read).text_size(px(size)).line_height(px(leading));
                match kind {
                    Kind::Heading(level) => {
                        let s = size * [1.7, 1.45, 1.2, 1.05, 1., 1.][(*level as usize).clamp(1, 6) - 1];
                        base.font_family("Schibsted Grotesk")
                            .font_weight(FontWeight::BOLD)
                            .text_color(t.ink)
                            .text_size(px(s))
                            .line_height(px((s * 1.25).round()))
                            .pt(px(leading * 1.2))
                            .pb(px(leading * 0.4))
                            .child(styled)
                    }
                    Kind::Para => base.when(!after_para, |d| d.pt(px(leading * 0.4))).child(styled),
                    Kind::Quote => base
                        .py(px(leading * 0.4))
                        .pl(px(size * 1.4))
                        .border_l_2()
                        .border_color(t.line)
                        .text_color(t.ink2)
                        .child(styled),
                    Kind::Item => base
                        .pt(px(leading * 0.25))
                        .flex()
                        .gap(px(size * 0.6))
                        .child(div().flex_none().text_color(t.ink3).child("\u{2022}"))
                        .child(div().flex_1().min_w_0().child(styled)),
                    Kind::Code => base
                        .my(px(leading * 0.6))
                        .p(px(16.))
                        .rounded(px(6.))
                        .bg(t.sunk)
                        .font_family("Consolas")
                        .text_size(px(size * 0.8))
                        .line_height(px((size * 1.25).round()))
                        .child(styled),
                }
            }
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .font_family("Literata")
            .children(opener)
            .child(
                body.w(px(column))
                    .when(first, |d| d.mt(px(56.)))
                    .when(last, |d| d.mb(px(160.))),
            )
            .into_any_element()
    }

    fn load_picture(&self, ix: usize, path: String, book: Arc<EpubBook>, cx: &mut Context<Self>) {
        let at = path.clone();
        let job = cx.background_executor().spawn(async move {
            let image = image::load_from_memory(&book.image(&at)?)?;
            let image = if image.width() > 1600 { image.thumbnail(1600, 4000) } else { image };
            anyhow::Ok(pixels::to_render(pixels::from_image(image)))
        });
        let key = self.book.as_ref().map(|b| b.key());
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |this, cx| {
                if this.book.as_ref().map(|b| b.key()) != key {
                    return;
                }
                let Some(r) = this.epub() else { return };
                let picture = match result {
                    Ok(Some(image)) => Picture::Ready(image),
                    Ok(None) => Picture::Broken,
                    Err(e) => {
                        eprintln!("picture {path}: {e:#}");
                        Picture::Broken
                    }
                };
                r.pictures.insert(path, picture);
                r.list.remeasure_items(ix..ix + 1);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn epub_key(&mut self, key: &str, shift: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let size = self.font_size();
        let page = window.viewport_size().height.as_f32() - 40. - 2. * size * 1.65 - 52.;
        if matches!(key, "home" | "end") {
            self.nav.scroll.stop();
        }
        let Some(r) = self.epub() else { return false };
        match key {
            "space" | "pagedown" | "right" | "pageup" | "left" => {
                let up = matches!(key, "pageup" | "left") || (key == "space" && shift);
                r.show_bars(false);
                self.nav.scroll.by(if up { -page } else { page });
            }
            "down" => self.nav.scroll.by(80.),
            "up" => self.nav.scroll.by(-80.),
            "home" => r.list.scroll_to(ListOffset::default()),
            "end" => r.list.scroll_to_end(),
            "+" | "=" => self.set_font_size(size + 1., cx),
            "-" => self.set_font_size(size - 1., cx),
            _ => return false,
        }
        true
    }
}
