//! The shelf: which books exist, what they're called, and where you stopped reading.
pub use crate::data_dir::data_dir;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    #[serde(rename = "pdf", alias = "Pdf")]
    Pdf,
    #[serde(rename = "epub", alias = "Epub")]
    Epub,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Book {
    pub path: PathBuf,
    pub title: String,
    pub author: Option<String>,
    /// Top-level folder inside the library root; empty for loose files.
    pub folder: String,
    pub format: Format,
    pub size: u64,
}

impl Book {
    /// What the title sorts under: "The Animator's Survival Kit" lives at A.
    pub fn sort_title(&self) -> &str {
        let t = self.title.trim_start_matches(|c: char| !c.is_alphanumeric());
        for article in ["the ", "an ", "a "] {
            if t.get(..article.len()).is_some_and(|s| s.eq_ignore_ascii_case(article)) {
                return t[article.len()..].trim_start();
            }
        }
        t
    }

    /// 0..26 for A..Z, 26 for everything else.
    pub fn letter(&self) -> usize {
        match self.sort_title().chars().next().map(|c| c.to_ascii_uppercase()) {
            Some(c @ 'A'..='Z') => c as usize - 'A' as usize,
            _ => 26,
        }
    }

    /// Does every word (already lowercase) turn up in the title, author or filename?
    pub fn matches(&self, words: &[&str]) -> bool {
        if words.is_empty() {
            return true;
        }
        let name = self.path.file_name().unwrap_or_default().to_string_lossy();
        let hay = format!("{} {} {name}", self.title, self.author.as_deref().unwrap_or("")).to_lowercase();
        words.iter().all(|w| hay.contains(w))
    }

    /// Stable name for this book's files in our cache.
    pub fn key(&self) -> String {
        let mut h = DefaultHasher::new();
        self.path.hash(&mut h);
        self.size.hash(&mut h);
        format!("{:016x}", h.finish())
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Progress {
    /// Page (PDF) or block (EPUB) at the top of the window.
    pub item: usize,
    pub total: usize,
    pub opened_at: u64,
    /// A sentence from where you stopped (EPUB only).
    #[serde(default)]
    pub quote: Option<String>,
    /// Vim marks: letter to page or block.
    #[serde(default)]
    pub marks: std::collections::BTreeMap<char, usize>,
    /// How this PDF was last set up.
    #[serde(default)]
    pub view: crate::read_pdf::View,
    /// Text size chosen for this EPUB.
    #[serde(default)]
    pub font_size: Option<f32>,
}

impl Progress {
    pub fn percent(&self) -> u32 {
        if self.total < 2 { return 100 }
        (self.item as f32 / (self.total - 1) as f32 * 100.0).round().min(100.0) as u32
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub root: Option<PathBuf>,
    pub theme: String,
    pub font_size: f32,
    pub progress: HashMap<String, Progress>,
    /// Books open in tabs, and the one last read.
    pub tabs: Vec<String>,
    pub last_tab: Option<String>,
}

pub fn load<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_slice(&fs::read(data_dir().join(name)).ok()?).ok()
}

/// Write to a sibling then rename, so a crash can't leave half a file.
pub fn save<T: Serialize>(name: &str, value: &T) -> anyhow::Result<()> {
    let dir = data_dir();
    fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("{name}.tmp"));
    fs::write(&tmp, serde_json::to_vec(value)?)?;
    fs::rename(tmp, dir.join(name))?;
    Ok(())
}

/// Walk the root using names and sizes only. Never opens a file, so Drive downloads nothing.
pub fn scan(root: &Path) -> std::io::Result<Vec<Book>> {
    let mut books = Vec::new();
    // An unreadable root is an error; an unreadable subfolder is just skipped.
    fs::read_dir(root)?;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() {
                if !entry.file_name().to_string_lossy().starts_with('.') {
                    stack.push(path);
                }
                continue;
            }
            let format = match path.extension().and_then(|e| e.to_str()) {
                Some(e) if e.eq_ignore_ascii_case("pdf") => Format::Pdf,
                Some(e) if e.eq_ignore_ascii_case("epub") => Format::Epub,
                _ => continue,
            };
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let (title, author) = clean_name(&stem);
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let folder = if rel.components().count() > 1 {
                rel.components().next().unwrap().as_os_str().to_string_lossy().into_owned()
            } else {
                String::new()
            };
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            books.push(Book { path, title, author, folder, format, size });
        }
    }
    sort(&mut books);
    Ok(books)
}

pub fn sort(books: &mut [Book]) {
    books.sort_by_cached_key(|b| (b.letter(), b.sort_title().to_lowercase()));
}

/// Turn a filename into something you'd print on a spine.
pub fn clean_name(stem: &str) -> (String, Option<String>) {
    let spaced = if stem.contains(' ') { stem.to_string() } else { stem.replace(['_', '-'], " ") };
    let spaced = spaced.replace('_', " ");
    let mut s = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    // Trailing "(2018)", "(cgo18)", "[scan]".
    while let Some(open) = s.rfind([' ']).and_then(|_| s.rfind(['(', '['])) {
        if open == 0 || !s.ends_with([')', ']']) {
            break;
        }
        s = s[..open].trim_end().to_string();
    }
    // "Author - Title" is only trusted when the left side looks like people.
    if let Some((left, right)) = s.split_once(" - ") {
        let words = left.split_whitespace().count();
        let people = (2..=8).contains(&words)
            && left.split([' ', ',']).filter(|w| !w.is_empty()).all(|w| {
                w == "and" || w == "&" || w.chars().next().is_some_and(char::is_uppercase)
            })
            && !left.chars().any(|c| c.is_ascii_digit())
            && (left.contains(',') || words <= 3);
        if people && !right.trim().is_empty() {
            return (right.trim().to_string(), Some(left.trim().to_string()));
        }
    }
    (s, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        let c = |s| clean_name(s);
        assert_eq!(c("DESTRUCTION_AND_CREATION"), ("DESTRUCTION AND CREATION".into(), None));
        assert_eq!(
            c("Steve Schoger, Adam Wathan - Refactoring UI (2018)"),
            ("Refactoring UI".into(), Some("Steve Schoger, Adam Wathan".into()))
        );
        assert_eq!(
            c("Andrew Loomis - Successful Drawing"),
            ("Successful Drawing".into(), Some("Andrew Loomis".into()))
        );
        assert_eq!(c("SPARC - v9 Architecture Manual"), ("SPARC - v9 Architecture Manual".into(), None));
        assert_eq!(c("the-basics-of-ux-design"), ("the basics of ux design".into(), None));
        assert_eq!(c("(untitled)").0, "(untitled)");
        assert_eq!(c("华文").0, "华文");
    }
}
