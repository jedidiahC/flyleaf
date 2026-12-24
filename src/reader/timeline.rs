//! Finding your way through a book: the timeline on the right, the contents panel, and vim keys.
use crate::{
    app::{Flyleaf, Screen},
    books::pixels,
    ui::{motion::{Arrive, POPOVER, glide}, scroll::Scroller, theme::{Mode, Tint, bar}, widgets::sheet},
};
use gpui::{
    AnimationExt, AnyElement, ClickEvent, Context, Div, FontWeight, KeyDownEvent, ListOffset, ListState,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, RenderImage, Rgba,
    SharedString, Window, div, img, prelude::*, px,
};
use std::{collections::HashMap, sync::Arc};

pub const RAIL: f32 = 64.;
const PAD: f32 = 20.;
const THUMB: f32 = 168.;
const THUMBS_KEPT: usize = 60;
const JUMPS_KEPT: usize = 100;

/// Everything about moving around that isn't the page itself. Reset when a book closes.
#[derive(Default)]
pub struct Nav {
    /// Digits typed so far: the 140 in `140G`.
    count: String,
    /// First half of a two-key command: `g`, `m` or `'`.
    prefix: Option<char>,
    pub scroll: Scroller,
    /// Part of a step of zoom, from a pinch that hasn't gone far enough yet.
    pub zooming: f32,
    pub back: Vec<ListOffset>,
    forward: Vec<ListOffset>,
    pub contents: bool,
    pub help: bool,
    /// Where the pointer is on the timeline, 0 to 1.
    hover: Option<f32>,
    scrubbing: bool,
    thumbs: HashMap<usize, Arc<RenderImage>>,
    thumb_busy: bool,
}

impl Nav {
    /// Put away with its tab: keep where you've been, forget what was half-typed or hovered.
    pub fn rest(&mut self, cx: &mut Context<Flyleaf>) {
        let kept = Self {
            back: std::mem::take(&mut self.back),
            forward: std::mem::take(&mut self.forward),
            ..Default::default()
        };
        std::mem::replace(self, kept).release(cx);
    }

    pub fn release(self, cx: &mut Context<Flyleaf>) {
        for (_, image) in self.thumbs {
            cx.drop_image(image, None);
        }
    }
}

/// Widest page interval that still leaves readable gaps between ticks.
fn tick_step(pages: usize, height: f32, gap: f32) -> usize {
    [1, 2, 5, 10, 20, 50, 100, 200, 500]
        .into_iter()
        .find(|s| height * *s as f32 / pages.max(1) as f32 >= gap)
        .unwrap_or(1000)
}

impl Flyleaf {
    pub fn reader_list(&self) -> Option<ListState> {
        match &self.screen {
            Screen::Pdf(r) => Some(r.list.clone()),
            Screen::Epub(r) => Some(r.list.clone()),
            _ => None,
        }
    }

    pub fn place(&self) -> usize {
        match &self.screen {
            Screen::Pdf(r) => r.current(),
            Screen::Epub(r) => r.current(),
            _ => 0,
        }
    }

    pub fn last_item(&self) -> usize {
        match &self.screen {
            Screen::Pdf(r) => r.sizes.len() - 1,
            Screen::Epub(r) => r.list.item_count().saturating_sub(1),
            _ => 0,
        }
    }

    /// Where an item sits on the timeline. Pages are even; EPUB blocks weigh what they hold.
    fn share_of(&self, item: usize) -> f32 {
        match &self.screen {
            Screen::Epub(r) => r.share_of(item),
            _ => item as f32 / self.last_item().max(1) as f32,
        }
    }

    pub fn item_at(&self, share: f32) -> usize {
        match &self.screen {
            Screen::Epub(r) => r.item_at(share),
            _ => (share * self.last_item() as f32).round() as usize,
        }
    }

    /// Chapters as (title, depth, item).
    pub fn chapters(&self) -> Vec<(SharedString, usize, usize)> {
        match &self.screen {
            Screen::Pdf(r) => r.outline.clone(),
            Screen::Epub(r) => r.outline(),
            _ => Vec::new(),
        }
    }

    /// Go somewhere far away, remembering where you came from.
    pub fn jump(&mut self, item: usize) {
        let Some(here) = self.top() else { return };
        self.nav.back.push(here);
        if self.nav.back.len() > JUMPS_KEPT {
            self.nav.back.remove(0);
        }
        self.nav.forward.clear();
        self.scroll_top(ListOffset { item_ix: item.min(self.last_item()), offset_in_item: px(0.) });
    }

    /// Exactly where the window is, as a page or block and how far into it.
    fn top(&self) -> Option<ListOffset> {
        match &self.screen {
            Screen::Pdf(r) => Some(r.top()),
            Screen::Epub(r) => Some(r.list.logical_scroll_top()),
            _ => None,
        }
    }

    fn scroll_top(&mut self, top: ListOffset) {
        self.nav.scroll.stop();
        match &mut self.screen {
            Screen::Pdf(r) => r.scroll_top(top),
            Screen::Epub(r) => r.list.scroll_to(top),
            _ => {}
        }
    }

    /// Carry on with any scrolling under way. Once a frame, before the page is drawn.
    pub fn glide_on(&mut self, window: &Window, cx: &Context<Self>) {
        if let Some(list) = self.reader_list()
            && self.nav.scroll.tick(&list, cx.reduce_motion())
        {
            window.request_animation_frame();
        }
    }

    fn retrace(&mut self, back: bool) {
        let Some(here) = self.top() else { return };
        let (from, to) = if back {
            (&mut self.nav.back, &mut self.nav.forward)
        } else {
            (&mut self.nav.forward, &mut self.nav.back)
        };
        if let Some(there) = from.pop() {
            to.push(here);
            self.scroll_top(there);
        }
    }

    // ---- vim ----

    /// Keys shared by both readers. Returns false for anything it doesn't know.
    pub fn reader_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let k = &e.keystroke;
        let (ctrl, shift) = (k.modifiers.control, k.modifiers.shift);
        let typed = k.key_char.as_deref().unwrap_or(&k.key);
        let key = k.key.as_str();
        let Some(list) = self.reader_list() else { return false };

        if key == "escape" {
            if self.nav.help || self.nav.contents || !self.nav.count.is_empty() || self.nav.prefix.is_some() {
                self.nav.help = false;
                self.nav.contents = false;
                self.nav.count.clear();
                self.nav.prefix = None;
            } else {
                self.to_library(window, cx);
            }
            return true;
        }
        // Shift arrives as its own key on some layouts; it mustn't break up `m` then `A`.
        if matches!(key, "shift" | "control" | "alt") {
            return false;
        }

        if let Some(prefix) = self.nav.prefix.take() {
            let letter = typed.chars().next().filter(|c| c.is_alphanumeric());
            match (prefix, letter) {
                ('g', _) if key == "g" => {
                    let to = self.nav.count.parse::<usize>().unwrap_or(1).saturating_sub(1);
                    self.nav.count.clear();
                    self.jump(to);
                }
                ('g', Some('t' | 'T')) => match self.nav.count.parse::<usize>() {
                    Ok(n) => self.show_tab(n.saturating_sub(1), cx),
                    Err(_) => self.next_tab(!shift, cx),
                },
                ('m', Some(c)) => {
                    let at = self.place();
                    if let Some(p) = self.book.as_ref().and_then(|b| self.state.progress.get_mut(&b.key())) {
                        p.marks.insert(c, at);
                    }
                    self.remember_place();
                }
                ('\'', Some(c)) => {
                    let mark = self.book.as_ref().and_then(|b| self.progress(b)?.marks.get(&c).copied());
                    if let Some(at) = mark {
                        self.jump(at);
                    }
                }
                ('\'', None) if matches!(typed, "'" | "`") => self.retrace(true),
                _ => {}
            }
            self.nav.count.clear();
            return true;
        }

        if !ctrl && typed.len() == 1 && typed.as_bytes()[0].is_ascii_digit() && (typed != "0" || !self.nav.count.is_empty()) {
            if self.nav.count.len() < 6 {
                self.nav.count.push_str(typed);
            }
            return true;
        }
        let count = self.nav.count.parse::<usize>().ok();
        self.nav.count.clear();
        let n = count.unwrap_or(1).max(1);
        let page = (window.viewport_size().height.as_f32() - 92.).max(100.);
        let still = cx.reduce_motion();
        let mut scroll = |by: f32| self.nav.scroll.by(by * n as f32);

        match (key, ctrl) {
            ("d", _) => scroll(page / 2.),
            ("u", _) => scroll(-page / 2.),
            ("f", true) => scroll(page - 60.),
            ("b", true) => scroll(60. - page),
            ("e", true) => scroll(60.),
            ("y", true) => scroll(-60.),
            ("o", true) => self.retrace(true),
            ("i", true) => self.retrace(false),
            (_, true) => return false,
            ("j", _) if shift => self.turn(n as isize, page, still),
            ("k", _) if shift => self.turn(-(n as isize), page, still),
            ("l", _) => self.turn(n as isize, page, still),
            ("h", _) => self.turn(-(n as isize), page, still),
            ("j", _) => scroll(80.),
            ("k", _) => scroll(-80.),
            ("g", _) if shift => match count {
                Some(c) => self.jump(c.saturating_sub(1)),
                None => {
                    self.jump(self.last_item());
                    list.scroll_to_end();
                }
            },
            ("enter", _) if count.is_some() => self.jump(n - 1),
            ("g", _) => {
                // `140gg` counts too, so hold on to the number.
                self.nav.count = count.map(|c| c.to_string()).unwrap_or_default();
                self.nav.prefix = Some('g');
            }
            ("m", _) => self.nav.prefix = Some('m'),
            ("'" | "`", _) => self.nav.prefix = Some('\''),
            ("]" | "}", _) => self.chapter_step(n as isize),
            ("[" | "{", _) => self.chapter_step(-(n as isize)),
            ("t", _) => self.nav.contents = !self.nav.contents,
            ("c", _) => self.set_mode(self.theme.mode.next(), cx),
            ("q", _) => self.close_active(window, cx),
            _ if typed == "?" => self.nav.help = !self.nav.help,
            _ => return false,
        }
        true
    }

    /// PDFs turn real pages; EPUBs turn screenfuls.
    pub fn turn(&mut self, by: isize, page: f32, still: bool) {
        match &mut self.screen {
            Screen::Pdf(r) if still => r.turn(by),
            Screen::Pdf(r) => r.glide(by, &mut self.nav.scroll),
            Screen::Epub(_) => self.nav.scroll.by(by as f32 * (page - 60.)),
            _ => {}
        }
    }

    fn chapter_step(&mut self, by: isize) {
        let here = self.place();
        let mut stops: Vec<usize> = self.chapters().into_iter().map(|c| c.2).collect();
        stops.sort();
        stops.dedup();
        let n = by.unsigned_abs() - 1;
        let to = if by > 0 {
            stops.into_iter().filter(|s| *s > here).nth(n)
        } else {
            stops.into_iter().rev().filter(|s| *s < here).nth(n)
        };
        if let Some(to) = to {
            self.jump(to);
        }
    }

    // ---- timeline ----

    fn rail_top(&self) -> f32 {
        if matches!(self.screen, Screen::Pdf(_)) { 92. } else { 40. }
    }

    fn share_under(&self, y: Pixels, window: &Window) -> f32 {
        let top = self.rail_top();
        let h = window.viewport_size().height.as_f32() - top - PAD * 2.;
        ((y.as_f32() - top - PAD) / h.max(1.)).clamp(0., 1.)
    }

    pub fn timeline(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let pdf = matches!(self.screen, Screen::Pdf(_));
        let (ink, soft, track) = if pdf {
            (t.desk_ink, crate::ui::theme::alpha(t.desk_ink, 0.62), t.desk_line)
        } else {
            (t.ink, t.ink3, t.line)
        };
        let color = bar(self.letter(), if pdf { Mode::Night } else { t.mode });
        let h = window.viewport_size().height.as_f32() - self.rail_top() - PAD * 2.;
        let y = |share: f32| PAD + share * h;
        let items = self.last_item() + 1;
        let at = match &self.screen {
            Screen::Epub(r) => r.share(),
            _ => self.share_of(self.place()),
        };
        let chapters = self.chapters();
        let line = |top: f32, w: f32, thick: f32, c: Rgba| {
            div().absolute().right(px(14.)).top(px(top - thick / 2.)).w(px(w)).h(px(thick)).rounded(px(1.)).bg(c)
        };

        let mut marks: Vec<Div> = Vec::new();
        if pdf {
            let step = tick_step(items, h, 7.);
            let label = tick_step(items, h, 56.);
            for p in (0..=items).step_by(step).filter(|p| *p > 0) {
                let share = self.share_of(p - 1);
                marks.push(line(y(share), 5., 1., if share <= at { soft } else { track }));
            }
            for p in (0..=items).step_by(label).filter(|p| *p > 0) {
                let share = self.share_of(p - 1);
                // Leave room for the marker that says where you are.
                if (y(share) - y(at)).abs() > 20. {
                    marks.push(
                        div()
                            .absolute()
                            .right(px(32.))
                            .top(px(y(share) - 8.))
                            .text_size(px(11.))
                            .line_height(px(16.))
                            .text_color(soft)
                            .child(p.to_string()),
                    );
                }
            }
        }
        // Chapters closer together than this would smear into a bar.
        let mut last = f32::MIN;
        for (_, _, item) in chapters.iter().filter(|c| c.1 == 0) {
            let top = y(self.share_of(*item));
            if top - last >= 5. {
                marks.push(line(top, 14., 2., if self.share_of(*item) <= at { color } else { soft }));
                last = top;
            }
        }
        if let Some(p) = self.book.as_ref().and_then(|b| self.progress(b)) {
            for (name, item) in &p.marks {
                marks.push(
                    div()
                        .absolute()
                        .right(px(1.))
                        .top(px(y(self.share_of(*item)) - 7.))
                        .text_size(px(11.))
                        .line_height(px(14.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(ink)
                        .child(name.to_string()),
                );
            }
        }

        let tint = Tint::cover(self.letter());
        let tab = self.doc() as usize;
        let here = if pdf { (self.place() + 1).to_string() } else { format!("{:.0}%", at * 100.) };
        let marker = div()
            .absolute()
            .right(px(10.))
            .h(px(20.))
            .min_w(px(28.))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(10.))
            .bg(tint.ground)
            .text_color(tint.ink)
            .text_size(px(12.))
            .font_weight(FontWeight::BOLD)
            .child(here)
            // Jumps travel, so you can see how far you went.
            .with_spring(("marker", tab), glide(y(at) - 10.), |d, top| d.top(px(top)));

        let peek = self.nav.hover.map(|share| self.peek(share, y(share), h, cx));
        let ghost = self.nav.hover.map(|share| line(y(share), 24., 2., ink));
        div()
            .relative()
            .flex_none()
            .w(px(RAIL))
            .h_full()
            .bg(if pdf { t.desk2 } else { t.bg })
            .child(
                div().absolute().right(px(14.)).top(px(PAD)).w(px(2.)).h(px(h)).rounded(px(1.)).bg(track).child(
                    div()
                        .w_full()
                        .rounded(px(1.))
                        .bg(color)
                        .with_spring(("read", tab), glide(at * h), |d, tall| d.h(px(tall))),
                ),
            )
            .children(marks)
            .children(ghost)
            .child(marker)
            .child(
                div()
                    .id("timeline")
                    .absolute()
                    .size_full()
                    .top_0()
                    .left_0()
                    .cursor_pointer()
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !*over && !this.nav.scrubbing {
                            this.nav.hover = None;
                            cx.notify();
                        }
                    }))
                    .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                        this.nav.hover = Some(this.share_under(e.position.y, window));
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, window, cx| {
                            this.nav.scrubbing = true;
                            this.nav.hover = Some(this.share_under(e.position.y, window));
                            cx.notify();
                        }),
                    )
                    .on_scroll(cx.listener(|this, e: &gpui::ScrollEvent, _, cx| {
                        this.nav.scroll.wheel(e);
                        cx.notify();
                    })),
            )
            // Last, so it sits above the page.
            .children(peek.map(|p| p.arrive("peek", POPOVER)))
    }

    /// Dragging keeps working after the pointer slides off the rail; letting go is what jumps.
    pub fn scrub_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.nav.scrubbing {
            if e.pressed_button == Some(MouseButton::Left) {
                self.nav.hover = Some(self.share_under(e.position.y, window));
            } else {
                self.nav.scrubbing = false;
                self.nav.hover = None;
            }
            cx.notify();
        }
    }

    pub fn scrub_end(&mut self, e: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.nav.scrubbing) {
            let to = self.item_at(self.share_under(e.position.y, window));
            self.jump(to);
            if e.position.x < window.viewport_size().width - px(RAIL) {
                self.nav.hover = None;
            }
            cx.notify();
        }
    }

    /// What you'd land on: a small picture of the page, its number and its chapter.
    fn peek(&mut self, share: f32, y: f32, h: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let item = self.item_at(share);
        let chapter = self.chapters().into_iter().rfind(|c| c.2 <= item).map(|c| c.0);
        let (size, label) = match &self.screen {
            Screen::Pdf(r) => (r.sizes.get(item).copied(), format!("Page {}", item + 1)),
            _ => (None, format!("{:.0}%", share * 100.)),
        };
        let picture = size.map(|(w, ph)| {
            let shown = (THUMB * ph / w.max(1.)).min(260.);
            let image = self.nav.thumbs.get(&item).cloned();
            if image.is_none() {
                self.fetch_thumb(item, cx);
            }
            (shown, image)
        });
        let tall = picture.as_ref().map_or(0., |p| p.0 + 8.) + if chapter.is_some() { 64. } else { 44. };
        let top = (y - tall / 2.).clamp(8., (h + PAD * 2. - tall - 8.).max(8.));
        div()
            .absolute()
            .right(px(RAIL + 4.))
            .top(px(top))
            .w(px(THUMB + 24.))
            .p(px(12.))
            .flex()
            .flex_col()
            .rounded(px(10.))
            .bg(t.sunk)
            .text_color(t.ink)
            .border_1()
            .border_color(t.line)
            .shadow(t.pop_shadow())
            .children(picture.map(|(shown, image)| {
                div()
                    .w(px(THUMB))
                    .h(px(shown))
                    .mb(px(8.))
                    .rounded(px(2.))
                    .overflow_hidden()
                    .bg(t.hover)
                    .when_some(image, |d, i| d.child(img(i).size_full().object_fit(ObjectFit::Contain)))
            }))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
            .children(chapter.map(|c| div().truncate().text_size(px(13.)).text_color(t.ink2).child(c)))
    }

    /// One at a time: sweeping the timeline should draw where you stop, not everywhere you passed.
    fn fetch_thumb(&mut self, page: usize, cx: &mut Context<Self>) {
        if self.nav.thumb_busy {
            return;
        }
        self.nav.thumb_busy = true;
        let (engine, doc) = (self.engine.clone(), self.doc());
        let book = self.book.as_ref().map(|b| b.key());
        let job = cx
            .background_executor()
            .spawn(async move { anyhow::Ok(pixels::to_render(engine.page(doc, page, THUMB as u32 * 2).await?)) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |this, cx| {
                if this.book.as_ref().map(|b| b.key()) != book {
                    return;
                }
                this.nav.thumb_busy = false;
                match result {
                    Ok(Some(image)) => {
                        this.nav.thumbs.insert(page, image);
                    }
                    Ok(None) => {}
                    Err(e) => {
                        // Stay busy: retrying a page that can't be drawn would spin forever.
                        eprintln!("thumbnail {}: {e:#}", page + 1);
                        this.nav.thumb_busy = true;
                    }
                }
                while this.nav.thumbs.len() > THUMBS_KEPT {
                    let Some(&far) = this.nav.thumbs.keys().max_by_key(|k| k.abs_diff(page)) else { break };
                    if let Some(image) = this.nav.thumbs.remove(&far) {
                        cx.drop_image(image, None);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // ---- panels ----

    pub fn panels(&mut self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let t = self.theme;
        let mut out = Vec::new();
        let tall = window.viewport_size().height.as_f32();
        if self.nav.contents {
            let here = self.place();
            let chapters = self.chapters();
            let current = chapters.iter().rposition(|c| c.2 <= here);
            let pdf = matches!(self.screen, Screen::Pdf(_));
            let empty = chapters.is_empty();
            let rows = chapters.into_iter().enumerate().map(|(i, (label, depth, item))| {
                let on = current == Some(i);
                div()
                    .id(("chapter", i))
                    .flex()
                    .gap_2()
                    .pl(px(10. + 16. * depth.min(4) as f32))
                    .pr(px(10.))
                    .py(px(7.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(t.sel).text_color(t.sel_ink).font_weight(FontWeight::MEDIUM))
                    .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                    .child(div().flex_1().min_w_0().child(label))
                    .when(pdf, |d| {
                        d.child(
                            div()
                                .flex_none()
                                .text_color(if on { t.sel_ink } else { t.ink3 })
                                .child((item + 1).to_string()),
                        )
                    })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.nav.contents = false;
                        this.jump(item);
                        cx.notify();
                    }))
            });
            out.push(
                sheet(t, 360.)
                    .id("toc")
                    .top(px(self.rail_top() + 12. - 40. + if pdf { 0. } else { 44. }))
                    .left(px(12.))
                    .max_h(px((tall - 170.).max(200.)))
                    .overflow_y_scroll()
                    .p(px(8.))
                    .children(rows)
                    .when(empty, |d| {
                        d.child(div().p(px(10.)).text_color(t.ink2).child(
                            "This file has no chapter list. The timeline and page numbers still work.",
                        ))
                    })
                    .arrive("toc-in", POPOVER)
                    .into_any_element(),
            );
        }
        if self.nav.help {
            const KEYS: [(&str, &str); 17] = [
                ("j  k", "Scroll"),
                ("d  u", "Half a page down, up"),
                ("h  l", "Previous, next page"),
                ("gg  G", "Start, end"),
                ("140G", "Go to page 140"),
                ("[  ]", "Previous, next chapter"),
                ("ma  'a", "Set mark a, go to mark a"),
                ("Ctrl O  Ctrl I", "Back, forward through jumps"),
                ("t", "Contents"),
                ("+  -", "Bigger, smaller"),
                ("w  f", "PDF: fit width, fit page"),
                ("o", "PDF: original colours"),
                ("s  S", "PDF: facing pages, shift the pairs"),
                ("c", "Change theme"),
                ("gt  gT", "Next, previous tab"),
                ("Esc", "Library, keeping the book open"),
                ("q", "Close the book"),
            ];
            let keys: Vec<(SharedString, SharedString)> = KEYS
                .iter()
                .map(|(k, what)| ((*k).into(), (*what).into()))
                .chain(self.plugin_keys().into_iter().map(|(k, what)| (k.into(), what.into())))
                .collect();
            let left = (window.viewport_size().width.as_f32() - 420.) / 2.;
            out.push(
                sheet(t, 420.)
                    .top(px(((tall - 140. - 30. * keys.len() as f32) / 2.).max(12.)))
                    .left(px(left))
                    .p(px(20.))
                    .child(div().mb(px(10.)).text_size(px(18.)).font_weight(FontWeight::BOLD).child("Keys"))
                    .children(keys.into_iter().map(|(keys, what)| {
                        div()
                            .flex()
                            .py(px(5.))
                            .child(div().w(px(140.)).font_weight(FontWeight::SEMIBOLD).child(keys))
                            .child(div().text_color(t.ink2).child(what))
                    }))
                    .arrive("keys-in", POPOVER)
                    .into_any_element(),
            );
        }
        let pending = format!("{}{}", self.nav.count, self.nav.prefix.map(String::from).unwrap_or_default());
        if !pending.is_empty() {
            out.push(
                div()
                    .absolute()
                    .bottom(px(16.))
                    .left(px(16.))
                    .px(px(12.))
                    .py(px(5.))
                    .rounded(px(6.))
                    .bg(t.sel)
                    .text_color(t.sel_ink)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(pending)
                    .into_any_element(),
            );
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::tick_step;

    #[test]
    fn ticks_stay_apart() {
        assert_eq!(tick_step(20, 700., 7.), 1);
        assert_eq!(tick_step(211, 700., 7.), 5);
        assert_eq!(tick_step(2000, 700., 56.), 200);
        assert_eq!(tick_step(0, 700., 7.), 1);
    }
}
