//! The library screen.
use crate::{
    app::{Flyleaf, icon_button, parent},
    cover::cover,
    library::{Book, Format, is_below},
    motion::{Arrive, along, glide, tip, within},
    theme::{Mode, Tint, alpha, bar},
};
use gpui::{
    AnimationExt, AnyElement, ClickEvent, Context, Div, FontWeight, ListAlignment, ListOffset, ListState, Rgba,
    SharedString, Window, div, list, prelude::*, px, relative, rgb,
};

const SIDEBAR: f32 = 232.;
const RAIL: f32 = 36.;
const TOOLBAR: f32 = 72.;
/// As tall as the title bar, with its words level with Settings beside it.
const STATUS: f32 = 40.;
const MIN_COVER: f32 = 148.;
const GAP: f32 = 26.;

/// How the grid divides up the window.
struct Grid {
    inset: f32,
    cols: usize,
    cover: f32,
}

impl Grid {
    fn row(&self) -> f32 {
        self.cover * 1.5 + 48.
    }
}

pub fn commas(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn size_label(bytes: u64) -> String {
    match bytes {
        0 => "empty".into(),
        1..1_048_576 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.),
    }
}

pub fn count(n: usize) -> String {
    format!("{} {}", commas(n), if n == 1 { "book" } else { "books" })
}

impl Flyleaf {
    fn grid(&self, window: &Window) -> Grid {
        let w = window.viewport_size().width.as_f32();
        let inset = if w < 1180. { 28. } else { 40. };
        let room = w - self.sidebar_width(window) - inset * 2.;
        let cols = (((room + GAP) / (MIN_COVER + GAP)) as usize).max(1);
        Grid { inset, cols, cover: ((room - GAP * (cols - 1) as f32) / cols as f32).floor() }
    }

    pub fn sidebar_width(&self, window: &Window) -> f32 {
        if window.viewport_size().width.as_f32() < 1180. { 216. } else { SIDEBAR }
    }

    fn last_opened(&self) -> Vec<&Book> {
        let mut open: Vec<_> =
            self.books.iter().filter_map(|b| Some((self.progress(b)?.opened_at, b))).collect();
        open.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        open.into_iter().map(|(_, b)| b).take(5).collect()
    }

    pub fn shelf(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.welcome.is_some() {
            return self.welcome_view(window, cx);
        }

        let g = self.grid(window);
        if let Some(page) = self.gallery_view(g.inset, g.cols, g.cover, window, cx) {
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
                            .when_some(floating, |d, bar| d.child(bar.absolute().top_0().left_0().right_0()))
                            .when(rail, |d| d.child(self.rail(&g, rail_top, cx))),
                    )
                    .child(status),
            )
            .into_any_element()
    }

    fn sidebar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let row = |id: usize, on: bool| {
            div()
                .id(("folder", id))
                .flex()
                .items_center()
                .h(px(32.))
                .flex_none()
                .px(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(on, |d| d.bg(t.sel).text_color(t.sel_ink).font_weight(FontWeight::MEDIUM))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
        };
        let books = |n: usize, on: bool| {
            div()
                .flex_none()
                .pl(px(8.))
                .text_size(px(13.))
                .text_color(if on { t.sel_ink } else { t.ink3 })
                .child(commas(n))
        };
        let browsing = self.galleries.open.is_none();
        let galleries = self.galleries.all.iter().enumerate().map(|(i, g)| {
            let on = self.galleries.open.as_ref() == Some(&g.id);
            let id = g.id.clone();
            div()
                .id(("gallery", i))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .h(px(32.))
                .px(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(on, |d| d.bg(t.sel).text_color(t.sel_ink).font_weight(FontWeight::MEDIUM))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .child(div().flex_none().size(px(12.)).rounded(px(3.)).bg(Tint::cover(g.letter()).ground))
                .child(div().min_w_0().truncate().child(g.title.clone()))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.show_gallery(Some(id.clone()));
                    cx.notify();
                }))
        });
        let label = |s: &'static str| {
            div().flex_none().px(px(10.)).pt(px(16.)).pb(px(4.)).text_size(px(13.)).text_color(t.ink3).child(s)
        };
        let open = &self.state.open_folders;
        let mut folded: Option<&str> = None;
        let mut folders = Vec::new();
        for (i, (name, n)) in self.folders.iter().enumerate() {
            // Skip everything below a folded folder; the tree lists it straight after.
            if folded.is_some_and(|f| is_below(name, f)) {
                continue;
            }
            let has_more = self.folders.get(i + 1).is_some_and(|next| is_below(&next.0, name));
            let unfolded = has_more && open.contains(name);
            folded = (has_more && !unfolded).then_some(name.as_str());
            let on = browsing && self.folder.as_ref() == Some(name);
            // Folded away over the folder on show: hint at where you are.
            let holds = browsing && folded.is_some() && self.folder.as_ref().is_some_and(|f| is_below(f, name));
            let depth = name.matches('/').count();
            let label: SharedString = match name.rsplit('/').next() {
                Some("") | None => "Not in a folder".into(),
                Some(leaf) => leaf.to_string().into(),
            };
            let (to, fold) = (name.clone(), name.clone());
            let slide = match &self.unfolded {
                Some((f, at)) if is_below(name, f) && within(*at, 160) && !cx.reduce_motion() => along(*at, 160),
                _ => 1.,
            };
            if slide < 1. {
                window.request_animation_frame();
            }
            let arrow = div()
                .id(("fold", i))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(22.))
                .h(px(32.))
                .when(has_more, |d| {
                    d.font_family("Segoe Fluent Icons")
                        .text_size(px(10.))
                        .text_color(if on { t.sel_ink } else { t.ink3 })
                        .child(if unfolded { "\u{E70D}" } else { "\u{E76C}" })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            // Only the arrow: the row underneath would open the folder too.
                            cx.stop_propagation();
                            this.fold(&fold, !unfolded, cx);
                        }))
                });
            folders.push(
                row(i + 1, on)
                    .pl(px(2. + 14. * depth as f32))
                    .when(slide < 1., |d| d.h(px(32. * slide)).opacity(slide).overflow_hidden())
                    .when(holds, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(arrow)
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(books(*n, on))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.show_gallery(None);
                        // A second click on the folder you're in folds it again.
                        this.fold(&to, has_more && !(on && unfolded), cx);
                        this.show_folder(Some(to.clone()), cx);
                    })),
            );
        }
        let all_on = browsing && self.folder.is_none();
        let all = row(0, all_on)
            .child(div().flex_1().min_w_0().truncate().child("All books"))
            .child(books(self.books.len(), all_on))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.show_gallery(None);
                this.show_folder(None, cx);
            }));
        div()
            .flex_none()
            .w(px(self.sidebar_width(window)))
            .h_full()
            .bg(t.sunk)
            .p(px(8.))
            .pb(px((STATUS - 32.) / 2.))
            .flex()
            .flex_col()
            .child(all)
            .child(
                div()
                    .id("folders")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .when(!self.galleries.all.is_empty(), |d| d.child(label("Galleries")).children(galleries))
                    .child(label("Folders"))
                    .children(folders),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.))
                    .pt(px(8.))
                    .child(
                        row(self.folders.len() + 1, false)
                            .flex_1()
                            .gap(px(10.))
                            .text_color(t.ink2)
                            // Not a place you're in, so it doesn't look like the folder that is.
                            .when(self.managing, |d| d.bg(t.hover).text_color(t.ink))
                            .child(div().flex_none().font_family("Segoe Fluent Icons").text_size(px(14.)).child("\u{E713}"))
                            .child("Settings")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_settings(cx))),
                    )
                    .child(
                        icon_button("light", "\u{E793}", t.ink2, t.hover)
                            .tooltip(tip("Change the light", "", t))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_mode(this.theme.mode.next(), cx))),
                    ),
            )
    }

    /// Day, Dusk or Night, with a thumb that slides to the one you pick.
    pub fn light_switch(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let modes = Mode::ALL.iter().enumerate().map(|(i, &(mode, name))| {
            let on = t.mode == mode;
            let swatch = [rgb(0xFFFFFF), rgb(0xF6E1D4), rgb(0x141416)][i];
            div()
                .id(("mode", i))
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .h(px(32.))
                .rounded(px(6.))
                .text_size(px(13.))
                .cursor_pointer()
                .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| d.text_color(t.ink2).hover(|s| s.text_color(t.ink)))
                .child(div().size(px(13.)).rounded_full().bg(swatch).border_1().border_color(t.ink3))
                .child(name)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_mode(mode, cx)))
        });
        div()
            .relative()
            .flex()
            .child(
                div().absolute().top_0().h_full().w(relative(1. / 3.)).rounded(px(6.)).bg(t.hover).with_spring(
                    "mode",
                    glide(Mode::ALL.iter().position(|m| m.0 == t.mode).unwrap_or(0) as f32),
                    |d, i| d.left(relative(i / 3.)),
                ),
            )
            .children(modes)
    }

    /// Continue reading, in the colour of the book you left.
    fn band(&mut self, g: &Grid, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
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

    fn toolbar(&self, g: &Grid, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let title: SharedString = match &self.folder {
            None => "All books".into(),
            Some(f) if f.is_empty() => "Not in a folder".into(),
            Some(f) => f.rsplit('/').next().unwrap_or(f).to_string().into(),
        };
        // The folders above this one, each a way back up.
        let mut above = Vec::new();
        let mut up = self.folder.as_deref().and_then(parent);
        while let Some(f) = up {
            up = parent(&f);
            above.insert(0, f);
        }
        let trail = (!above.is_empty()).then(|| {
            div().flex().min_w_0().overflow_hidden().text_size(px(13.)).line_height(px(18.)).text_color(t.ink3).children(
                above.into_iter().enumerate().map(|(i, f)| {
                    let leaf = f.rsplit('/').next().unwrap_or(&f).to_string();
                    div()
                        .flex()
                        .min_w_0()
                        .when(i > 0, |d| d.child(div().flex_none().px(px(6.)).child("/")))
                        .child(
                            div()
                                .id(("above", i))
                                .min_w_0()
                                .truncate()
                                .cursor_pointer()
                                .hover(|s| s.text_color(t.ink))
                                .child(leaf)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.show_folder(Some(f.clone()), cx)
                                })),
                        )
                }),
            )
        });
        let focused = gpui::Focusable::focus_handle(self.search.read(cx), cx).is_focused(window);
        let searching = self.searching(cx);
        const FORMATS: [f32; 3] = [44., 48., 54.];
        let at = match self.format {
            None => 0,
            Some(Format::Pdf) => 1,
            Some(Format::Epub) => 2,
        };
        // The switch slides to what you picked, and stretches to fit it.
        let thumb = div()
            .absolute()
            .top(px(3.))
            .h(px(30.))
            .rounded(px(4.))
            .bg(t.hover)
            .with_spring("format-left", glide(FORMATS[..at].iter().sum()), |d, x| d.left(px(3. + x)))
            .with_spring("format-width", glide(FORMATS[at]), |d, w| d.map_element(|d| d.w(px(w))));
        let formats = [("All", None), ("PDF", Some(Format::Pdf)), ("EPUB", Some(Format::Epub))];
        div()
            .w_full()
            .h(px(TOOLBAR))
            .px(px(g.inset))
            .flex()
            .items_center()
            .gap(px(12.))
            .bg(t.bg)
            .child(
                div().flex_1().min_w_0().children(trail).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(24.))
                                .line_height(px(30.))
                                .font_weight(FontWeight::BOLD)
                                .child(title),
                        )
                        .child(div().flex_none().text_color(t.ink3).child(count(self.shown.len()))),
                ),
            )
            .child(
                div()
                    .id("search")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .w(px(240.))
                    .h(px(36.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .bg(t.sunk)
                    .border_2()
                    .border_color(if focused { t.ink } else { t.sunk })
                    .child(
                        div()
                            .font_family("Segoe Fluent Icons")
                            .text_color(t.ink3)
                            .child("\u{E721}"),
                    )
                    .child(div().flex_1().min_w_0().overflow_hidden().child(self.search.clone()))
                    .when(!searching && !focused, |d| {
                        d.child(
                            div()
                                .px(px(6.))
                                .rounded(px(4.))
                                .bg(t.hover)
                                .text_size(px(12.))
                                .text_color(t.ink2)
                                .child("Ctrl K"),
                        )
                    })
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        let handle = gpui::Focusable::focus_handle(this.search.read(cx), cx);
                        window.focus(&handle, cx);
                    })),
            )
            .child(
                div().relative().flex().flex_none().p(px(3.)).rounded(px(6.)).bg(t.sunk).child(thumb).children(
                    formats.into_iter().enumerate().map(|(i, (label, format))| {
                        let on = self.format == format;
                        div()
                            .id(("format", i))
                            .w(px(FORMATS[i]))
                            .h(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .text_size(px(13.))
                            .cursor_pointer()
                            .text_color(if on { t.ink } else { t.ink2 })
                            .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .when(!on, |d| d.hover(|s| s.text_color(t.ink)))
                            .child(label)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.format = format;
                                this.refilter(cx);
                            }))
                    }),
                ),
            )
            .child(
                icon_button("refresh", "\u{E72C}", t.ink2, t.hover)
                    .tooltip(tip("Look for new books", "", t))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh(cx))),
            )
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
            .child(crate::app::heading(head))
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

    /// A to Z down the right edge. It's a colour map of the shelf.
    fn rail(&self, g: &Grid, from_top: f32, cx: &mut Context<Self>) -> impl IntoElement {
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

    /// Bring a row to just under the toolbar.
    fn scroll_to_row(&mut self, row: usize, row_h: f32) {
        self.grid.scroll_to(if row == 0 {
            ListOffset { item_ix: 1, offset_in_item: px(0.) }
        } else {
            ListOffset { item_ix: row + 1, offset_in_item: px(row_h - TOOLBAR) }
        });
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

    pub fn library_key(
        &mut self,
        key: &str,
        ctrl: bool,
        shift: bool,
        typing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let was_g = std::mem::take(&mut self.shelf_g);
        let g = self.grid(window);
        let last = self.shown.len().saturating_sub(1);
        let step = |c: Option<usize>, d: isize| match c {
            None => 0,
            Some(c) => c.saturating_add_signed(d).min(last),
        };
        if self.galleries.open.is_some() {
            let find = key == "/" || (ctrl && matches!(key, "k" | "f"));
            if !find && key != "escape" {
                return !ctrl && self.gallery_key(key, shift, was_g, window);
            }
            self.show_gallery(None);
            if !find {
                return true;
            }
        }
        match key {
            "k" | "f" if ctrl => {
                let handle = gpui::Focusable::focus_handle(self.search.read(cx), cx);
                window.focus(&handle, cx);
                return true;
            }
            "/" if !typing => {
                let handle = gpui::Focusable::focus_handle(self.search.read(cx), cx);
                window.focus(&handle, cx);
                return true;
            }
            "escape" => {
                if self.searching(cx) {
                    self.search.update(cx, |s, cx| s.clear(cx));
                } else if !typing && let Some(f) = &self.folder {
                    // Up one level at a time.
                    let up = parent(f);
                    self.show_folder(up, cx);
                }
                window.focus(&self.focus, cx);
                return true;
            }
            "enter" => {
                let slot = self.cursor.or(typing.then_some(0));
                if let Some(&i) = slot.and_then(|s| self.shown.get(s)) {
                    window.focus(&self.focus, cx);
                    self.open(self.books[i].clone(), cx);
                }
                return true;
            }
            _ => {}
        }
        if self.shown.is_empty() {
            return false;
        }
        // Vim: hjkl move, gg and G go to the ends, d and u move by three rows.
        let key = match key {
            _ if typing || ctrl => key,
            "h" => "left",
            "j" => "down",
            "k" => "up",
            "l" => "right",
            _ => key,
        };
        let to = match key {
            "g" if !typing && !ctrl && shift => last,
            "g" if !typing && !ctrl && was_g => 0,
            "g" if !typing && !ctrl => {
                self.shelf_g = true;
                return true;
            }
            "d" if !typing => step(self.cursor, 3 * g.cols as isize),
            "u" if !typing => step(self.cursor, -3 * g.cols as isize),
            "down" if typing => 0,
            "down" => step(self.cursor, g.cols as isize),
            "up" if !typing => step(self.cursor, -(g.cols as isize)),
            "left" if !typing => step(self.cursor, -1),
            "right" if !typing => step(self.cursor, 1),
            _ => return false,
        };
        if typing {
            window.focus(&self.focus, cx);
        }
        self.cursor = Some(to);
        self.scroll_to_row(to / g.cols, g.row());
        true
    }
}
