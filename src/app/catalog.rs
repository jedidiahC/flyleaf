//! Which books there are, and which of them the shelf shows.
use crate::{
    app::Flyleaf,
    books::{epub, library::{self, Book, parent}},
    store,
    welcome,
};
use gpui::Context;
use std::{collections::HashSet, path::Path, time::{Duration, Instant}};

impl Flyleaf {
    /// Look again because someone asked, so say what came of it.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.said = None;
        self.look_again(true, cx);
    }

    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        self.look_again(false, cx);
    }

    pub fn say(&mut self, what: String, cx: &mut Context<Self>) {
        const LONG: Duration = Duration::from_secs(4);
        self.said = Some((what.into(), Instant::now()));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LONG).await;
            this.update(cx, |this, cx| {
                if this.said.as_ref().is_some_and(|s| s.1.elapsed() >= LONG) {
                    this.said = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn look_again(&mut self, asked: bool, cx: &mut Context<Self>) {
        let Some(root) = self.state.root.clone() else { return };
        let at = root.clone();
        let scan = cx.background_executor().spawn(async move { library::scan(&at) });
        cx.spawn(async move |this, cx| {
            let found = scan.await;
            this.update(cx, |this, cx| {
                match found {
                    Ok(books) => {
                        this.notice = None;
                        if !this.books.is_empty() {
                            let had: HashSet<&Path> = this.books.iter().map(|b| b.path.as_path()).collect();
                            let new = books.iter().filter(|b| !had.contains(b.path.as_path())).count();
                            let gone = (had.len() + new).saturating_sub(books.len());
                            if let Some(news) = news(new, gone, asked) {
                                this.say(news, cx);
                            }
                        }
                        if let Err(e) = store::save("shelf.json", &(root, &books)) {
                            eprintln!("saving shelf: {e:#}");
                        }
                        this.set_books(books, cx);
                    }
                    Err(_) => {
                        this.notice = Some(
                            format!("Can't reach {}. Is Google Drive running?", root.display()).into(),
                        )
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn learn(&mut self, key: &str, names: Option<epub::Names>) {
        let Some(names) = names else { return };
        if self.names.get(key) != Some(&names) {
            self.names.insert(key.to_string(), names);
            if let Err(e) = store::save("names.json", &self.names) {
                eprintln!("saving names: {e:#}");
            }
        }
    }

    pub fn set_books(&mut self, mut books: Vec<Book>, cx: &mut Context<Self>) {
        // Read again each time, so refreshing the shelf picks up changes.
        let shelves: library::Shelves = store::load("shelves.json").unwrap_or_default();
        let root = self.state.root.clone().unwrap_or_default();
        for b in &mut books {
            b.folder = shelves.folder(&root, &b.path);
            if let Some((title, author)) = self.names.get(&b.key()) {
                b.title = title.clone();
                b.author = author.clone().or(b.author.take());
            }
        }
        library::sort(&mut books);
        self.folders = library::folders(&books);
        // The folder on show may have gone since the last look.
        while let Some(f) = self.folder.take() {
            if self.folders.iter().any(|x| x.0 == f) {
                self.folder = Some(f);
                break;
            }
            self.folder = parent(&f);
        }
        self.first = if self.state.progress.is_empty() { welcome::first_books(&books) } else { Vec::new() };
        self.books = books;
        self.refilter(cx);
        self.resolve_gallery();
        if self.restoring && !self.books.is_empty() {
            self.restoring = false;
            self.restore_tabs(self.open_on_start.is_none() && self.active.is_none(), cx);
        }
        if let Some(want) = self.open_on_start.take() {
            let low = want.to_lowercase();
            let found = self
                .books
                .iter()
                .find(|b| b.path == Path::new(&want) || b.title.to_lowercase().contains(&low))
                .cloned();
            match found {
                Some(book) => self.open(book, cx),
                None => self.open_on_start = Some(want),
            }
        }
    }

    /// Show a folder, unfolding the sidebar down to it.
    pub fn show_folder(&mut self, folder: Option<String>, cx: &mut Context<Self>) {
        let mut up = folder.as_deref().and_then(parent);
        let mut changed = false;
        while let Some(f) = up {
            up = parent(&f);
            changed |= self.state.open_folders.insert(f);
        }
        if changed {
            self.save_state();
        }
        self.folder = folder;
        self.refilter(cx);
    }

    pub fn fold(&mut self, folder: &str, open: bool, cx: &mut Context<Self>) {
        let changed = if open {
            self.unfolded = Some((folder.to_string(), Instant::now()));
            self.state.open_folders.insert(folder.to_string())
        } else {
            self.state.open_folders.remove(folder)
        };
        if changed {
            self.save_state();
            cx.notify();
        }
    }

    pub fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).text().to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        self.shown = (0..self.books.len())
            .filter(|&i| {
                let b = &self.books[i];
                if self.folder.as_ref().is_some_and(|f| !b.is_in(f))
                    || self.format.is_some_and(|f| f != b.format)
                {
                    return false;
                }
                b.matches(&words)
            })
            .collect();
        self.cursor = None;
        self.hovered = None;
        self.grid_shape = (0, 0);
        cx.notify();
    }

    pub fn searching(&self, cx: &gpui::App) -> bool {
        !self.search.read(cx).text().is_empty()
    }
}

/// How many books came and went, if that's worth saying.
fn news(new: usize, gone: usize, asked: bool) -> Option<String> {
    use crate::ui::widgets::count;
    match (new, gone) {
        (0, 0) => asked.then(|| "Nothing new. The shelf is up to date.".into()),
        (n, 0) => Some(format!("{} new on the shelf", count(n))),
        (0, g) => Some(format!("{} no longer in the folder", count(g))),
        (n, g) => Some(format!("{} new on the shelf, {} gone", count(n), crate::ui::widgets::commas(g))),
    }
}
