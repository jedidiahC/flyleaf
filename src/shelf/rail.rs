//! A to Z down the right edge.
use crate::{
    app::Flyleaf,
    shelf::Grid,
    ui::{motion::glide, theme::{Mode, bar}},
};
use gpui::{AnimationExt, ClickEvent, Context, FontWeight, Rgba, div, prelude::*, px};

const RAIL: f32 = 36.;

impl Flyleaf {
    /// A to Z down the right edge. It's a colour map of the shelf.
    pub fn rail(&self, g: &Grid, from_top: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let mut first = [None; 27];
        for (slot, &i) in self.shown.iter().enumerate() {
            first[self.books[i].letter()].get_or_insert(slot);
        }
        let top = self.grid.logical_scroll_top().item_ix.saturating_sub(1);
        let here = self
            .shown
            .get((top * g.cols).min(self.shown.len().saturating_sub(1)))
            .map(|&i| self.books[i].letter());
        let (cols, row_h) = (g.cols, g.row());
        let over = self.rail_hover;
        div()
            .absolute()
            .right_0()
            .top(px(from_top))
            .bottom(px(12.))
            .w(px(RAIL))
            .flex()
            .flex_col()
            .gap(px(2.))
            .children((0..27).map(|l| {
                let on = here == Some(l);
                let label = if l == 26 { "#".to_string() } else { ((b'A' + l as u8) as char).to_string() };
                let color: Rgba = if l == 26 && t.mode == Mode::Night { t.ink3 } else { bar(l, Mode::Day) };
                div()
                    .id(("letter", l))
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(6.))
                    .text_size(px(12.))
                    .line_height(px(12.))
                    .text_color(if on || over == Some(l) { t.ink } else { t.ink3 })
                    .when(on, |d| d.font_weight(FontWeight::BOLD))
                    .when(first[l].is_none(), |d| d.opacity(0.35))
                    .child(label)
                    // The bar grows into room that's always there, so its letter holds still.
                    .child(div().h_full().w(px(10.)).flex().justify_end().child(div().h_full().bg(color).with_spring(
                        ("bar", l),
                        glide(if on || (over == Some(l) && first[l].is_some()) { 10. } else { 6. }),
                        |d, w| d.w(px(w)),
                    )))
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if *over {
                            this.rail_hover = Some(l);
                        } else if this.rail_hover == Some(l) {
                            this.rail_hover = None;
                        }
                        cx.notify();
                    }))
                    .when_some(first[l], |d, slot| {
                        d.cursor_pointer().on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            this.scroll_to_row(slot / cols, row_h);
                            cx.notify();
                        }))
                    })
            }))
    }
}
