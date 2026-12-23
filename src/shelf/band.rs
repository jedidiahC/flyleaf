//! The top of the library: what you were reading, or where to start.
use crate::{
    app::Flyleaf,
    books::library::{Book, Format},
    shelf::Grid,
    ui::{cover::cover, theme::alpha, widgets::commas},
};
use gpui::{ClickEvent, Context, Div, FontWeight, Window, div, prelude::*, px};

impl Flyleaf {
    fn last_opened(&self) -> Vec<&Book> {
        let mut open: Vec<_> =
            self.books.iter().filter_map(|b| Some((self.progress(b)?.opened_at, b))).collect();
        open.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        open.into_iter().map(|(_, b)| b).take(5).collect()
    }

    /// Continue reading, in the colour of the book you left.
    pub fn band(&mut self, g: &Grid, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let mut open: Vec<Book> = self.last_opened().into_iter().cloned().collect();
        if open.is_empty() {
            return self.first_band(g, window, cx);
        }
        let book = open.remove(0);
        let t = self.theme;
        let tint = self.field(book.letter());
        let progress = self.progress(&book)?.clone();
        let real = self.cover_for(&book, cx);
        let outline = alpha(tint.ink, 0.32);
        let width = window.viewport_size().width.as_f32();
        let others = if width < 1020. { 0 } else if width < 1180. { 2 } else { 4 };

        let words = match &progress.quote {
            Some(q) => div()
                .font_family("Literata")
                .text_size(px(27.))
                .line_height(px(36.))
                .line_clamp(4)
                .text_ellipsis()
                .child(q.clone()),
            None => div()
                .text_size(px(38.))
                .line_height(px(42.))
                .font_weight(FontWeight::BOLD)
                .line_clamp(3)
                .text_ellipsis()
                .child(book.title.clone()),
        };
        let place = match book.format {
            Format::Epub if progress.quote.is_none() => {
                book.author.clone().unwrap_or_else(|| "Just started".into())
            }
            Format::Epub => format!("Where you left off in {}", book.title),
            Format::Pdf => format!("Page {} of {}", progress.item + 1, commas(progress.total)),
        };
        let small: Vec<_> = open
            .into_iter()
            .take(others)
            .enumerate()
            .map(|(i, b)| {
                let real = self.cover_for(&b, cx);
                let pct = self.progress(&b).map_or(0, |p| p.percent());
                div()
                    .id(("recent", i))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .cursor_pointer()
                    .child(cover(&b, 92., real).shadow(t.cover_shadow()).hover(|s| s.shadow(t.cover_lift(1.))))
                    .child(div().text_size(px(13.)).child(format!("{pct}%")))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open(b.clone(), cx)))
            })
            .collect();
        let (first, second) = (book.clone(), book.clone());
        Some(
            div()
                .w_full()
                .h(px(if window.viewport_size().height.as_f32() < 760. { 280. } else { 328. }))
                .px(px(g.inset))
                .flex()
                .items_center()
                .gap(px(36.))
                .bg(tint.ground)
                .text_color(tint.ink)
                .child(
                    div()
                        .id("resume-cover")
                        .cursor_pointer()
                        .child(
                            cover(&book, 160., real)
                                .border_1()
                                .border_color(outline)
                                .shadow(t.cover_shadow()),
                        )
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open(first.clone(), cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .max_w(px(620.))
                                .flex()
                                .flex_col()
                                .child(words)
                                .child(div().mt(px(10.)).truncate().child(place))
                                .child(
                                    div()
                                        .mt(px(18.))
                                        .flex()
                                        .items_center()
                                        .gap(px(16.))
                                        .child(
                                            div()
                                                .id("resume")
                                                .px(px(16.))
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
                                                .child("Continue")
                                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                                    this.open(second.clone(), cx)
                                                })),
                                        )
                                        .child(format!("{}%", progress.percent())),
                                ),
                        ),
                )
                .child(div().flex().flex_none().items_end().gap(px(16.)).children(small)),
        )
    }

    /// Nothing opened yet: three books to start with.
    fn first_band(&mut self, g: &Grid, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let books = self.first.clone();
        if books.is_empty() {
            return None;
        }
        let t = self.theme;
        let size = window.viewport_size();
        let ask = match self.state.name.as_str() {
            "" => "Where to first?".to_string(),
            name => format!("Where to first, {name}?"),
        };
        let room = size.width.as_f32() >= 1100.;
        let covers: Vec<_> = books
            .into_iter()
            .filter(|_| room)
            .enumerate()
            .map(|(i, b)| {
                let art = self.book_cover(&b, 148., cx);
                div()
                    .id(("first", i))
                    .cursor_pointer()
                    .child(art.shadow(t.cover_shadow()).hover(|s| s.shadow(t.cover_lift(1.))))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.open(b.clone(), cx)))
            })
            .collect();
        Some(
            div()
                .w_full()
                .h(px(if size.height.as_f32() < 760. { 280. } else { 328. }))
                .px(px(g.inset))
                .flex()
                .items_center()
                .gap(px(56.))
                .bg(t.sunk)
                .child(
                    div().flex_1().min_w_0().child(
                        div()
                            .max_w(px(420.))
                            .child(
                                div().text_size(px(32.)).line_height(px(36.)).font_weight(FontWeight::BOLD).child(ask),
                            )
                            .child(
                                div().mt(px(12.)).text_size(px(16.)).line_height(px(25.)).text_color(t.ink2).child(
                                    "Open anything. flyleaf keeps your place, and next time this is where you\u{2019}ll pick it up.",
                                ),
                            )
                            .child(
                                div()
                                    .mt(px(20.))
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .text_size(px(13.))
                                    .text_color(t.ink3)
                                    .child("Press")
                                    .child(
                                        div()
                                            .px(px(6.))
                                            .rounded(px(4.))
                                            .bg(t.hover)
                                            .text_color(t.ink2)
                                            .font_weight(FontWeight::MEDIUM)
                                            .child("?"),
                                    )
                                    .child("inside a book for the keys."),
                            ),
                    ),
                )
                .child(div().flex().flex_none().items_end().gap(px(24.)).children(covers)),
        )
    }
}
