//! The PDF reader: a desk with pages on it.
use crate::{
    app::{Flyleaf, Screen},
    books::{pdf::Opened, pixels::{self, Paper}},
    reader::timeline::RAIL,
    ui::{motion::{Arrive, VIEW, tip, within}, theme::Mode, widgets::icon_button},
};
use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, ListAlignment, ListOffset, ListState, RenderImage, ScrollEvent,
    SharedString, Task, Window, div, img, list, prelude::*, px, rgb,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, ops::Range, sync::Arc, time::Instant};

const ZOOMS: [f32; 11] = [0.5, 0.67, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 3.];
const PAGES_KEPT: usize = 12;
/// Points to pixels at 100%.
const SCALE: f32 = 96. / 72.;

/// Between two facing pages: a fold, not a gap.
const FOLD: f32 = 2.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Facing {
    #[default]
    Off,
    /// The cover stands alone, then 2 and 3 face each other, as in a printed book.
    Cover,
    /// 1 and 2 face each other, for files that lost their cover.
    Pairs,
}

/// How one PDF is set up. Remembered per book.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct View {
    pub zoom: Zoom,
    pub original: bool,
    pub facing: Facing,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Zoom {
    #[default]
    Width,
    Page,
    Fixed(f32),
}

type Look = (u32, Paper);

pub struct PdfReader {
    pub sizes: Vec<(f32, f32)>,
    pub outline: Vec<(SharedString, usize, usize)>,
    pub list: ListState,
    pub view: View,
    /// Where we last meant to go: tells the right page from the left when both are showing.
    aimed: usize,
    /// Zoom the list was last measured at.
    laid_out: f32,
    /// Top page as of the last frame; the list can't be asked while it draws.
    list_top: usize,
    drawn: HashMap<usize, (Look, Arc<RenderImage>)>,
    /// Pages being drawn. Dropping the task calls the drawing off.
    asked: HashMap<usize, (Look, Option<Task<()>>)>,
    /// Pages that have only just been drawn, and are fading in.
    fresh: HashMap<usize, Instant>,
}

impl PdfReader {
    pub fn new(pdf: Opened, at: usize, view: View) -> Self {
        let sizes = pdf.sizes;
        let outline = pdf.outline.into_iter().map(|(t, d, p)| (t.into(), d, p)).collect();
        let at = at.min(sizes.len() - 1);
        let mut this = Self {
            sizes,
            outline,
            list: ListState::new(0, ListAlignment::Top, px(500.)),
            view,
            aimed: at,
            laid_out: 0.,
            list_top: at,
            drawn: HashMap::new(),
            asked: HashMap::new(),
            fresh: HashMap::new(),
        };
        this.set_facing(view.facing);
        this
    }

    // ---- rows: what the list scrolls through is a page, or two side by side ----

    pub fn row_of(&self, page: usize) -> usize {
        match self.view.facing {
            Facing::Off => page,
            Facing::Cover => page.div_ceil(2),
            Facing::Pairs => page / 2,
        }
    }

    pub fn pages_in(&self, row: usize) -> Range<usize> {
        let r = match self.view.facing {
            Facing::Off => row..row + 1,
            Facing::Cover if row == 0 => 0..1,
            Facing::Cover => row * 2 - 1..row * 2 + 1,
            Facing::Pairs => row * 2..row * 2 + 2,
        };
        r.start.min(self.sizes.len() - 1)..r.end.min(self.sizes.len())
    }

    fn rows(&self) -> usize {
        self.row_of(self.sizes.len() - 1) + 1
    }

    /// Row size in points. A page on its own still leaves room for the one it would face.
    fn row_size(&self, row: usize) -> (f32, f32) {
        let pages = &self.sizes[self.pages_in(row)];
        let h = pages.iter().fold(0f32, |m, s| m.max(s.1));
        let w = pages.iter().map(|s| s.0).sum::<f32>();
        (if self.view.facing != Facing::Off && pages.len() == 1 { w * 2. } else { w }, h)
    }

    pub fn set_facing(&mut self, facing: Facing) {
        let page = if self.list.item_count() == 0 { self.aimed } else { self.current() };
        self.view.facing = facing;
        self.list = ListState::new(self.rows(), ListAlignment::Top, px(500.));
        self.laid_out = 0.;
        self.go(page);
    }

    /// Where the window is, in pages, so it still means something if the rows change.
    pub fn top(&self) -> ListOffset {
        let top = self.list.logical_scroll_top();
        let row = top.item_ix.min(self.rows() - 1);
        let page = if self.row_of(self.aimed) == row { self.aimed } else { self.pages_in(row).start };
        ListOffset { item_ix: page, ..top }
    }

    pub fn scroll_top(&mut self, top: ListOffset) {
        self.aimed = top.item_ix.min(self.sizes.len() - 1);
        self.list.scroll_to(ListOffset { item_ix: self.row_of(self.aimed), ..top });
    }

    pub fn turn(&mut self, by: isize) {
        let row = self.row_of(self.current()).saturating_add_signed(by).min(self.rows() - 1);
        self.go(self.pages_in(row).start);
    }

    /// Put away while another tab is in front: keep only the pages you'd see first.
    pub fn rest(&mut self, cx: &mut Context<Flyleaf>) {
        self.asked.clear();
        let here = self.current();
        let far: Vec<usize> = self.drawn.keys().copied().filter(|p| p.abs_diff(here) > 1).collect();
        for p in far {
            if let Some((_, image)) = self.drawn.remove(&p) {
                cx.drop_image(image, None);
            }
        }
    }

    pub fn current(&self) -> usize {
        let top = self.list.logical_scroll_top();
        // Past the middle of a page, you're reading the next one.
        let last = self.rows() - 1;
        let row = top.item_ix.min(last);
        let half = self.row_size(row).1 * SCALE * self.laid_out / 2.;
        let row = (row + (half > 0. && top.offset_in_item.as_f32() > half) as usize).min(last);
        if self.row_of(self.aimed) == row { self.aimed } else { self.pages_in(row).start }
    }

    pub fn release(self, cx: &mut Context<Flyleaf>) {
        for (_, (_, image)) in self.drawn {
            cx.drop_image(image, None);
        }
    }

    fn scale(&self, window: &Window) -> f32 {
        let pane = window.viewport_size();
        let (w, h) = self.row_size(self.row_of(self.current()));
        let width = (pane.width.as_f32() - RAIL - 56.) / (w * SCALE);
        match self.view.zoom {
            Zoom::Fixed(z) => z,
            Zoom::Width => width.min(1.45),
            Zoom::Page => width.min((pane.height.as_f32() - 92. - 48.) / (h * SCALE)),
        }
    }

    pub fn go(&mut self, page: usize) {
        self.scroll_top(ListOffset { item_ix: page, offset_in_item: px(0.) });
    }
}

impl Flyleaf {
    fn pdf(&mut self) -> Option<&mut PdfReader> {
        match &mut self.screen {
            Screen::Pdf(r) => Some(r),
            _ => None,
        }
    }

    pub fn pdf_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let timeline = self.timeline(window, cx);
        let plugins = self.plugin_buttons(t.desk_ink, t.desk_line, cx);
        let Some(r) = self.pdf() else { return div().into_any_element() };
        let scale = r.scale(window);
        if scale != r.laid_out {
            // Keep the same spot on the page under your eyes while the size changes.
            let mut top = r.list.logical_scroll_top();
            if r.laid_out > 0. {
                top.offset_in_item = top.offset_in_item * (scale / r.laid_out);
            }
            let typical = r.sizes[0].1 * SCALE * scale + 20.;
            r.list = ListState::new(r.rows(), ListAlignment::Top, px(500.))
                .with_uniform_item_height(px(typical));
            r.list.scroll_to(top);
            r.laid_out = scale;
        }
        let (page, pages) = (r.current(), r.sizes.len());
        r.list_top = page;
        let showing = r.pages_in(r.row_of(page));
        let place = if showing.len() > 1 {
            format!("{}\u{2013}{} of {pages}", showing.start + 1, showing.end)
        } else {
            format!("{} of {pages}", page + 1)
        };
        let widest = (0..r.rows()).fold(0f32, |m, row| m.max(r.row_size(row).0)) * SCALE * scale + 48.;
        let (list_state, zoom, original) = (r.list.clone(), r.view.zoom, r.view.original);
        let facing = r.view.facing;
        let device = window.scale_factor();
        let this = cx.entity();
        let pages_list = list(list_state, move |ix, _, cx| {
            this.update(cx, |this, cx| this.pdf_row(ix, scale, device, cx))
        })
        .size_full();

        let hover = t.desk_line;
        let button = |id, icon, what: &'static str, key: &'static str| {
            icon_button(id, icon, t.desk_ink, hover).tooltip(tip(what, key, t))
        };
        let fit = if zoom == Zoom::Width { "Fit width" } else if zoom == Zoom::Page { "Fit page" } else { "" };
        let label = if fit.is_empty() { format!("{:.0}%", scale * 100.) } else { fit.to_string() };
        let pane = window.viewport_size().width.as_f32() - RAIL;
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.desk)
            .text_color(t.desk_ink)
            .child(
                div()
                    .flex_none()
                    .h(px(52.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .bg(t.desk2)
                    .border_b_1()
                    .border_color(t.desk_line)
                    .child(div().flex_1().child(button("contents", "\u{E700}", "Contents", "t").on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.nav.contents = !this.nav.contents;
                            cx.notify();
                        },
                    ))))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(button("prev", "\u{E70E}", "Previous page", "h").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                                this.pdf_key("pageup", false, w, cx);
                                cx.notify();
                            })))
                            .child(
                                div()
                                    .px_2()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(place),
                            )
                            .child(button("next", "\u{E70D}", "Next page", "l").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                                this.pdf_key("pagedown", false, w, cx);
                                cx.notify();
                            }))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .items_center()
                            .justify_end()
                            .gap_1()
                            .children(plugins)
                            .child(
                                button(
                                    "facing",
                                    if facing == Facing::Off { "\u{E7C3}" } else { "\u{E89A}" },
                                    if facing == Facing::Off { "Facing pages" } else { "Single pages" },
                                    "s",
                                )
                                    .when(facing != Facing::Off, |d| d.bg(hover))
                                    .on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                                        this.pdf_key("s", false, w, cx);
                                        cx.notify();
                                    })),
                            )
                            .child(button("out", "\u{E738}", "Zoom out", "-").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                                this.pdf_key("-", false, w, cx);
                                cx.notify();
                            })))
                            .child(
                                div()
                                    .id("fit")
                                    .w(px(76.))
                                    .h(px(32.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.))
                                    .text_size(px(13.))
                                    .cursor_pointer()
                                    .hover(move |s| s.bg(hover))
                                    .child(label)
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        if let Some(r) = this.pdf() {
                                            let width = r.view.zoom == Zoom::Width;
                                            r.view.zoom = if width { Zoom::Page } else { Zoom::Width };
                                        }
                                        this.remember_place();
                                        cx.notify();
                                    })),
                            )
                            .child(button("in", "\u{E710}", "Zoom in", "+").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                                this.pdf_key("+", false, w, cx);
                                cx.notify();
                            })))
                            .when(t.mode != Mode::Day, |d| {
                                d.child(
                                    div()
                                        .id("paper")
                                        .px_3()
                                        .h(px(32.))
                                        .flex()
                                        .items_center()
                                        .rounded(px(6.))
                                        .text_size(px(13.))
                                        .cursor_pointer()
                                        .hover(move |s| s.bg(hover))
                                        .child(if original { "Original colours" } else { "Paper matches theme" })
                                        .on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                                            this.pdf_key("o", false, w, cx);
                                            cx.notify();
                                        })),
                                )
                            }),
                    ),
            )
            .child(
                div().flex_1().min_h_0().w_full().flex().child(
                div()
                    .id("desk")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_x_scroll()
                    .on_scroll(cx.listener(|this, e: &ScrollEvent, w, cx| {
                        if e.modifiers.control {
                            let up = e.delta.pixel_delta(px(20.)).y > px(0.);
                            this.pdf_key(if up { "+" } else { "-" }, false, w, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .child(div().h_full().w(px(pane.max(widest))).child(pages_list)),
                )
                .child(timeline),
            )
            .into_any_element()
    }

    fn pdf_row(&mut self, row: usize, scale: f32, device: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(r) = self.pdf() else { return div().into_any_element() };
        let pages = r.pages_in(row);
        let sheets: Vec<_> = pages.map(|p| self.pdf_page(p, scale, device, cx)).collect();
        div()
            .w_full()
            .flex()
            .justify_center()
            .items_start()
            .gap(px(FOLD))
            .pt(px(if row == 0 { 24. } else { 0. }))
            .pb(px(20.))
            .children(sheets)
            .into_any_element()
    }

    fn pdf_page(&mut self, ix: usize, scale: f32, device: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let (engine, doc) = (self.engine.clone(), self.doc());
        let Some(r) = self.pdf() else { return div().into_any_element() };
        let (w, h) = (r.sizes[ix].0 * SCALE * scale, r.sizes[ix].1 * SCALE * scale);
        let paper = match t.mode {
            _ if r.view.original => Paper::White,
            Mode::Day => Paper::White,
            Mode::Dusk => Paper::Dim,
            Mode::Night => Paper::Dark,
        };
        let look = (((w * device).round() as u32).clamp(1, 6000), paper);
        let have = r.drawn.get(&ix).map(|(l, image)| (*l, image.clone()));
        let r_fresh = r.fresh.get(&ix).is_some_and(|at| within(*at, VIEW));
        if have.as_ref().map(|h| h.0) != Some(look) && r.asked.get(&ix).map(|a| a.0) != Some(look) {
            let job = cx.background_executor().spawn(async move {
                let mut bitmap = engine.page(doc, ix, look.0).await?;
                pixels::apply_paper(&mut bitmap, look.1);
                anyhow::Ok(pixels::to_render(bitmap))
            });
            let book = self.book.as_ref().map(|b| b.key());
            let task = cx.spawn(async move |this, cx| {
                let result = job.await;
                this.update(cx, |this, cx| {
                    if this.book.as_ref().map(|b| b.key()) != book {
                        return;
                    }
                    let Some(r) = this.pdf() else { return };
                    // Zoomed again while this was drawing: a newer one is on its way.
                    if r.asked.get(&ix).map(|a| a.0) != Some(look) {
                        return;
                    }
                    if let Some((_, Some(done))) = r.asked.remove(&ix) {
                        done.detach();
                    }
                    let mut old = Vec::new();
                    match result {
                        Ok(Some(image)) => {
                            let had = r.drawn.insert(ix, (look, image));
                            if had.is_none() {
                                r.fresh.retain(|_, at| within(*at, VIEW));
                                r.fresh.insert(ix, Instant::now());
                            }
                            old.extend(had.map(|o| o.1));
                        }
                        Ok(None) => {}
                        // Leave it marked as asked, or a bad page would retry on every frame.
                        Err(e) => {
                            eprintln!("page {}: {e:#}", ix + 1);
                            r.asked.insert(ix, (look, None));
                        }
                    }
                    let here = r.top().item_ix;
                    while r.drawn.len() > PAGES_KEPT {
                        let Some(&far) = r.drawn.keys().max_by_key(|k| k.abs_diff(here)) else { break };
                        old.extend(r.drawn.remove(&far).map(|o| o.1));
                    }
                    for image in old {
                        cx.drop_image(image, None);
                    }
                    cx.notify();
                })
                .ok();
            });
            if let Some(r) = self.pdf() {
                r.asked.insert(ix, (look, Some(task)));
                // Flicking through fast: don't draw pages that have already gone by.
                let here = r.list_top;
                r.asked.retain(|p, a| a.1.is_none() || p.abs_diff(here) <= 6);
            }
        }
        let fresh = r_fresh && !cx.reduce_motion();
        let blank = match paper {
            Paper::White => rgb(0xFFFFFF),
            Paper::Dim => rgb(0xDAD7D1),
            Paper::Dark => rgb(0x1D1D20),
        };
        div()
            .flex_none()
            .w(px(w))
            .h(px(h))
            .bg(blank)
            .shadow(t.page_shadow())
            .when_some(have, |d, (_, image)| {
                let page = img(image).size_full();
                if fresh { d.child(page.arrive(("page", ix), VIEW)) } else { d.child(page) }
            })
            .into_any_element()
    }

    pub fn pdf_key(&mut self, key: &str, shift: bool, window: &mut Window, _cx: &mut Context<Self>) -> bool {
        let screen = window.viewport_size().height.as_f32() - 92.;
        let Some(r) = self.pdf() else { return false };
        let scale = r.scale(window);
        let before = r.view;
        match key {
            "space" => r.list.scroll_by(px(if shift { -1. } else { 1. } * (screen - 60.))),
            "down" => r.list.scroll_by(px(80.)),
            "up" => r.list.scroll_by(px(-80.)),
            "pagedown" | "right" => r.turn(1),
            "pageup" | "left" => r.turn(-1),
            "home" => r.go(0),
            "end" => r.go(usize::MAX),
            "w" => r.view.zoom = Zoom::Width,
            "f" => r.view.zoom = Zoom::Page,
            "+" | "=" => {
                r.view.zoom = Zoom::Fixed(ZOOMS.into_iter().find(|z| *z > scale + 0.01).unwrap_or(3.));
            }
            "-" => {
                r.view.zoom = Zoom::Fixed(ZOOMS.into_iter().rev().find(|z| *z < scale - 0.01).unwrap_or(0.5));
            }
            "o" => r.view.original = !r.view.original,
            // The cover throws the pairing off in some scans; Shift moves it along by one.
            "s" if shift => r.set_facing(if r.view.facing == Facing::Cover { Facing::Pairs } else { Facing::Cover }),
            "s" if r.view.facing == Facing::Off => {
                r.set_facing(Facing::Cover);
                // Two pages at full width would each be half a screenful too tall.
                if r.view.zoom == Zoom::Width {
                    r.view.zoom = Zoom::Page;
                }
            }
            "s" => {
                r.set_facing(Facing::Off);
                if r.view.zoom == Zoom::Page {
                    r.view.zoom = Zoom::Width;
                }
            }
            _ => return false,
        }
        if r.view != before {
            self.remember_place();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_pages_pair_up() {
        let pdf = |n| Opened { sizes: vec![(400., 600.); n], outline: Vec::new() };
        let view = |facing| View { facing, ..Default::default() };
        let mut r = PdfReader::new(pdf(6), 0, view(Facing::Cover));
        assert_eq!((0..r.rows()).map(|i| r.pages_in(i)).collect::<Vec<_>>(), [0..1, 1..3, 3..5, 5..6]);
        assert!((0..6).all(|p| r.pages_in(r.row_of(p)).contains(&p)));
        // Aiming at the right-hand page still counts as being there, and turning leaves the spread.
        r.go(2);
        assert_eq!(r.current(), 2);
        r.turn(1);
        assert_eq!(r.current(), 3);
        r.set_facing(Facing::Off);
        assert_eq!((r.current(), r.rows()), (3, 6));
        r.set_facing(Facing::Pairs);
        assert_eq!((r.rows(), r.pages_in(1)), (3, 2..4));
        assert_eq!(PdfReader::new(pdf(1), 9, view(Facing::Pairs)).pages_in(0), 0..1);
    }
}
