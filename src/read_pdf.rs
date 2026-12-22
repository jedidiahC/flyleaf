//! The PDF reader: a desk with pages on it.
use crate::{
    app::{Folio, Screen, icon_button},
    pixels::{self, Paper},
    theme::Mode,
};
use gpui::{
    AnyElement, ClickEvent, Context, FontWeight, ListAlignment, ListOffset, ListState,
    RenderImage, Rgba, ScrollEvent, Window, div, img, list, prelude::*, px, relative, rgb,
};
use std::{collections::HashMap, sync::Arc};

const ZOOMS: [f32; 11] = [0.5, 0.67, 0.8, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 3.];
const PAGES_KEPT: usize = 12;
/// Points to pixels at 100%.
const SCALE: f32 = 96. / 72.;

#[derive(Clone, Copy, PartialEq)]
pub enum Zoom {
    Width,
    Page,
    Fixed(f32),
}

type Look = (u32, Paper);

pub struct PdfReader {
    sizes: Vec<(f32, f32)>,
    list: ListState,
    zoom: Zoom,
    original: bool,
    /// Zoom the list was last measured at.
    laid_out: f32,
    drawn: HashMap<usize, (Look, Arc<RenderImage>)>,
    asked: HashMap<usize, Look>,
}

impl PdfReader {
    pub fn new(sizes: Vec<(f32, f32)>, at: usize) -> Self {
        let list = ListState::new(sizes.len(), ListAlignment::Top, px(500.));
        list.scroll_to(ListOffset { item_ix: at.min(sizes.len() - 1), offset_in_item: px(0.) });
        Self {
            sizes,
            list,
            zoom: Zoom::Width,
            original: false,
            laid_out: 0.,
            drawn: HashMap::new(),
            asked: HashMap::new(),
        }
    }

    pub fn current(&self) -> usize {
        let top = self.list.logical_scroll_top();
        // Past the middle of a page, you're reading the next one.
        let half = self.sizes.get(top.item_ix).map_or(0., |s| s.1 * SCALE * self.laid_out / 2.);
        (top.item_ix + (half > 0. && top.offset_in_item.as_f32() > half) as usize).min(self.sizes.len() - 1)
    }

    pub fn release(self, cx: &mut Context<Folio>) {
        for (_, (_, image)) in self.drawn {
            cx.drop_image(image, None);
        }
    }

    fn scale(&self, window: &Window) -> f32 {
        let pane = window.viewport_size();
        let (w, h) = self.sizes[self.current()];
        let width = (pane.width.as_f32() - 56.) / (w * SCALE);
        match self.zoom {
            Zoom::Fixed(z) => z,
            Zoom::Width => width.min(1.45),
            Zoom::Page => width.min((pane.height.as_f32() - 92. - 48.) / (h * SCALE)),
        }
    }

    fn go(&self, page: usize) {
        let item_ix = page.min(self.sizes.len() - 1);
        self.list.scroll_to(ListOffset { item_ix, offset_in_item: px(0.) });
    }
}

impl Folio {
    fn pdf(&mut self) -> Option<&mut PdfReader> {
        match &mut self.screen {
            Screen::Pdf(r) => Some(r),
            _ => None,
        }
    }

    pub fn pdf_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let line = self.bar_in_reader();
        let Some(r) = self.pdf() else { return div().into_any_element() };
        let scale = r.scale(window);
        if scale != r.laid_out {
            // Keep the same spot on the page under your eyes while the size changes.
            let mut top = r.list.logical_scroll_top();
            if r.laid_out > 0. {
                top.offset_in_item = top.offset_in_item * (scale / r.laid_out);
            }
            let typical = r.sizes[0].1 * SCALE * scale + 20.;
            r.list = ListState::new(r.sizes.len(), ListAlignment::Top, px(500.))
                .with_uniform_item_height(px(typical));
            r.list.scroll_to(top);
            r.laid_out = scale;
        }
        let (page, pages) = (r.current(), r.sizes.len());
        let widest = r.sizes.iter().fold(0f32, |m, s| m.max(s.0)) * SCALE * scale + 48.;
        let (list_state, zoom, original) = (r.list.clone(), r.zoom, r.original);
        let device = window.scale_factor();
        let this = cx.entity();
        let pages_list = list(list_state, move |ix, _, cx| {
            this.update(cx, |this, cx| this.pdf_page(ix, scale, device, cx))
        })
        .size_full();

        let hover = t.desk_line;
        let button = |id, icon| icon_button(id, icon, t.desk_ink, hover);
        let fit = if zoom == Zoom::Width { "Fit width" } else if zoom == Zoom::Page { "Fit page" } else { "" };
        let label = if fit.is_empty() { format!("{:.0}%", scale * 100.) } else { fit.to_string() };
        let pane = window.viewport_size().width.as_f32();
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
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(button("prev", "\u{E70E}").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
                                this.pdf_key("pageup", false, w, cx);
                                cx.notify();
                            })))
                            .child(
                                div()
                                    .px_2()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(format!("{} of {}", page + 1, pages)),
                            )
                            .child(button("next", "\u{E70D}").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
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
                            .child(button("out", "\u{E738}").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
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
                                            r.zoom = if r.zoom == Zoom::Width { Zoom::Page } else { Zoom::Width };
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(button("in", "\u{E710}").on_click(cx.listener(|this, _: &ClickEvent, w, cx| {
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
                div()
                    .id("desk")
                    .flex_1()
                    .min_h_0()
                    .w_full()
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
            .child(
                div()
                    .flex_none()
                    .h(px(3.))
                    .w_full()
                    .bg(t.desk_line)
                    .child(div().h_full().bg(line).w(relative((page + 1) as f32 / pages as f32))),
            )
            .into_any_element()
    }

    /// The second palette colour always reads well on the dark desk.
    fn bar_in_reader(&self) -> Rgba {
        crate::theme::bar(self.letter(), Mode::Night)
    }

    fn pdf_page(&mut self, ix: usize, scale: f32, device: f32, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let engine = self.engine.clone();
        let Some(r) = self.pdf() else { return div().into_any_element() };
        let (w, h) = (r.sizes[ix].0 * SCALE * scale, r.sizes[ix].1 * SCALE * scale);
        let paper = match t.mode {
            _ if r.original => Paper::White,
            Mode::Day => Paper::White,
            Mode::Dusk => Paper::Dim,
            Mode::Night => Paper::Dark,
        };
        let look = (((w * device).round() as u32).clamp(1, 6000), paper);
        let have = r.drawn.get(&ix).map(|(l, image)| (*l, image.clone()));
        if have.as_ref().map(|h| h.0) != Some(look) && r.asked.get(&ix) != Some(&look) {
            r.asked.insert(ix, look);
            let job = cx.background_executor().spawn(async move {
                let mut bitmap = engine.page(ix, look.0).await?;
                pixels::apply_paper(&mut bitmap, look.1);
                anyhow::Ok(pixels::to_render(bitmap))
            });
            let book = self.book.as_ref().map(|b| b.key());
            cx.spawn(async move |this, cx| {
                let result = job.await;
                this.update(cx, |this, cx| {
                    if this.book.as_ref().map(|b| b.key()) != book {
                        return;
                    }
                    let Some(r) = this.pdf() else { return };
                    // Zoomed again while this was drawing: a newer one is on its way.
                    if r.asked.get(&ix) != Some(&look) {
                        return;
                    }
                    r.asked.remove(&ix);
                    let mut old = Vec::new();
                    match result {
                        Ok(Some(image)) => old.extend(r.drawn.insert(ix, (look, image)).map(|o| o.1)),
                        Ok(None) => {}
                        // Leave it marked as asked, or a bad page would retry on every frame.
                        Err(e) => {
                            eprintln!("page {}: {e:#}", ix + 1);
                            r.asked.insert(ix, look);
                        }
                    }
                    let here = r.list.logical_scroll_top().item_ix;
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
            })
            .detach();
        }
        let blank = match paper {
            Paper::White => rgb(0xFFFFFF),
            Paper::Dim => rgb(0xDAD7D1),
            Paper::Dark => rgb(0x1D1D20),
        };
        div()
            .w_full()
            .flex()
            .justify_center()
            .pt(px(if ix == 0 { 24. } else { 0. }))
            .pb(px(20.))
            .child(
                div()
                    .flex_none()
                    .w(px(w))
                    .h(px(h))
                    .bg(blank)
                    .shadow(t.page_shadow())
                    .when_some(have, |d, (_, image)| d.child(img(image).size_full())),
            )
            .into_any_element()
    }

    pub fn pdf_key(&mut self, key: &str, shift: bool, window: &mut Window, _cx: &mut Context<Self>) -> bool {
        let screen = window.viewport_size().height.as_f32() - 92.;
        let Some(r) = self.pdf() else { return false };
        let scale = r.scale(window);
        match key {
            "space" => r.list.scroll_by(px(if shift { -1. } else { 1. } * (screen - 60.))),
            "down" => r.list.scroll_by(px(80.)),
            "up" => r.list.scroll_by(px(-80.)),
            "pagedown" | "right" => r.go(r.current() + 1),
            "pageup" | "left" => r.go(r.current().saturating_sub(1)),
            "home" => r.go(0),
            "end" => r.go(usize::MAX),
            "w" => r.zoom = Zoom::Width,
            "f" => r.zoom = Zoom::Page,
            "+" | "=" => {
                r.zoom = Zoom::Fixed(ZOOMS.into_iter().find(|z| *z > scale + 0.01).unwrap_or(3.));
            }
            "-" => {
                r.zoom = Zoom::Fixed(ZOOMS.into_iter().rev().find(|z| *z < scale - 0.01).unwrap_or(0.5));
            }
            "o" => r.original = !r.original,
            _ => return false,
        }
        true
    }
}
