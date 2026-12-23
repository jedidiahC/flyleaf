//! The shelf: which books exist, what they're called, and where you stopped reading.
pub use crate::data_dir::data_dir;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::{
        Condvar, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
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
    /// Where it sits in the sidebar, like "Computer Science/Databases"; empty for loose files.
    /// Worked out from the path and `Shelves` each time, never stored.
    #[serde(skip)]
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

    /// Is it in this folder, or anywhere below it?
    pub fn is_in(&self, folder: &str) -> bool {
        self.folder == folder || (!folder.is_empty() && is_below(&self.folder, folder))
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

/// `path` is somewhere under `folder`, but not `folder` itself.
pub fn is_below(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

/// Books shelved somewhere other than their folder on disk, from `shelves.json`. Keys are files or
/// folders relative to the library root, values are where they belong. Files themselves never move.
#[derive(Default, Deserialize)]
#[serde(transparent)]
pub struct Shelves(HashMap<String, String>);

impl Shelves {
    pub fn folder(&self, root: &Path, path: &Path) -> String {
        let rel = path.strip_prefix(root).unwrap_or(path);
        let parts: Vec<_> = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect();
        let dirs = parts.len().saturating_sub(1);
        // The file's own entry first, then its nearest folder; deeper folders carry on from there.
        for n in (1..=parts.len()).rev() {
            if let Some(to) = self.0.get(&parts[..n].join("/")) {
                let to = to.trim_matches('/').to_string();
                let rest = parts.get(n..dirs).unwrap_or_default().iter().map(|p| p.to_string());
                return std::iter::once(to).chain(rest).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("/");
            }
        }
        parts[..dirs].join("/")
    }
}

/// Every folder with the number of books in and below it, parents before children.
/// Biggest first at each level, loose files last.
pub fn folders(books: &[Book]) -> Vec<(String, usize)> {
    fn walk(at: &str, inside: &BTreeMap<&str, Vec<(&str, usize)>>, out: &mut Vec<(String, usize)>) {
        for &(name, n) in inside.get(at).into_iter().flatten() {
            out.push((name.to_string(), n));
            walk(name, inside, out);
        }
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut loose = 0;
    for b in books {
        if b.folder.is_empty() {
            loose += 1;
            continue;
        }
        let ends = b.folder.match_indices('/').map(|(i, _)| i).chain([b.folder.len()]);
        for end in ends {
            *counts.entry(&b.folder[..end]).or_default() += 1;
        }
    }
    let mut inside: BTreeMap<&str, Vec<(&str, usize)>> = BTreeMap::new();
    for (name, n) in counts {
        inside.entry(name.rsplit_once('/').map_or("", |p| p.0)).or_default().push((name, n));
    }
    for level in inside.values_mut() {
        level.sort_by_key(|&(name, n)| (std::cmp::Reverse(n), name));
    }
    let mut out = Vec::new();
    walk("", &inside, &mut out);
    if loose > 0 {
        out.push((String::new(), loose));
    }
    out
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
    /// Whose library it is, if they said.
    pub name: String,
    /// Folders unfolded in the sidebar.
    pub open_folders: BTreeSet<String>,
    /// Plugins you've turned on. None are to begin with.
    pub plugins: BTreeSet<String>,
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

/// Folders read at once. Drive answers slowly but doesn't mind being asked several things.
const SCANNERS: usize = 16;

/// Walk the root using names and sizes only. Never opens a file, so Drive downloads nothing.
pub fn scan(root: &Path) -> std::io::Result<Vec<Book>> {
    scan_with(root, &|_| true)
}

/// Scan, handing over each folder's books as they're found. Stops early once `keep_going` says no.
pub fn scan_with(root: &Path, keep_going: &(dyn Fn(&[Book]) -> bool + Sync)) -> std::io::Result<Vec<Book>> {
    // An unreadable root is an error; an unreadable subfolder is just skipped.
    fs::read_dir(root)?;
    // Folders waiting to be read, and how many are waiting or being read. None left means done.
    let todo = Mutex::new((vec![root.to_path_buf()], 1usize));
    let more = Condvar::new();
    let stopped = AtomicBool::new(false);
    let scanner = || {
        let mut books = Vec::new();
        loop {
            let mut guard = more.wait_while(todo.lock().unwrap(), |(dirs, left)| dirs.is_empty() && *left > 0).unwrap();
            let Some(dir) = guard.0.pop() else { return books };
            drop(guard);
            let had = books.len();
            let mut inside = scan_folder(&dir, &mut books);
            if stopped.load(Relaxed) || !keep_going(&books[had..]) {
                stopped.store(true, Relaxed);
                inside.clear();
            }
            let mut guard = todo.lock().unwrap();
            guard.1 += inside.len();
            guard.1 -= 1;
            guard.0.extend(inside);
            if stopped.load(Relaxed) {
                guard.1 -= guard.0.len();
                guard.0.clear();
            }
            more.notify_all();
        }
    };
    let mut books: Vec<Book> = std::thread::scope(|s| {
        let all: Vec<_> = (0..SCANNERS).map(|_| s.spawn(scanner)).collect();
        all.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    if stopped.load(Relaxed) {
        return Err(std::io::ErrorKind::Interrupted.into());
    }
    sort(&mut books);
    Ok(books)
}

/// Add the books in one folder and return the folders inside it.
fn scan_folder(dir: &Path, books: &mut Vec<Book>) -> Vec<PathBuf> {
    let mut inside = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else { return inside };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() {
            if !entry.file_name().to_string_lossy().starts_with('.') {
                inside.push(path);
            }
            continue;
        }
        let format = match path.extension().and_then(|e| e.to_str()) {
            Some(e) if e.eq_ignore_ascii_case("pdf") => Format::Pdf,
            Some(e) if e.eq_ignore_ascii_case("epub") => Format::Epub,
            _ => continue,
        };
        let (title, author) = clean_name(&path.file_stem().unwrap_or_default().to_string_lossy());
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        books.push(Book { path, title, author, folder: String::new(), format, size });
    }
    inside
}

/// By title. The path settles ties, so copies don't swap places from one scan to the next.
pub fn sort(books: &mut [Book]) {
    books.sort_by_cached_key(|b| (b.letter(), b.sort_title().to_lowercase(), b.path.clone()));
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

    fn book(folder: &str) -> Book {
        Book {
            path: PathBuf::new(),
            title: String::new(),
            author: None,
            folder: folder.into(),
            format: Format::Pdf,
            size: 0,
        }
    }

    #[test]
    fn scanning() {
        let root = std::env::temp_dir().join(format!("flyleaf-scan-{}", std::process::id()));
        for i in 0..60 {
            let dir = root.join(format!("{}/{}/deep", i % 7, i));
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join(format!("Book {i}.PDF")), "x").unwrap();
            fs::write(dir.join("Same.epub"), "").unwrap();
            fs::write(dir.join("notes.txt"), "").unwrap();
        }
        fs::create_dir_all(root.join(".hidden")).unwrap();
        fs::write(root.join(".hidden/no.pdf"), "").unwrap();
        fs::write(root.join("loose.pdf"), "xyz").unwrap();
        let books = scan(&root).unwrap();
        let again = scan(&root).unwrap();
        let handed = Mutex::new(0);
        scan_with(&root, &|b| {
            *handed.lock().unwrap() += b.len();
            true
        })
        .unwrap();
        assert_eq!(handed.into_inner().unwrap(), 121);
        assert!(scan_with(&root, &|b| b.is_empty()).is_err());
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(books.len(), 121);
        assert!(books.iter().any(|b| b.title == "loose" && b.size == 3));
        assert!(books.iter().map(|b| &b.path).eq(again.iter().map(|b| &b.path)));
        assert!(scan(&root).is_err());
    }

    /// `cargo test --release huge -- --ignored --nocapture`, with FLYLEAF_SCAN to time a real folder.
    #[test]
    #[ignore]
    fn huge() {
        let time = |what: &str, t: std::time::Instant| println!("{what}: {:.1?}", t.elapsed());
        if let Some(root) = std::env::var_os("FLYLEAF_SCAN") {
            for _ in 0..3 {
                let t = std::time::Instant::now();
                let n = scan(Path::new(&root)).unwrap().len();
                time(&format!("scan, {n} books"), t);
            }
        }
        let mut books: Vec<_> = (0..100_000u64)
            .map(|i| Book {
                title: format!("The {:x} Book", i.wrapping_mul(0x9E37_79B9_7F4A_7C15)),
                path: format!("lib/{}/{}/{i}.pdf", i % 40, i % 900).into(),
                ..book("")
            })
            .collect();
        let t = std::time::Instant::now();
        for b in &mut books {
            b.folder = Shelves::default().folder(Path::new("lib"), &b.path);
            std::hint::black_box(b.key());
        }
        time("shelve 100,000", t);
        let t = std::time::Instant::now();
        sort(&mut books);
        time("sort 100,000", t);
        let t = std::time::Instant::now();
        folders(&books);
        time("folders 100,000", t);
    }

    #[test]
    fn shelving() {
        let s: Shelves = serde_json::from_str(
            r#"{"CS/dump": "CS/Papers", "CS/dump/b.pdf": "CS/Databases/Oracle", "Junk": ""}"#,
        )
        .unwrap();
        let root = Path::new("lib");
        let at = |p: &str| s.folder(root, &root.join(p));
        assert_eq!(at("a.pdf"), "");
        assert_eq!(at("Art/a.pdf"), "Art");
        assert_eq!(at("Art/Old/a.pdf"), "Art/Old");
        assert_eq!(at("CS/dump/a.pdf"), "CS/Papers");
        assert_eq!(at("CS/dump/2020/a.pdf"), "CS/Papers/2020");
        assert_eq!(at("CS/dump/b.pdf"), "CS/Databases/Oracle");
        assert_eq!(at("CS/dumpling/a.pdf"), "CS/dumpling");
        assert_eq!(at("Junk/a.pdf"), "");
    }

    #[test]
    fn folder_tree() {
        let books: Vec<_> = ["CS/DB", "CS", "", "CS/AI", "CS/AI/Nets", "CSS", "CS/AI"].map(book).into();
        let tree = folders(&books);
        let want = [("CS", 5), ("CS/AI", 3), ("CS/AI/Nets", 1), ("CS/DB", 1), ("CSS", 1), ("", 1)];
        assert_eq!(tree, want.map(|(f, n)| (f.to_string(), n)));
        for (f, n) in &tree {
            assert_eq!(books.iter().filter(|b| b.is_in(f)).count(), *n, "{f}");
        }
    }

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
