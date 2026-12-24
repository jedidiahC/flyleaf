//! Drawing a gallery.
use crate::{
    app::Flyleaf,
    books::library::{Book, Format},
    gallery::{Entry, Gallery, Kind},
    ui::{cover::{cover, motif}, scroll::{wheel, wheel_layer}, theme::{Tint, alpha}, widgets::{heading, icon_button}},
};
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, ListAlignment, ListState, ScrollEvent, Stateful, Window, div, list,
    prelude::*, px,
};

const GAP: f32 = 26.;
/// Lines of words stay readable however wide the window is.
const MEASURE: f32 = 680.;
const LINE: f32 = 880.;

/// What one line of the page draws: (section, book range) where it matters.
#[derive(Clone, Copy)]
enum Line {
    Header,
    Title(usize),
    Feature(usize),
    Covers(usize, usize, usize),
    Item(usize, usize),
    Step(usize, usize),
    Quote(usize),
    Empty,
    End,
}

impl Flyleaf {
    pub fn gallery_view(
        &mut self,
        inset: f32,
        cols: usize,
        cover_w: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let id = self.galleries.open.clone()?;
        let g = self.galleries.all.iter().find(|g| g.id == id)?;
        let mut lines = vec![Line::Header];
        for (i, s) in g.sections.iter().enumerate() {
            let n = self.galleries.shown.get(i).map_or(0, Vec::len);
            if s.kind != Kind::Quote && (s.title.is_some() || s.note.is_some()) {
                lines.push(Line::Title(i));
            }
            if n == 0 && !matches!(s.kind, Kind::Text | Kind::Quote) {
                lines.push(Line::Empty);
                continue;
            }
            match s.kind {
                Kind::Text => {}
                Kind::Quote => lines.push(Line::Quote(i)),
                Kind::Feature => lines.push(Line::Feature(i)),
                Kind::List => lines.extend((0..n).map(|j| Line::Item(i, j))),
                Kind::Path => lines.extend((0..n).map(|j| Line::Step(i, j))),
                Kind::Row if !self.galleries.expanded.contains(&i) => lines.push(Line::Covers(i, 0, cols.min(n))),
                Kind::Row | Kind::Grid => {
                    lines.extend((0..n).step_by(cols).map(|j| Line::Covers(i, j, (j + cols).min(n))))
                }
            }
        }
        lines.push(Line::End);

        let shape = Some((id.clone(), lines.len(), cols));
        if self.galleries.shape != shape {
            let same = self.galleries.shape.as_ref().is_some_and(|s| s.0 == id);
            let top = self.galleries.list.logical_scroll_top();
            self.galleries.list = ListState::new(lines.len(), ListAlignment::Top, px(1400.));
            if same && top.item_ix < lines.len() {
                self.galleries.list.scroll_to(top);
                self.galleries.scroll.settle(1.);
            } else {
                self.galleries.scroll.stop();
            }
            self.galleries.shape = shape;
        }
        if self.galleries.scroll.tick(&self.galleries.list, cx.reduce_motion()) {
            window.request_animation_frame();
        }
        let wide = window.viewport_size().width.as_f32() >= 1100.;
        let this = cx.entity();
        let lines = list(self.galleries.list.clone(), move |ix, _, cx| {
            this.update(cx, |this, cx| {
                let line = match lines[ix] {
                    Line::Header => this.gallery_header(inset, wide, cx),
                    Line::Title(i) => this.section_title(i, cols, cx),
                    Line::Feature(i) => this.feature(i, cx),
                    Line::Covers(i, from, to) => this.covers_line(i, from..to, cover_w, cx),
                    Line::Item(i, j) => this.item_line(i, j, cx),
                    Line::Step(i, j) => this.step_line(i, j, cx),
                    Line::Quote(i) => this.quote_line(i, cx),
                    Line::Empty => {
                        Some(div().pt(px(16.)).text_color(this.theme.ink3).child("Nothing matches this yet."))
                    }
                    Line::End => Some(div().h(px(64.))),
                };
                let line = line.unwrap_or_else(div);
                let inset = if matches!(lines[ix], Line::Header) { 0. } else { inset };
                div().w_full().px(px(inset)).child(line).into_any_element()
            })
        })
        .size_full();
        let wheel = wheel_layer(cx.listener(|this, e: &ScrollEvent, _, cx| {
            let by = wheel(e);
            if by != 0. {
                this.galleries.scroll.by(by);
                cx.stop_propagation();
                cx.notify();
            }
        }));
        Some(div().relative().size_full().child(lines).child(wheel).into_any_element())
    }

    fn open_gallery(&self) -> Option<&Gallery> {
        let id = self.galleries.open.as_ref()?;
        self.galleries.all.iter().find(|g| g.id == *id)
    }

    fn gallery_header(&mut self, inset: f32, wide: bool, cx: &mut Context<Self>) -> Option<Div> {
        let g = self.open_gallery()?.clone();
        let tint = self.field(g.letter());
        let removing = self.galleries.removing;
        Some(
            div()
                .relative()
                .w_full()
                .min_h(px(260.))
                .flex()
                .flex_col()
                .justify_end()
                .overflow_hidden()
                .bg(tint.ground)
                .text_color(tint.ink)
                .px(px(inset))
                .py(px(36.))
                .when(wide, |d| d.child(div().absolute().right_0().bottom_0().child(motif(&g.title, tint, 347.))))
                .child(
                    div()
                        .max_w(px(MEASURE))
                        .when(wide, |d| d.mr(px(347.)))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(
                            div()
                                .text_size(px(44.))
                                .line_height(px(48.))
                                .font_weight(FontWeight::BOLD)
                                .child(g.title.clone()),
                        )
                        .children(g.note.map(|n| div().text_size(px(17.)).line_height(px(26.)).child(n))),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(10.))
                        .left(px(inset - 9.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            icon_button("remove-gallery", "\u{E74D}", tint.ink, alpha(tint.ink, 0.14))
                                .tooltip(crate::ui::motion::tip("Remove this gallery", "", self.theme))
                                .on_click(
                                cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.galleries.removing = !this.galleries.removing;
                                    cx.notify();
                                }),
                            ),
                        )
                        .when(removing, |d| {
                            d.child("Remove this gallery? The books stay.").child(
                                div()
                                    .id("really-remove")
                                    .px(px(12.))
                                    .h(px(28.))
                                    .flex()
                                    .items_center()
                                    .rounded(px(6.))
                                    .bg(tint.ink)
                                    .text_color(tint.ground)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .cursor_pointer()
                                    .child("Remove")
                                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                        if let Some(id) = this.galleries.open.clone()
                                            && let Err(e) = this.remove_gallery(&id)
                                        {
                                            eprintln!("removing gallery: {e:#}");
                                        }
                                        cx.notify();
                                    })),
                            )
                        }),
                ),
        )
    }

    fn section_title(&mut self, i: usize, cols: usize, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let s = self.open_gallery()?.sections.get(i)?.clone();
        let n = self.galleries.shown.get(i)?.len();
        let done = self.galleries.shown[i].iter().filter(|s| s.entry.done == Some(true)).count();
        let expanded = self.galleries.expanded.contains(&i);
        let prose = s.kind == Kind::Text;
        let side = match s.kind {
            Kind::Path => Some(div().id(("tally", i)).text_color(t.ink3).child(format!("{done} of {n} done"))),
            Kind::Row if n > cols => Some(
                div()
                    .id(("expand", i))
                    .cursor_pointer()
                    .text_color(t.ink2)
                    .hover(|s| s.text_color(t.ink))
                    .child(if expanded { "Show fewer".to_string() } else { format!("Show all {n}") })
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        if !this.galleries.expanded.remove(&i) {
                            this.galleries.expanded.insert(i);
                        }
                        cx.notify();
                    })),
            ),
            _ => None,
        };
        let limit = if s.kind == Kind::Path { Some(LINE) } else { None };
        Some(
            div()
                .pt(px(44.))
                .pb(px(4.))
                .when_some(limit, |d, w| d.max_w(px(w)))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap(px(16.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(24.))
                                .line_height(px(30.))
                                .font_weight(FontWeight::BOLD)
                                .children(s.title),
                        )
                        .children(side.map(|s| s.flex_none())),
                )
                .children(s.note.map(|note| {
                    let paragraphs = note.split("\n\n").map(|p| div().child(p.trim().to_string())).collect::<Vec<_>>();
                    div()
                        .max_w(px(MEASURE))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .text_color(if prose { t.ink } else { t.ink2 })
                        .when(prose, |d| d.font_family("Literata").text_size(px(18.)).line_height(px(29.)))
                        .when(!prose, |d| d.text_size(px(15.)).line_height(px(23.)))
                        .children(paragraphs)
                })),
        )
    }

    /// The cover and the book behind it. Books that have gone keep their place, faded.
    fn entry_cover(&mut self, i: usize, j: usize, w: f32, cx: &mut Context<Self>) -> Option<(Div, Entry, Option<Book>)> {
        let s = self.galleries.shown.get(i)?.get(j)?;
        let (entry, book) = (s.entry.clone(), s.book.clone());
        let lift = self.theme.cover_shadow();
        let art = match &book {
            Some(b) => {
                let deep = self.theme.cover_lift(1.);
                self.book_cover(b, w, cx).shadow(lift).hover(|s| s.shadow(deep))
            }
            None => {
                let stand_in = Book {
                    path: Default::default(),
                    title: entry.title.clone(),
                    author: None,
                    folder: String::new(),
                    format: Format::Pdf,
                    size: 0,
                };
                cover(&stand_in, w, None).opacity(0.4)
            }
        };
        Some((art, entry, book))
    }

    /// Author, passage and progress, whichever of them there are.
    fn facts(&self, entry: &Entry, book: Option<&Book>) -> String {
        let Some(b) = book else { return "Not in the library any more".into() };
        let unit = if b.format == Format::Pdf { ("Page", "Pages") } else { ("Paragraph", "Paragraphs") };
        let passage = match (entry.from, entry.to) {
            (Some(a), Some(z)) if a == z => Some(format!("{} {a}", unit.0)),
            (Some(a), Some(z)) => Some(format!("{} {a} to {z}", unit.1)),
            (Some(a), None) => Some(format!("From {} {a}", unit.0.to_lowercase())),
            (None, Some(z)) => Some(format!("Up to {} {z}", unit.0.to_lowercase())),
            _ => None,
        };
        let read = self.progress(b).map(|p| format!("{}% read", p.percent()));
        let all: Vec<String> = [b.author.clone(), passage, read].into_iter().flatten().collect();
        all.join("  \u{b7}  ")
    }

    fn opens(&self, d: Stateful<Div>, entry: Entry, book: Option<Book>, exact: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let Some(book) = book else { return d };
        d.cursor_pointer().on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.open_entry(book.clone(), &entry, exact, cx)
        }))
    }

    fn feature(&mut self, i: usize, cx: &mut Context<Self>) -> Option<Div> {
        let (art, entry, book) = self.entry_cover(i, 0, 184., cx)?;
        let letter = book.as_ref().map_or(26, |b| b.letter());
        let tint = self.field(letter);
        let started = book.as_ref().is_some_and(|b| self.progress(b).is_some());
        let facts = self.facts(&entry, book.as_ref());
        let title = book.as_ref().map_or(entry.title.clone(), |b| b.title.clone());
        let button = book.is_some().then(|| {
            let b = div()
                .id(("feature-open", i))
                .mt(px(10.))
                .px(px(16.))
                .h(px(36.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .bg(tint.ink)
                .text_color(tint.ground)
                .font_weight(FontWeight::SEMIBOLD)
                .hover(|s| s.opacity(0.88))
                .active(|s| s.opacity(0.72))
                .child(if started { "Continue" } else { "Start reading" });
            self.opens(b, entry.clone(), book.clone(), false, cx)
        });
        Some(
            div().pt(px(20.)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(36.))
                    .p(px(32.))
                    .rounded(px(10.))
                    .bg(tint.ground)
                    .text_color(tint.ink)
                    .child(self.opens(div().id(("feature-cover", i)).flex_none().child(art), entry.clone(), book, false, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(px(10.))
                            .child(heading("").max_w(px(MEASURE)).line_clamp(3).text_ellipsis().child(title))
                            .when(!facts.is_empty(), |d| d.child(facts))
                            .children(entry.note.map(|n| {
                                div().max_w(px(560.)).text_size(px(17.)).line_height(px(26.)).child(n)
                            }))
                            .children(button),
                    ),
            ),
        )
    }

    fn covers_line(&mut self, i: usize, range: std::ops::Range<usize>, w: f32, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let tiles: Vec<_> = range
            .filter_map(|j| {
                let (art, entry, book) = self.entry_cover(i, j, w, cx)?;
                // Little room here: how far you are, or else who wrote it.
                let read = book.as_ref().and_then(|b| self.progress(b)).map(|p| format!("{}% read", p.percent()));
                let facts = match (&book, read) {
                    (Some(b), read) if entry.from.is_none() && entry.to.is_none() => {
                        read.or(b.author.clone()).unwrap_or_default()
                    }
                    _ => self.facts(&entry, book.as_ref()),
                };
                let title = book.as_ref().map_or(entry.title.clone(), |b| b.title.clone());
                let under = entry.note.clone().unwrap_or(facts);
                let tile = div()
                    .id(("tile", i * 1000 + j))
                    .w(px(w))
                    .flex()
                    .flex_col()
                    .child(div().h(px(w * 1.5)).flex().flex_col().justify_end().child(art))
                    .child(div().mt(px(10.)).truncate().font_weight(FontWeight::MEDIUM).child(title))
                    .child(
                        div()
                            .line_clamp(3)
                            .text_ellipsis()
                            .text_size(px(13.))
                            .line_height(px(18.))
                            .text_color(t.ink3)
                            .child(under),
                    );
                Some(self.opens(tile, entry, book, false, cx))
            })
            .collect();
        Some(div().pt(px(20.)).flex().items_start().gap(px(GAP)).children(tiles))
    }

    fn item_line(&mut self, i: usize, j: usize, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let (art, entry, book) = self.entry_cover(i, j, 44., cx)?;
        let line = div()
            .id(("item", i * 1000 + j))
            .max_w(px(LINE))
            .mx(px(-10.))
            .p(px(10.))
            .flex()
            .items_center()
            .gap(px(18.))
            .rounded(px(8.))
            .hover(|s| s.bg(t.hover))
            .child(div().flex_none().w(px(44.)).child(art))
            .child(self.words(&entry, book.as_ref()));
        Some(div().when(j == 0, |d| d.pt(px(12.))).child(self.opens(line, entry, book, false, cx)))
    }

    fn words(&self, entry: &Entry, book: Option<&Book>) -> Div {
        let t = self.theme;
        let facts = self.facts(entry, book);
        div()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .truncate()
                    .text_size(px(16.))
                    .line_height(px(23.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(book.map_or(entry.title.clone(), |b| b.title.clone())),
            )
            .when(!facts.is_empty(), |d| {
                d.child(div().truncate().text_size(px(13.)).text_color(t.ink3).child(facts))
            })
            .children(entry.note.clone().map(|n| {
                div().mt(px(4.)).max_w(px(MEASURE)).text_size(px(15.)).line_height(px(22.)).text_color(t.ink2).child(n)
            }))
    }

    fn step_line(&mut self, i: usize, j: usize, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let last = j + 1 == self.galleries.shown.get(i)?.len();
        let (art, entry, book) = self.entry_cover(i, j, 72., cx)?;
        let done = entry.done == Some(true);
        let color = Tint::cover(self.open_gallery()?.letter());
        let trail = if done { color.ground } else { t.line };
        let words = self.words(&entry, book.as_ref());
        let body = div()
            .id(("step", i * 1000 + j))
            .flex_1()
            .min_w_0()
            .p(px(10.))
            .mb(px(10.))
            .flex()
            .items_center()
            .gap(px(20.))
            .rounded(px(8.))
            .hover(|s| s.bg(t.hover))
            .child(div().flex_none().w(px(72.)).when(done, |d| d.opacity(0.6)).child(art))
            .child(words);
        Some(
            div().when(j == 0, |d| d.pt(px(16.))).child(
                div()
                    .relative()
                    .max_w(px(LINE))
                    .flex()
                    .gap(px(14.))
                    // The trail between one step and the next.
                    .when(!last, |d| {
                        d.child(
                            div().absolute().left(px(16.)).top(px(44.)).bottom(px(-10.)).w(px(2.)).bg(trail),
                        )
                    })
                    .child(
                        div()
                            .id(("tick", i * 1000 + j))
                            .flex_none()
                            .mt(px(10.))
                            .size(px(34.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_2()
                            .font_weight(FontWeight::BOLD)
                            .cursor_pointer()
                            .when(done, |d| {
                                d.bg(color.ground)
                                    .border_color(color.ground)
                                    .text_color(color.ink)
                                    .font_family("Segoe Fluent Icons")
                                    .child("\u{E73E}")
                            })
                            .when(!done, |d| {
                                d.bg(t.bg)
                                    .border_color(t.ink3)
                                    .hover(|s| s.border_color(t.ink))
                                    .child((j + 1).to_string())
                            })
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.tick(i, j);
                                cx.notify();
                            })),
                    )
                    .child(self.opens(body, entry, book, false, cx)),
            ),
        )
    }

    fn quote_line(&mut self, i: usize, cx: &mut Context<Self>) -> Option<Div> {
        let t = self.theme;
        let s = self.open_gallery()?.sections.get(i)?.clone();
        let source = self.galleries.shown.get(i)?.first().map(|s| (s.entry.clone(), s.book.clone()));
        let source = source.map(|(entry, book)| {
            let title = book.as_ref().map_or(entry.title.clone(), |b| b.title.clone());
            let label = match (&book, entry.from) {
                (Some(b), Some(p)) if b.format == Format::Pdf => format!("{title}, page {p}"),
                _ => title,
            };
            let line = div().id(("source", i)).text_color(t.ink2).hover(|s| s.text_color(t.ink)).child(label);
            self.opens(line, entry, book, true, cx)
        });
        Some(
            div()
                .pt(px(52.))
                .pb(px(8.))
                .max_w(px(760.))
                .flex()
                .flex_col()
                .items_start()
                .gap(px(14.))
                .children(s.title.map(|t| div().font_weight(FontWeight::SEMIBOLD).child(t)))
                .child(
                    div()
                        .font_family("Literata")
                        .text_size(px(28.))
                        .line_height(px(39.))
                        .child(s.note.unwrap_or_default()),
                )
                .children(source),
        )
    }
}
