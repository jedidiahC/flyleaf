//! The PDF reader: a desk with pages on it.
use crate::{
    app::{Flyleaf, Screen},
    books::{pdf::Opened, pixels::{self, Paper}},
    reader::timeline::RAIL,
    ui::{icons, motion::{Arrive, VIEW, tip, within}, scroll::{Scroller, wheel_layer, wheel_zoom}, theme::Mode, widgets::icon_button},
};
use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, ListAlignment, ListOffset, ListState, PinchEvent, RenderImage,
    ScrollEvent, SharedString, Task, Window, div, img, list, prelude::*, px, rgb,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, ops::Range, sync::Arc, time::{Duration, Instant}};

const ZOOMS: [f32; 11] = [0.5, 0.67, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 3.];
const PAGES_KEPT: usize = 12;
/// Points to pixels at 100%.
const SCALE: f32 = 96. / 72.;

/// Between two facing pages: a fold, not a gap.
const FOLD: f32 = 2.;
/// Under each row, and above the first.
const GAP: f32 = 20.;
const EDGE: f32 = 24.;
/// Page turns closer together than this are a key held down.
const RIFFLE: Duration = Duration::from_millis(110);
/// Off the middle by less than this much of the window counts as aiming for it.
const NEARLY: f32 = 0.2;
/// The wheel is a blunter thing: it stops short, or runs past, by more.
const NEARLY_WHEEL: f32 = 0.35;
/// Still for this long counts as having stopped.
const PAUSE: Duration = Duration::from_millis(130);
/// Longer, when the wheel has slipped off a page: slow notches in a row are someone moving on.
const SECOND_THOUGHTS: Duration = Duration::from_millis(350);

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
    /// When a page was last turned.
    turned: Option<Instant>,
    /// Height the pages have to sit in.
    pane: f32,
    /// How far down the desk we last came to rest, whether you've scrolled since, and when that stopped.
    rested: f32,
    roving: bool,
    wheeled: bool,
    quiet: Option<Instant>,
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
            turned: None,
            pane: 0.,
            rested: 0.,
            roving: false,
            wheeled: false,
            quiet: None,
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
        let row = self.row_of(self.aimed);
        self.list.scroll_to(if top.offset_in_item == px(0.) {
            self.rest_offset(row)
        } else {
            ListOffset { item_ix: row, ..top }
        });
    }

    pub fn turn(&mut self, by: isize) {
        let row = self.row_of(self.current()).saturating_add_signed(by).min(self.rows() - 1);
        self.go(self.pages_in(row).start);
    }

    // ---- where a page comes to rest: in the middle, if it fits ----

    /// Space above and below a row's pages when they sit in the middle of the window.
    /// None if they don't fit, or are so small that several rows show at once.
    fn margin(&self, row: usize) -> Option<f32> {
        let h = self.row_size(row).1 * SCALE * self.laid_out;
        (h > 0. && h <= self.pane && h > self.pane / 2.).then(|| (self.pane - h) / 2.)
    }

    /// Room above and below a row's pages. The first and last need enough to reach the middle.
    fn pads(&self, row: usize) -> (f32, f32) {
        let margin = self.margin(row).unwrap_or(0.);
        let above = if row == 0 { EDGE.max(margin) } else { 0. };
        (above, if row + 1 == self.rows() { GAP.max(margin) } else { GAP })
    }

    fn row_tall(&self, row: usize) -> f32 {
        let (above, below) = self.pads(row);
        above + self.row_size(row).1 * SCALE * self.laid_out + below
    }

    fn row_top(&self, row: usize) -> f32 {
        (0..row).map(|r| self.row_tall(r)).sum()
    }

    /// How far down the desk the window is.
    fn depth(&self) -> f32 {
        let top = self.list.logical_scroll_top();
        self.row_top(top.item_ix.min(self.rows())) + top.offset_in_item.as_f32()
    }

    /// How far down the window should be to show this row at its best.
    fn rest_depth(&self, row: usize) -> f32 {
        let top = self.row_top(row);
        self.margin(row).map_or(top, |m| (top + self.pads(row).0 - m).max(0.))
    }

    /// The same, as the list wants it. In the middle, a row starts below the end of the one before.
    fn rest_offset(&self, row: usize) -> ListOffset {
        let depth = self.rest_depth(row);
        let (mut ix, mut top) = (row, self.row_top(row));
        while top > depth && ix > 0 {
            ix -= 1;
            top -= self.row_tall(ix);
        }
        ListOffset { item_ix: ix, offset_in_item: px((depth - top).max(0.)) }
    }

    /// The row in the middle right now, give or take, and how far off it is.
    fn nearest(&self) -> Option<(usize, f32)> {
        if self.laid_out == 0. {
            return None;
        }
        let depth = self.depth();
        let top = self.list.logical_scroll_top().item_ix;
        (top..self.rows().min(top + 4))
            .filter(|row| self.margin(*row).is_some())
            .map(|row| (row, self.rest_depth(row) - depth))
            .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
    }

    fn centred(&self) -> Option<usize> {
        self.nearest().filter(|n| n.1.abs() < 1.5).map(|n| n.0)
    }

    /// Slide to a row from wherever we are.
    fn head_for(&self, row: usize, scroll: &mut Scroller) {
        scroll.to(row, self.rest_offset(row), self.rest_depth(row) - self.depth());
    }

    /// Stopped with a page almost in the middle? Help it the rest of the way. A key that steps off a
    /// page means it, so that's left alone; the wheel slips, so it's brought back after a longer wait.
    /// True while waiting to see whether you've really stopped.
    fn nudge(&mut self, scroll: &mut Scroller) -> bool {
        if scroll.moving() {
            if scroll.target().is_none() {
                (self.roving, self.wheeled) = (true, scroll.wheeled());
            }
            self.quiet = None;
            return false;
        }
        let depth = self.depth();
        if !std::mem::take(&mut self.roving) {
            self.rested = depth;
            return false;
        }
        let nearly = if self.wheeled { NEARLY_WHEEL } else { NEARLY };
        let aim = self.nearest().filter(|(_, off)| (1.0..=self.pane * nearly).contains(&off.abs()));
        let leaving = aim.is_some_and(|(_, off)| off.abs() >= (depth + off - self.rested).abs());
        let pause = if leaving && self.wheeled { SECOND_THOUGHTS } else { PAUSE };
        if self.quiet.get_or_insert_with(Instant::now).elapsed() < pause {
            self.roving = true;
            return true;
        }
        self.rested = depth;
        if let Some((row, off)) = aim
            && (self.wheeled || !leaving)
        {
            self.rested = depth + off;
            scroll.nudge(row, self.rest_offset(row), off);
        }
        false
    }

    /// Turn pages by sliding there. Turning again on the way counts from the page you're heading for.
    pub fn glide(&mut self, by: isize, scroll: &mut Scroller) {
        let from = scroll.target().unwrap_or_else(|| self.row_of(self.current()));
        let row = from.saturating_add_signed(by).min(self.rows() - 1);
        let riffling = self.turned.replace(Instant::now()).is_some_and(|at| at.elapsed() < RIFFLE);
        // Too fast to slide: flip, so every frame shows a whole page.
        if riffling || self.laid_out == 0. {
            scroll.stop();
            return self.go(self.pages_in(row).start);
        }
        // Far off, skip to its neighbour and slide the last page only.
        let here = self.row_of(self.current());
        if row.abs_diff(here) > 2 {
            self.go(self.pages_in(if row > here { row - 1 } else { row + 1 }).start);
            scroll.settle(1.);
        }
        self.head_for(row, scroll);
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
        if let Some(row) = self.centred() {
            return if self.row_of(self.aimed) == row { self.aimed } else { self.pages_in(row).start };
        }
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
        let Screen::Pdf(r) = &mut self.screen else { return div().into_any_element() };
        let scale = r.scale(window);
        let pane = window.viewport_size().height.as_f32() - 92.;
        let was = r.laid_out;
        if scale != was || pane != r.pane {
            // Keep the same spot on the page under your eyes while the size changes.
            let mut top = r.list.logical_scroll_top();
            let page = r.current();
            let whole = was == 0. || r.view.zoom == Zoom::Page || r.centred().is_some();
            if was > 0. {
                top.offset_in_item *= scale / was;
            }
            let typical = r.sizes[0].1 * SCALE * scale + GAP;
            r.list = ListState::new(r.rows(), ListAlignment::Top, px(500.))
                .with_uniform_item_height(px(typical));
            r.list.scroll_to(top);
            (r.laid_out, r.pane) = (scale, pane);
            let scroll = &mut self.nav.scroll;
            if was == 0. {
                scroll.stop();
            } else {
                scroll.settle(scale / was);
            }
            if let Some(row) = scroll.target() {
                if scroll.nudging() {
                    scroll.stop();
                    r.go(r.pages_in(row).start);
                } else {
                    r.head_for(row, scroll);
                }
            } else if whole && !scroll.moving() {
                r.go(page);
            }
        }
        self.glide_on(window, cx);
        // Nothing moves on its own when the system asks for stillness.
        if !cx.reduce_motion()
            && let Screen::Pdf(r) = &mut self.screen
            && (r.nudge(&mut self.nav.scroll) || self.nav.scroll.moving())
        {
            window.request_animation_frame();
        }
        let timeline = self.timeline(window, cx);
        let plugins = self.plugin_buttons(t.desk_ink, t.desk_line, cx);
        let Some(r) = self.pdf() else { return div().into_any_element() };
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
                    .child(div().flex_1().child(button("contents", icons::CONTENTS, "Contents", "t").on_click(cx.listener(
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
                            .child(button("prev", icons::UP, "Previous page", "h").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                                this.pdf_key("pageup", false, w, cx);
                                cx.notify();
                            })))
                            .child(
                                div()
                                    .px_2()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(place),
                            )
                            .child(button("next", icons::DOWN, "Next page", "l").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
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
                                    if facing == Facing::Off { icons::ONE_PAGE } else { icons::TWO_PAGES },
                                    if facing == Facing::Off { "Facing pages" } else { "Single pages" },
                                    "s",
                                )
                                    .when(facing != Facing::Off, |d| d.bg(hover))
                                    .on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                                        this.pdf_key("s", false, w, cx);
                                        cx.notify();
                                    })),
                            )
                            .child(button("out", icons::SUBTRACT, "Zoom out", "-").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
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
                            .child(button("in", icons::ADD, "Zoom in", "+").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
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
                    .child(div().relative().h_full().w(px(pane.max(widest))).child(pages_list).child(wheel_layer(
                        cx.listener(|this, e: &ScrollEvent, w, cx| {
                            if e.modifiers.secondary(cx) {
                                this.zoom_by(wheel_zoom(e), w);
                            } else if !this.nav.scroll.wheel(e) {
                                return;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ).on_pinch(cx.listener(|this, e: &PinchEvent, w, cx| {
                        // About as far as one step goes, so the page keeps up with your fingers.
                        this.zoom_by(e.delta / 0.15, w);
                        cx.stop_propagation();
                        cx.notify();
                    })))),
                )
                .child(timeline),
            )
            .into_any_element()
    }

    fn pdf_row(&mut self, row: usize, scale: f32, device: f32, cx: &mut Context<Self>) -> AnyElement {
        let Some(r) = self.pdf() else { return div().into_any_element() };
        let (above, below) = r.pads(row);
        let pages = r.pages_in(row);
        let sheets: Vec<_> = pages.map(|p| self.pdf_page(p, scale, device, cx)).collect();
        div()
            .w_full()
            .flex()
            .justify_center()
            .items_start()
            .gap(px(FOLD))
            .pt(px(above))
            .pb(px(below))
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

    pub fn pdf_key(&mut self, key: &str, shift: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let screen = window.viewport_size().height.as_f32() - 92.;
        match key {
            "space" => self.nav.scroll.by(if shift { -1. } else { 1. } * (screen - 60.)),
            "down" => self.nav.scroll.by(80.),
            "up" => self.nav.scroll.by(-80.),
            "pagedown" | "right" => self.turn(1, screen, cx.reduce_motion()),
            "pageup" | "left" => self.turn(-1, screen, cx.reduce_motion()),
            _ => return self.pdf_set(key, shift, window),
        }
        true
    }

    /// Zoom in, or out if it's negative. Parts of a step add up until there's a whole one.
    fn zoom_by(&mut self, steps: f32, window: &Window) {
        self.nav.zooming += steps;
        while self.nav.zooming.abs() >= 1. {
            let step = self.nav.zooming.signum();
            self.nav.zooming -= step;
            self.pdf_set(if step > 0. { "+" } else { "-" }, false, window);
        }
    }

    /// The keys that go to an end, or change how the pages are set out.
    fn pdf_set(&mut self, key: &str, shift: bool, window: &Window) -> bool {
        if matches!(key, "home" | "end") {
            self.nav.scroll.stop();
        }
        let Some(r) = self.pdf() else { return false };
        let scale = r.scale(window);
        let before = r.view;
        match key {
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

    #[test]
    fn turning_again_counts_from_where_you_were_heading() {
        let pdf = Opened { sizes: vec![(400., 600.); 40], outline: Vec::new() };
        let mut r = PdfReader::new(pdf, 0, View::default());
        r.laid_out = 1.;
        let mut scroll = Scroller::default();
        r.glide(1, &mut scroll);
        r.turned = None;
        r.glide(1, &mut scroll);
        assert_eq!((r.current(), scroll.target()), (0, Some(2)));
        // Too far to slide the whole way: start from next door.
        r.turned = None;
        r.glide(20, &mut scroll);
        assert_eq!((r.current(), scroll.target()), (21, Some(22)));
        // Held down: straight there, still counting from where it was going.
        r.glide(1, &mut scroll);
        assert_eq!((r.current(), scroll.target()), (23, None));
        r.turned = None;
        r.glide(isize::MAX, &mut scroll);
        assert_eq!(scroll.target(), Some(39));
    }

    /// Scroll as far as asked, wait, and say which row it was nudged to.
    fn wander(r: &mut PdfReader, by: f32, wheel: bool) -> Option<usize> {
        let mut scroll = Scroller::default();
        r.nudge(&mut scroll);
        if wheel { scroll.by_wheel(by) } else { scroll.by(by) }
        r.nudge(&mut scroll);
        scroll.stop();
        r.list.scroll_by(px(by));
        assert!(r.nudge(&mut scroll));
        r.quiet = Instant::now().checked_sub(SECOND_THOUGHTS);
        r.nudge(&mut scroll);
        scroll.target()
    }

    #[test]
    fn pages_settle_in_the_middle() {
        let mut r = PdfReader::new(Opened { sizes: vec![(400., 600.); 9], outline: Vec::new() }, 0, View::default());
        // Pages 800 tall in a window of 900: 50 above and below.
        (r.laid_out, r.pane) = (1., 900.);
        r.list = ListState::new(9, ListAlignment::Top, px(500.)).with_uniform_item_height(px(820.));
        for page in 0..9 {
            r.go(page);
            assert_eq!((r.current(), r.centred()), (page, Some(page)));
        }
        r.go(3);
        let top = r.list.logical_scroll_top();
        assert_eq!((top.item_ix, top.offset_in_item), (2, px(770.)));
        // Setting off isn't aiming, however small the step.
        assert_eq!(wander(&mut r, 80., false), None);
        assert_eq!(wander(&mut r, 80., false), None);
        // Nearly at the next one, short of it or just past.
        assert_eq!(wander(&mut r, 560., false), Some(4));
        r.go(3);
        assert_eq!(wander(&mut r, 900., false), Some(4));
        r.go(3);
        assert_eq!(wander(&mut r, 400., false), None);
        // The wheel is caught from further out, short or past, up or down, and brought back if it
        // slips off a page. Halfway between two, it's left alone.
        for (by, key, wheel) in [
            (560., None, Some(4)),
            (1080., None, Some(4)),
            (-560., None, Some(2)),
            (-1080., None, Some(2)),
            (60., None, Some(3)),
            (300., None, Some(3)),
            (-300., None, Some(3)),
            (400., None, None),
        ] {
            for (wheeled, expect) in [(false, key), (true, wheel)] {
                r.go(3);
                assert_eq!(wander(&mut r, by, wheeled), expect, "{by} {wheeled}");
            }
        }
        // Too tall to fit: tops line up as before, and nothing is nudged.
        r.pane = 700.;
        r.go(3);
        assert_eq!(r.list.logical_scroll_top().item_ix, 3);
        assert_eq!(wander(&mut r, 780., false), None);
    }
}
