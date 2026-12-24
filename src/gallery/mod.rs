//! Galleries: library pages put together from sections. Agents compose them, flyleaf draws them.
mod guide;
mod view;

use crate::{
    app::Flyleaf,
    books::library::{Book, Format},
    store,
    ui::scroll::Scroller,
};
use anyhow::{Context as _, Result, ensure};
use gpui::{Context, ListAlignment, ListState, Window, px};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const FILE: &str = "galleries.json";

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

pub struct Galleries {
    pub all: Vec<Gallery>,
    pub open: Option<String>,
    /// The page about galleries is on show instead of one.
    pub guide: bool,
    /// The words last copied from it.
    copied: Option<usize>,
    shown: Vec<Vec<Shown>>,
    expanded: HashSet<usize>,
    removing: bool,
    list: ListState,
    scroll: Scroller,
    shape: Option<(String, usize, usize)>,
}

impl Galleries {
    pub fn load() -> Self {
        let all = store::load(FILE);
        let path = store::data_dir().join(FILE);
        if all.is_none() && path.exists() {
            // Someone's curation is in there. Set it aside rather than write over it.
            let _ = std::fs::rename(&path, path.with_extension("broken.json"));
        }
        Self {
            all: all.unwrap_or_default(),
            open: None,
            guide: false,
            copied: None,
            shown: Vec::new(),
            expanded: HashSet::new(),
            removing: false,
            list: ListState::new(0, ListAlignment::Top, px(600.)),
            scroll: Scroller::default(),
            shape: None,
        }
    }

    pub fn get(&self, id: &str) -> Result<&Gallery> {
        self.all.iter().find(|g| g.id == id).with_context(|| format!("No gallery has the id \u{201c}{id}\u{201d}. See list_galleries."))
    }

    fn save(&self) -> Result<()> {
        store::save(FILE, &self.all)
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
        self.galleries.guide = false;
        self.galleries.copied = None;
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
        let Galleries { list, scroll, .. } = &mut self.galleries;
        let page = window.viewport_size().height.as_f32() - 72.;
        match key {
            "j" | "down" => scroll.by(80.),
            "k" | "up" => scroll.by(-80.),
            "d" => scroll.by(page / 2.),
            "u" => scroll.by(-page / 2.),
            "space" if shift => scroll.by(60. - page),
            "pageup" => scroll.by(60. - page),
            "space" | "pagedown" => scroll.by(page - 60.),
            "g" if shift || was_g => {
                scroll.stop();
                if shift { list.scroll_to_end() } else { list.scroll_to(Default::default()) }
            }
            "home" | "end" => {
                scroll.stop();
                if key == "end" { list.scroll_to_end() } else { list.scroll_to(Default::default()) }
            }
            "g" => self.shelf_g = true,
            _ => return false,
        }
        true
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
