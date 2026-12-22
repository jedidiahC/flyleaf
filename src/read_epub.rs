//! The EPUB reader. The type is the interface; everything else gets out of the way.
use crate::{
    app::{Folio, Screen, icon_button},
    cover::motif,
    epub::{Block, EpubBook, Kind},
    pixels,
    theme::{Tint, alpha},
};
use gpui::{
    AnyElement, ClickEvent, Context, FontStyle, FontWeight, HighlightStyle, ListAlignment,
    ListOffset, ListState, MouseMoveEvent, ObjectFit, RenderImage, SharedString, StyledText, Window,
    div, img, list, prelude::*, px, relative,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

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
    contents: bool,
    bars: bool,
}

fn letters(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

impl EpubReader {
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
                if let Block::Text { kind: Kind::Heading(_), text, .. } = &book.blocks[ix]
                    && label.contains(&letters(text))
                {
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
            contents: false,
            bars: true,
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

    pub fn release(self, cx: &mut Context<Folio>) {
        for (_, p) in self.pictures {
            if let Picture::Ready(image) = p {
                cx.drop_image(image, None);
            }
        }
    }

    fn share(&self) -> f32 {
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

impl Folio {
    fn epub(&mut self) -> Option<&mut EpubReader> {
        match &mut self.screen {
            Screen::Epub(r) => Some(r),
            _ => None,
        }
    }

    pub fn epub_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let line = self.bar();
        let size = self.state.font_size;
        let opener = (window.viewport_size().height.as_f32() * 0.46).min(420.);
        let this = cx.entity();
        let Some(r) = self.epub() else { return div().into_any_element() };
        let share = r.share();
        let here = r.chapter();
        let chapter = here.map(|i| r.book.toc[i].label.clone()).unwrap_or_default();
        let bars = r.bars || r.contents;
        let minutes = (r.chars as f32 * (1. - share) / 5.7 / 240.).ceil() as usize;
        let left = match minutes {
            0 => "Finished".to_string(),
            1..60 => format!("{minutes} min left"),
            _ => format!("about {} h left", (minutes + 30) / 60),
        };
        let contents = r.contents.then(|| {
            r.book.toc.iter().map(|c| (SharedString::from(c.label.clone()), c.depth, c.block)).collect::<Vec<_>>()
        });
        let text = list(r.list.clone(), move |ix, window, cx| {
            this.update(cx, |this, cx| this.epub_block(ix, size, opener, window, cx))
        })
        .size_full();

        let key = |this: &mut Self, k: &str, w: &mut Window, cx: &mut Context<Self>| {
            this.epub_key(k, false, w, cx);
            cx.notify();
        };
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
                    && !r.bars
                {
                    r.bars = true;
                    cx.notify();
                }
            }))
            .on_scroll(cx.listener(|this, _: &gpui::ScrollEvent, _, cx| {
                if let Some(r) = this.epub()
                    && r.bars
                    && !r.contents
                {
                    r.bars = false;
                    cx.notify();
                }
            }))
            .child(text)
            .when(bars, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(48.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .bg(glass)
                        .text_color(t.ink2)
                        .child(
                            icon_button("contents", "\u{E700}", t.ink2, t.hover)
                                .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| key(this, "t", w, cx))),
                        )
                        .child(div().flex_1().min_w_0().truncate().text_center().child(chapter))
                        .child(
                            icon_button("smaller", "\u{E8E7}", t.ink2, t.hover)
                                .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| key(this, "-", w, cx))),
                        )
                        .child(
                            icon_button("larger", "\u{E8E8}", t.ink2, t.hover)
                                .on_click(cx.listener(move |this, _: &ClickEvent, w, cx| key(this, "+", w, cx))),
                        )
                        .child(
                            icon_button("theme", "\u{E793}", t.ink2, t.hover).on_click(cx.listener(
                                |this, _: &ClickEvent, _, cx| this.set_mode(this.theme.mode.next(), cx),
                            )),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .bottom(px(3.))
                        .left_0()
                        .right_0()
                        .h(px(40.))
                        .px(px(20.))
                        .flex()
                        .items_center()
                        .justify_between()
                        .bg(glass)
                        .text_size(px(13.))
                        .text_color(t.ink3)
                        .child(format!("{:.0}%", share * 100.))
                        .child(left),
                )
            })
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .h(px(3.))
                    .bg(t.line)
                    .child(div().h_full().bg(line).w(relative(share))),
            )
            .when_some(contents, |d, items| {
                d.child(
                    div()
                        .id("toc")
                        .absolute()
                        .top(px(56.))
                        .left(px(12.))
                        .w(px(340.))
                        .max_h(px((window.viewport_size().height.as_f32() - 170.).max(200.)))
                        .overflow_y_scroll()
                        .occlude()
                        .p(px(8.))
                        .rounded(px(10.))
                        .bg(t.sunk)
                        .border_1()
                        .border_color(t.line)
                        .shadow(t.pop_shadow())
                        .children(items.into_iter().enumerate().map(|(i, (label, depth, block))| {
                            let on = here == Some(i);
                            div()
                                .id(("chapter", i))
                                .pl(px(10. + 16. * depth.min(4) as f32))
                                .pr(px(10.))
                                .py(px(7.))
                                .rounded(px(6.))
                                .cursor_pointer()
                                .when(on, |d| d.bg(t.sel).text_color(t.sel_ink).font_weight(FontWeight::MEDIUM))
                                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                                .child(label)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if let Some(r) = this.epub() {
                                        r.contents = false;
                                        r.list.scroll_to(ListOffset { item_ix: block, offset_in_item: px(0.) });
                                    }
                                    cx.notify();
                                }))
                        })),
                )
            })
            .into_any_element()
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
        let letter = self.letter();
        let title = self.book.as_ref().map(|b| b.title.clone()).unwrap_or_default();
        let Some(r) = self.epub() else { return div().into_any_element() };
        let book = r.book.clone();
        let leading = (size * 1.65).round();
        let column = COLUMN.min(window.viewport_size().width.as_f32() - 80.);

        let opener = r.openers.get(&ix).map(|label| {
            let tint = Tint::field(letter, t.mode);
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
        let size = self.state.font_size;
        let page = window.viewport_size().height.as_f32() - 40. - 2. * size * 1.65 - 52.;
        let Some(r) = self.epub() else { return false };
        match key {
            "space" | "pagedown" | "right" | "pageup" | "left" => {
                let up = matches!(key, "pageup" | "left") || (key == "space" && shift);
                r.list.scroll_by(px(if up { -page } else { page }));
                r.bars = false;
            }
            "down" => r.list.scroll_by(px(80.)),
            "up" => r.list.scroll_by(px(-80.)),
            "home" => r.list.scroll_to(ListOffset::default()),
            "end" => r.list.scroll_to_end(),
            "t" => r.contents = !r.contents,
            "+" | "=" => self.set_font_size(size + 1., cx),
            "-" => self.set_font_size(size - 1., cx),
            _ => return false,
        }
        true
    }
}
