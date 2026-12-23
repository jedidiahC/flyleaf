//! Galleries: library pages put together from sections. Agents compose them, flyleaf draws them.
use crate::{
    app::{Flyleaf, heading, icon_button},
    cover::{cover, motif},
    library::{self, Book, Format},
    theme::{Tint, alpha},
};
use anyhow::{Context as _, Result, ensure};
use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, ListAlignment, ListState, Stateful, Window, div, list,
    prelude::*, px,
};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const FILE: &str = "galleries.json";
const GAP: f32 = 26.;
/// Lines of words stay readable however wide the window is.
const MEASURE: f32 = 680.;
const LINE: f32 = 880.;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gallery {
    #[serde(default)]
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Letter whose colour the header wears.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<char>,
    pub sections: Vec<Section>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Feature,
    Row,
    Grid,
    List,
    Path,
    Text,
    Quote,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub books: Vec<Entry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<Query>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    /// Book key.
    pub book: String,
    /// Remembered so a book that leaves the library still has a name.
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Positions as people count them, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Unread,
    Reading,
    Finished,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<Format>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<Status>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

impl Gallery {
    /// 0..27, like a book's: galleries take their colour from the alphabet too.
    pub fn letter(&self) -> usize {
        let first = self.colour.or_else(|| self.title.chars().find(|c| c.is_alphanumeric()));
        match first.map(|c| c.to_ascii_uppercase()) {
            Some(c @ 'A'..='Z') => c as usize - 'A' as usize,
            _ => 26,
        }
    }

    fn check(&self) -> Result<()> {
        ensure!(!self.title.trim().is_empty(), "A gallery needs a title.");
        ensure!(self.title.chars().count() <= 120, "The title is too long: 120 characters at most.");
        ensure!((1..=60).contains(&self.sections.len()), "A gallery holds 1 to 60 sections.");
        ensure!(self.colour.is_none_or(|c| c.is_ascii_alphabetic()), "colour is a letter from A to Z.");
        for (i, s) in self.sections.iter().enumerate() {
            let at = format!("sections[{i}]");
            ensure!(s.books.len() <= 300, "{at}: 300 books at most.");
            ensure!(s.books.is_empty() || s.query.is_none(), "{at}: give books or a query, not both.");
            match s.kind {
                Kind::Text => {
                    ensure!(s.title.is_some() || s.note.is_some(), "{at}: a text section needs a title or note.");
                    ensure!(s.books.is_empty() && s.query.is_none(), "{at}: a text section has no books.");
                }
                Kind::Quote => {
                    ensure!(s.note.is_some(), "{at}: put the quotation in note.");
                    ensure!(s.books.len() <= 1 && s.query.is_none(), "{at}: a quote has one source book.");
                }
                Kind::Feature => ensure!(
                    s.books.len() == 1 || s.query.is_some(),
                    "{at}: a feature shows exactly one book."
                ),
                Kind::Path => ensure!(
                    !s.books.is_empty() && s.query.is_none(),
                    "{at}: a path needs its steps listed in books, so each can be ticked off."
                ),
                _ => ensure!(!s.books.is_empty() || s.query.is_some(), "{at}: needs books or a query."),
            }
            for (j, e) in s.books.iter().enumerate() {
                ensure!(e.from != Some(0) && e.to != Some(0), "{at}.books[{j}]: positions start at 1.");
                ensure!(
                    e.from.zip(e.to).is_none_or(|(a, b)| a <= b),
                    "{at}.books[{j}]: `to` comes before `from`."
                );
            }
        }
        Ok(())
    }
}

/// An entry next to the book it means, if that's still in the library.
struct Shown {
    entry: Entry,
    book: Option<Book>,
}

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

pub struct Galleries {
    pub all: Vec<Gallery>,
    pub open: Option<String>,
    shown: Vec<Vec<Shown>>,
    expanded: HashSet<usize>,
    removing: bool,
    list: ListState,
    shape: Option<(String, usize, usize)>,
}

impl Galleries {
    pub fn load() -> Self {
        let all = library::load(FILE);
        let path = library::data_dir().join(FILE);
        if all.is_none() && path.exists() {
            // Someone's curation is in there. Set it aside rather than write over it.
            let _ = std::fs::rename(&path, path.with_extension("broken.json"));
        }
        Self {
            all: all.unwrap_or_default(),
            open: None,
            shown: Vec::new(),
            expanded: HashSet::new(),
            removing: false,
            list: ListState::new(0, ListAlignment::Top, px(600.)),
            shape: None,
        }
    }

    pub fn get(&self, id: &str) -> Result<&Gallery> {
        self.all.iter().find(|g| g.id == id).with_context(|| format!("No gallery has the id \u{201c}{id}\u{201d}. See list_galleries."))
    }

    fn save(&self) -> Result<()> {
        library::save(FILE, &self.all)
    }
}

fn slug(title: &str) -> String {
    let mut out = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() { "gallery".into() } else { out.into() }
}

impl Flyleaf {
    fn reading_status(&self, b: &Book) -> Status {
        match self.progress(b).map(|p| p.percent()) {
            None => Status::Unread,
            // The last page rarely reaches the top of the window.
            Some(p) if p >= 97 => Status::Finished,
            Some(_) => Status::Reading,
        }
    }

    pub fn matching(&self, q: &Query) -> Vec<&Book> {
        let search = q.search.as_deref().unwrap_or("").to_lowercase();
        let words: Vec<&str> = search.split_whitespace().collect();
        self.books
            .iter()
            .filter(|b| q.folder.as_ref().is_none_or(|f| b.is_in(f)))
            .filter(|b| q.format.is_none_or(|f| f == b.format))
            .filter(|b| q.status.is_none_or(|s| s == self.reading_status(b)))
            .filter(|b| b.matches(&words))
            .take(q.limit.unwrap_or(300).min(5000))
            .collect()
    }

    /// Check it, find its books, store it. Returns its id.
    pub fn save_gallery(&mut self, mut new: Gallery) -> Result<String> {
        new.check()?;
        let old = if new.id.is_empty() { None } else { Some(self.galleries.get(&new.id)?.clone()) };
        for (i, s) in new.sections.iter_mut().enumerate() {
            for (j, e) in s.books.iter_mut().enumerate() {
                match self.find_book(&e.book) {
                    Ok(book) => {
                        e.book = book.key();
                        e.title = book.title;
                    }
                    // Saving a gallery back shouldn't fail because one of its books went away.
                    Err(why) => {
                        let mut before = old.iter().flat_map(|g| &g.sections).flat_map(|s| &s.books);
                        let known = before.find(|o| o.book == e.book);
                        e.title = known.map(|o| o.title.clone()).with_context(|| format!("sections[{i}].books[{j}]: {why}"))?;
                    }
                }
                if e.done.is_none() && s.kind == Kind::Path {
                    let mut before = old.iter().flat_map(|g| &g.sections).filter(|s| s.kind == Kind::Path);
                    e.done = before
                        .find_map(|s| s.books.iter().find(|o| (&o.book, o.from, o.to) == (&e.book, e.from, e.to)))
                        .and_then(|o| o.done);
                }
            }
            if let Some(q) = &mut s.query
                && let Some(f) = &mut q.folder
            {
                *f = self.find_folder(f).with_context(|| format!("sections[{i}]"))?;
            }
        }
        let all = self.galleries.all.clone();
        if old.is_some() {
            let at = self.galleries.all.iter().position(|g| g.id == new.id).unwrap();
            self.galleries.all[at] = new.clone();
        } else {
            let base = slug(&new.title);
            new.id = std::iter::once(base.clone())
                .chain((2..).map(|n| format!("{base}-{n}")))
                .find(|id| all.iter().all(|g| g.id != *id))
                .unwrap();
            self.galleries.all.push(new.clone());
        }
        if let Err(e) = self.galleries.save() {
            self.galleries.all = all;
            return Err(e.context("Couldn't save the gallery"));
        }
        self.resolve_gallery();
        Ok(new.id)
    }

    pub fn remove_gallery(&mut self, id: &str) -> Result<()> {
        self.galleries.get(id)?;
        self.galleries.all.retain(|g| g.id != id);
        if self.galleries.open.as_deref() == Some(id) {
            self.show_gallery(None);
        }
        self.galleries.save()
    }

    pub fn show_gallery(&mut self, id: Option<String>) {
        if self.galleries.open != id {
            self.galleries.open = id;
            self.galleries.expanded.clear();
            self.galleries.shape = None;
        }
        self.galleries.removing = false;
        self.hovered = None;
        self.cursor = None;
        self.resolve_gallery();
    }

    /// Match entries to books. Done when something changes, not on every frame.
    pub fn resolve_gallery(&mut self) {
        let open = self.galleries.open.as_ref();
        let sections = open.and_then(|id| self.galleries.all.iter().find(|g| g.id == *id)).map(|g| &g.sections);
        let Some(sections) = sections else {
            self.galleries.shown.clear();
            return;
        };
        let books: HashMap<String, &Book> = self.books.iter().map(|b| (b.key(), b)).collect();
        let shown = sections
            .iter()
            .map(|s| match &s.query {
                Some(q) => {
                    let limit = if s.kind == Kind::Feature { 1 } else { 300 };
                    self.matching(q)
                        .into_iter()
                        .take(limit)
                        .map(|b| Shown {
                            entry: Entry {
                                book: b.key(),
                                title: b.title.clone(),
                                note: None,
                                from: None,
                                to: None,
                                done: None,
                            },
                            book: Some(b.clone()),
                        })
                        .collect()
                }
                None => s
                    .books
                    .iter()
                    .map(|e| Shown { entry: e.clone(), book: books.get(&e.book).map(|b| (*b).clone()) })
                    .collect(),
            })
            .collect();
        self.galleries.shown = shown;
    }

    fn open_entry(&mut self, book: Book, entry: &Entry, exact: bool, cx: &mut Context<Self>) {
        // Coming back to a reading you're halfway through shouldn't restart it.
        let at = self.progress(&book).map(|p| p.item + 1);
        let inside = |at: usize| entry.from.is_some_and(|f| at >= f) && entry.to.is_none_or(|t| at <= t);
        let start = entry.from.filter(|_| exact || !at.is_some_and(inside));
        self.open_at(book, start.map(|p| p - 1), cx);
    }

    fn tick(&mut self, section: usize, item: usize) {
        let id = self.galleries.open.clone();
        let Some(g) = self.galleries.all.iter_mut().find(|g| Some(&g.id) == id.as_ref()) else { return };
        let Some(e) = g.sections.get_mut(section).and_then(|s| s.books.get_mut(item)) else { return };
        e.done = Some(e.done != Some(true));
        if let Err(e) = self.galleries.save() {
            eprintln!("saving galleries: {e:#}");
        }
        self.resolve_gallery();
    }

    pub fn gallery_key(&mut self, key: &str, shift: bool, was_g: bool, window: &Window) -> bool {
        let list = &self.galleries.list;
        let page = window.viewport_size().height.as_f32() - 72.;
        match key {
            "j" | "down" => list.scroll_by(px(80.)),
            "k" | "up" => list.scroll_by(px(-80.)),
            "d" => list.scroll_by(px(page / 2.)),
            "u" => list.scroll_by(px(-page / 2.)),
            "space" if shift => list.scroll_by(px(60. - page)),
            "pageup" => list.scroll_by(px(60. - page)),
            "space" | "pagedown" => list.scroll_by(px(page - 60.)),
            "g" if shift => list.scroll_to_end(),
            "end" => list.scroll_to_end(),
            "home" => list.scroll_to(Default::default()),
            "g" if was_g => list.scroll_to(Default::default()),
            "g" => self.shelf_g = true,
            _ => return false,
        }
        true
    }

    // ---- drawing ----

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
            }
            self.galleries.shape = shape;
        }
        let wide = window.viewport_size().width.as_f32() >= 1100.;
        let this = cx.entity();
        Some(
            list(self.galleries.list.clone(), move |ix, _, cx| {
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
            .size_full()
            .into_any_element(),
        )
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
                                .tooltip(crate::motion::tip("Remove this gallery", "", self.theme))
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn check(section: serde_json::Value) -> Result<()> {
        serde_json::from_value::<Gallery>(json!({ "title": "T", "sections": [section] }))?.check()
    }

    #[test]
    fn sections_say_what_they_need() {
        assert!(check(json!({ "kind": "grid", "query": { "status": "unread" } })).is_ok());
        assert!(check(json!({ "kind": "path", "query": {} })).is_err());
        assert!(check(json!({ "kind": "grid" })).is_err());
        assert!(check(json!({ "kind": "text", "note": "hi" })).is_ok());
        assert!(check(json!({ "kind": "list", "books": [{ "book": "a", "from": 9, "to": 2 }] })).is_err());
        assert!(check(json!({ "kind": "carousel" })).is_err());
    }

    #[test]
    fn ids_come_from_titles() {
        assert_eq!(slug("Drawing, from  Zero!"), "drawing-from-zero");
        assert_eq!(slug("???"), "gallery");
    }
}
