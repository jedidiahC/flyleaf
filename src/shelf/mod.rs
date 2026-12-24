//! The library screen.
mod band;
mod keys;
mod rail;
mod settings;
mod sidebar;
mod toolbar;

use crate::{
    app::Flyleaf,
    books::library::Format,
    ui::{motion::{Arrive, glide}, scroll::{wheel, wheel_layer}, widgets::count},
};
use gpui::{
    AnimationExt, AnyElement, ClickEvent, Context, Div, FontWeight, ListAlignment, ListState, ScrollEvent, Window, div, list,
    prelude::*, px,
};

const TOOLBAR: f32 = 72.;
/// As tall as the title bar, with its words level with Settings beside it.
const STATUS: f32 = 40.;
const MIN_COVER: f32 = 148.;
const GAP: f32 = 26.;

/// How the grid divides up the window.
pub struct Grid {
    inset: f32,
    cols: usize,
    cover: f32,
}

impl Grid {
    fn row(&self) -> f32 {
        self.cover * 1.5 + 48.
    }
}

fn size_label(bytes: u64) -> String {
    match bytes {
        0 => "empty".into(),
        1..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.),
    }
}

impl Flyleaf {
    fn grid(&self, window: &Window) -> Grid {
        let w = window.viewport_size().width.as_f32();
        let inset = if w < 1180. { 28. } else { 40. };
        let room = w - self.sidebar_width(window) - inset * 2.;
        let cols = (((room + GAP) / (MIN_COVER + GAP)) as usize).max(1);
        Grid { inset, cols, cover: ((room - GAP * (cols - 1) as f32) / cols as f32).floor() }
    }

    pub fn shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.welcome.is_some() {
            return self.welcome_view(window, cx);
        }

        let g = self.grid(window);
        let page = if self.galleries.guide {
            Some(self.guide_view(g.inset, window, cx))
        } else {
            self.gallery_view(g.inset, g.cols, g.cover, window, cx)
        };
        if let Some(page) = page {
            return div()
                .size_full()
                .flex()
                .child(self.sidebar(window, cx))
                .child(div().flex_1().min_w_0().h_full().child(page))
                .into_any_element();
        }
        let rows = self.shown.len().div_ceil(g.cols);
        // Item 0 is the continue-reading band, item 1 the toolbar's slot, then rows of covers.
        if self.grid_shape != (g.cols, self.shown.len()) {
            self.grid_shape = (g.cols, self.shown.len());
            self.grid = ListState::new(rows + 3, ListAlignment::Top, px(600.))
                .with_uniform_item_height(px(g.row()));
            self.grid_scroll.stop();
        }
        if self.grid_scroll.tick(&self.grid, cx.reduce_motion()) {
            window.request_animation_frame();
        }
        let stuck = self.grid.logical_scroll_top().item_ix >= 1;
        let toolbar = self.toolbar(&g, window, cx);
        let (resting, floating) = if stuck { (None, Some(toolbar)) } else { (Some(toolbar), None) };
        let mut resting = resting.map(|d| d.into_any_element());

        let band = self.folder.is_none() && self.format.is_none() && !self.searching(cx);
        let band = band.then(|| self.band(&g, window, cx)).flatten();
        // The rail starts under the toolbar, wherever the band has pushed it.
        let height = window.viewport_size().height.as_f32();
        let band_h = if band.is_none() { 0. } else if height < 760. { 280. } else { 328. };
        let scrolled = self.grid.logical_scroll_top().offset_in_item.as_f32();
        let rail_top = TOOLBAR + 4. + if stuck { 0. } else { (band_h - scrolled).max(0.) };
        let mut band = band.map(|b| b.into_any_element());
        let nothing = self.shown.is_empty().then(|| self.nothing(&g, cx));
        let mut nothing = nothing.map(|n| n.into_any_element());

        let (cover_w, inset) = (g.cover, g.inset);
        let this = cx.entity();
        // The list draws items lazily; single-use elements are handed over once.
        let cell = std::cell::RefCell::new((band.take(), resting.take(), nothing.take()));
        let items = list(self.grid.clone(), move |ix, _window, cx| match ix {
            0 => cell.borrow_mut().0.take().unwrap_or_else(|| div().h(px(0.)).into_any_element()),
            1 => cell
                .borrow_mut()
                .1
                .take()
                .unwrap_or_else(|| div().h(px(TOOLBAR)).into_any_element()),
            _ if ix == rows + 2 => {
                cell.borrow_mut().2.take().unwrap_or_else(|| div().h(px(24.)).into_any_element())
            }
            _ => this.update(cx, |this, cx| this.row(ix - 2, cover_w, inset, cx).into_any_element()),
        })
        .size_full();

        let rail = self.shown.len() >= 60 && height - 40. - STATUS - rail_top >= 330.;
        let status = self.status();
        div()
            .size_full()
            .flex()
            .child(self.sidebar(window, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(items)
                            .child(wheel_layer(cx.listener(|this, e: &ScrollEvent, _, cx| {
                                let by = wheel(e);
                                if by != 0. {
                                    this.grid_scroll.by(by);
                                    cx.stop_propagation();
                                    cx.notify();
                                }
                            })))
                            .when_some(floating, |d, bar| d.child(bar.absolute().top_0().left_0().right_0()))
                            .when(rail, |d| d.child(self.rail(&g, rail_top, cx))),
                    )
                    .child(status),
            )
            .into_any_element()
    }

    fn row(&mut self, row: usize, w: f32, inset: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let cols = self.grid_shape.0.max(1);
        let from = row * cols;
        let to = (from + cols).min(self.shown.len());
        let cells: Vec<_> = (from..to)
            .map(|slot| {
                let book = self.books[self.shown[slot]].clone();
                let art = self.book_cover(&book, w, cx);
                let progress = self.progress(&book).map(|p| p.percent());
                let format = if book.format == Format::Pdf { "PDF" } else { "EPUB" };
                let on = self.cursor == Some(slot);
                let caption = match (progress, &book.author) {
                    (Some(p), _) => format!("{p}% read"),
                    (None, Some(a)) => a.clone(),
                    (None, None) => format!("{format}, {}", size_label(book.size)),
                };
                div()
                    .id(("book", slot))
                    .w(px(w))
                    .flex()
                    .flex_col()
                    .justify_end()
                    .h(px(w * 1.5 + 30.))
                    .gap(px(10.))
                    .cursor_pointer()
                    .child(
                        div()
                            .relative()
                            .rounded(px(2.))
                            .child(art)
                            .when(on, |d| {
                                d.child(
                                    div()
                                        .absolute()
                                        .top(px(-6.))
                                        .left(px(-6.))
                                        .right(px(-6.))
                                        .bottom(px(-6.))
                                        .rounded(px(5.))
                                        .border_3()
                                        .border_color(t.ink),
                                )
                            })
                            .with_spring(
                                ("lift", slot),
                                glide(if self.hovered == Some(slot) { 1. } else { 0. }),
                                move |d, k| d.shadow(t.cover_lift(k)),
                            ),
                    )
                    .child(
                        div()
                            .h(px(20.))
                            .truncate()
                            .text_size(px(13.))
                            .text_color(t.ink3)
                            .child(caption),
                    )
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if *over {
                            this.hovered = Some(slot);
                        } else if this.hovered == Some(slot) {
                            this.hovered = None;
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.cursor = Some(slot);
                        this.open(book.clone(), cx)
                    }))
            })
            .collect();
        div().h(px(w * 1.5 + 48.)).px(px(inset)).flex().gap(px(GAP)).children(cells)
    }

    fn nothing(&self, g: &Grid, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = self.theme;
        let query = self.search.read(cx).text().to_string();
        let (head, body) = if query.is_empty() {
            ("Nothing here yet", "PDFs and EPUBs you put in this folder turn up here by themselves.".to_string())
        } else {
            (
                "No match",
                format!("Nothing matches \u{201c}{query}\u{201d}. Search looks at titles, authors and filenames. A shorter word often finds a badly named file."),
            )
        };
        let everywhere = !query.is_empty() && (self.folder.is_some() || self.format.is_some());
        div()
            .px(px(g.inset))
            .py(px(56.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.))
            .child(crate::ui::widgets::heading(head))
            .child(div().max_w(px(460.)).text_size(px(16.)).line_height(px(25.)).text_color(t.ink2).child(body))
            .when(everywhere, |d| {
                d.child(
                    div()
                        .id("everywhere")
                        .px_4()
                        .h(px(36.))
                        .flex()
                        .items_center()
                        .rounded(px(6.))
                        .bg(t.sel)
                        .text_color(t.sel_ink)
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .child(format!("Look in all {}", count(self.books.len())))
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.folder = None;
                            this.format = None;
                            this.refilter(cx);
                        })),
                )
            })
    }

    fn status(&self) -> impl IntoElement {
        let t = self.theme;
        let looking = self.hovered.or(self.cursor).and_then(|s| self.shown.get(s)).map(|&i| &self.books[i]);
        let said = self.said.as_ref().filter(|_| looking.is_none()).map(|s| s.0.clone());
        let left = match (looking, &self.notice) {
            (Some(b), _) => {
                let file = b.path.file_name().unwrap_or_default().to_string_lossy();
                format!("{}  \u{b7}  {file}", b.title).into()
            }
            (None, Some(notice)) => notice.clone(),
            (None, None) => said.clone().unwrap_or_else(|| count(self.books.len()).into()),
        };
        let line = div().min_w_0().truncate().child(left);
        div()
            .flex_none()
            .h(px(STATUS))
            .px(px(40.))
            .flex()
            .items_center()
            .border_t_1()
            .border_color(t.line)
            .text_size(px(13.))
            .text_color(t.ink2)
            .map(|d| match (said, &self.notice) {
                (Some(said), None) => d.child(line.text_color(t.ink).arrive(said, 240)),
                _ => d.child(line),
            })
    }
}
