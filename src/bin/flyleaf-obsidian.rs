//! The Obsidian plugin. Which books a note is about is kept in the note itself, as a `flyleaf` property
//! listing files in the library, so links follow a note wherever it goes and Obsidian can query them.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use anyhow::{Context as _, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, Write},
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use yaml_rust2::{Yaml, YamlLoader};

const PROPERTY: &str = "flyleaf";
/// The folder for new notes, unless you choose another.
const FOLDER: &str = "Books";
const FOUND: usize = 30;
const SUGGESTED: usize = 4;
const READERS: usize = 16;

const NOTE: &str = "\u{E70B}";
const LINK: &str = "\u{E71B}";
const ADD: &str = "\u{E710}";
const CROSS: &str = "\u{E711}";

#[derive(Deserialize)]
struct Question {
    id: u64,
    #[serde(default)]
    query: String,
    library: PathBuf,
    book: Book,
    #[serde(default)]
    action: Option<Action>,
}

#[derive(Deserialize)]
struct Book {
    /// Relative to the library, with forward slashes.
    file: String,
    title: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Action {
    Open(PathBuf),
    Link(PathBuf),
    Unlink(PathBuf),
    New(String),
}

/// `settings.json` in the plugin's own folder. All of it is optional.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    vault: Option<PathBuf>,
    /// Where new notes go, inside the vault.
    folder: Option<String>,
}

struct Note {
    path: PathBuf,
    name: String,
    /// Inside the vault; empty at the top.
    folder: String,
    books: Vec<String>,
}

/// What each file said last time, so only notes that changed are read again.
type Seen = HashMap<PathBuf, (Option<SystemTime>, u64, Vec<String>)>;

fn main() {
    let mut seen = Seen::new();
    let mut stdout = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let id = serde_json::from_str::<Value>(&line).map_or(Value::Null, |v| v["id"].clone());
        let answer = if serde_json::from_str::<Value>(&line).is_ok_and(|v| v["ask"] == "settings") {
            check_settings(&id)
        } else {
            serde_json::from_str::<Question>(&line)
                .context("flyleaf asked something this plugin doesn\u{2019}t understand")
                .and_then(|q| answer(&q, &mut seen))
        };
        let answer = answer.unwrap_or_else(|e| json!({ "id": id, "error": format!("{e:#}") }));
        if writeln!(stdout, "{answer}").and_then(|_| stdout.flush()).is_err() {
            break;
        }
    }
}

/// What's used when nothing is chosen, and anything wrong with what is.
fn check_settings(id: &Value) -> Result<Value> {
    let settings = settings()?;
    let found = open_vault();
    let vault = settings.vault.as_ref().or(found.as_ref());
    let folder = vault.map_or(FOLDER.into(), |v| usual_folder(v));
    let error = match vault {
        None => Some("Couldn\u{2019}t find an Obsidian vault. Open one in Obsidian, or choose its folder here.".to_string()),
        Some(v) if !v.is_dir() => Some(format!("Can\u{2019}t reach the vault at {}.", v.display())),
        Some(v) if !v.join(".obsidian").is_dir() => {
            Some("Obsidian hasn\u{2019}t used that folder as a vault yet. Open it in Obsidian first, or notes won\u{2019}t open.".into())
        }
        Some(_) => None,
    };
    Ok(json!({ "id": id, "error": error, "defaults": { "vault": found, "folder": folder } }))
}

fn answer(q: &Question, seen: &mut Seen) -> Result<Value> {
    let settings = settings()?;
    let vault = match &settings.vault {
        Some(v) => v.clone(),
        None => open_vault().context("Couldn\u{2019}t find an Obsidian vault. Open one in Obsidian first.")?,
    };
    ensure!(vault.is_dir(), "Can\u{2019}t reach the vault at {}.", vault.display());
    let folder = settings.folder.unwrap_or_else(|| usual_folder(&vault));
    let folder = folder.trim_matches(['/', '\\']);
    let mut open = None;
    let query = match &q.action {
        None => q.query.trim(),
        Some(action) => {
            match action {
                Action::Open(path) => open = Some(link_to(path)),
                Action::Link(path) => change(path, |books| {
                    if !books.iter().any(|b| means(b, q)) {
                        books.push(q.book.file.clone());
                    }
                })?,
                Action::Unlink(path) => change(path, |books| books.retain(|b| !means(b, q)))?,
                Action::New(name) => {
                    open = Some(link_to(&create(&vault.join(folder), name, &q.book.file)?));
                    // Obsidian can only open a file once it has noticed it.
                    std::thread::sleep(Duration::from_millis(500));
                }
            }
            ""
        }
    };
    let notes = notes(&vault, seen);
    Ok(json!({ "id": q.id, "open": open, "panel": panel(&notes, q, query, folder) }))
}

// ---- the panel ----

fn panel(notes: &[Note], q: &Question, query: &str, folder: &str) -> Value {
    let linked = |n: &Note| n.books.iter().any(|b| means(b, q));
    let row = |n: &Note| {
        let mut row = json!({ "title": n.name, "detail": n.folder, "icon": LINK, "action": { "link": n.path } });
        if linked(n) {
            row["icon"] = json!(NOTE);
            row["action"] = json!({ "open": n.path });
            row["side"] = json!({ "icon": CROSS, "label": "Unlink", "action": { "unlink": n.path } });
        }
        row
    };
    let new = |name: &str| {
        let name = file_name(name);
        json!({
            "title": format!("New note: {name}"),
            "detail": if folder.is_empty() { "At the top of the vault".into() } else { format!("In {folder}") },
            "icon": ADD,
            "action": { "new": name },
        })
    };
    // The one it would clash with is already listed.
    let taken = |name: &str| {
        let name = file_name(name).to_lowercase();
        notes.iter().any(|n| n.name.to_lowercase() == name && n.folder.eq_ignore_ascii_case(folder))
    };
    let mut out = Vec::new();
    if query.is_empty() {
        let mine: Vec<Value> = notes.iter().filter(|n| linked(n)).map(row).collect();
        let alike = notes.iter().filter(|n| !linked(n) && alike(&n.name, &q.book.title));
        let alike: Vec<Value> = alike.take(SUGGESTED).map(row).collect();
        if !mine.is_empty() {
            out.push(json!({ "title": "Notes on this book", "rows": mine }));
        }
        if !alike.is_empty() {
            out.push(json!({ "title": "Link one of these?", "rows": alike }));
        }
        if !taken(&q.book.title) {
            out.push(json!({ "rows": [new(&q.book.title)] }));
        }
    } else {
        let low = query.to_lowercase();
        let words: Vec<&str> = low.split_whitespace().collect();
        let mut hits: Vec<(u8, &Note)> = notes
            .iter()
            .filter_map(|n| {
                let name = n.name.to_lowercase();
                let whole = format!("{}/{name}", n.folder.to_lowercase());
                let rank = if name.starts_with(&low) {
                    0
                } else if words.iter().all(|w| name.contains(w)) {
                    1
                } else if words.iter().all(|w| whole.contains(w)) {
                    2
                } else {
                    return None;
                };
                Some((rank, n))
            })
            .collect();
        hits.sort_by_key(|h| h.0);
        let rows: Vec<Value> = hits.iter().take(FOUND).map(|h| row(h.1)).collect();
        if !rows.is_empty() {
            out.push(json!({ "rows": rows }));
        }
        if !taken(query) {
            out.push(json!({ "rows": [new(query)] }));
        }
    }
    json!(out)
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Does a note's name sound like it's about this book? One has to hold the other, word for word.
fn alike(note: &str, title: &str) -> bool {
    let holds = |all: &[String], part: &[String]| !part.is_empty() && all.windows(part.len()).any(|w| w == part);
    let (note, title, main) = (words(note), words(title), words(title.split([':', '(']).next().unwrap_or(title)));
    holds(&note, &main) || (note.len() > 1 && holds(&title, &note))
}

/// Does this line in a note mean the book that's open? A book that has moved within the library is known
/// by its filename, as long as nothing is left where it used to be.
fn means(line: &str, q: &Question) -> bool {
    let line = line.replace('\\', "/").to_lowercase();
    let file = q.book.file.to_lowercase();
    let leaf = |s: &str| s.rsplit('/').next().unwrap_or(s).to_string();
    line == file || (leaf(&line) == leaf(&file) && q.library.is_dir() && !q.library.join(&line).exists())
}

// ---- the vault ----

fn settings() -> Result<Settings> {
    let Some(dir) = std::env::var_os("FLYLEAF_PLUGIN_DATA") else { return Ok(Settings::default()) };
    let path = Path::new(&dir).join("settings.json");
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("There\u{2019}s a mistake in {}", path.display())),
        Err(_) => Ok(Settings::default()),
    }
}

/// Where new notes go if you haven't said: inside the folder Obsidian puts its own in, if you gave it one.
fn usual_folder(vault: &Path) -> String {
    let app = fs::read(vault.join(".obsidian/app.json")).ok();
    let app: Value = app.and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let theirs = app["newFileFolderPath"].as_str().filter(|_| app["newFileLocation"] == "folder");
    match theirs.unwrap_or_default().trim_matches('/') {
        "" => FOLDER.into(),
        theirs => format!("{theirs}/{FOLDER}"),
    }
}

/// The vault that's open in Obsidian, or the last one that was.
fn open_vault() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("APPDATA")?).join("obsidian/obsidian.json");
    let all: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let vaults = all["vaults"].as_object()?.values();
    let latest = vaults.max_by_key(|v| (v["open"] == true, v["ts"].as_u64()))?;
    Some(latest["path"].as_str()?.into())
}

/// Every note in the vault, by name.
fn notes(vault: &Path, seen: &mut Seen) -> Vec<Note> {
    let mut files = Vec::new();
    let mut todo = vec![vault.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
            let Ok(kind) = entry.file_type() else { continue };
            if name.starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                todo.push(path);
                continue;
            }
            let Some(name) = name.strip_suffix(".md") else { continue };
            let Ok(meta) = entry.metadata() else { continue };
            let (when, size) = (meta.modified().ok(), meta.len());
            let known = seen.remove(&path).filter(|old| (old.0, old.1) == (when, size)).map(|old| old.2);
            let folder = dir.strip_prefix(vault).unwrap_or(&dir).to_string_lossy().replace('\\', "/");
            files.push((when, size, known.is_some(), Note { path, name: name.into(), folder, books: known.unwrap_or_default() }));
        }
    }
    // The first look opens every note. Several at once, because a cold disk makes each one wait.
    let mut unread: Vec<&mut Note> = files.iter_mut().filter(|f| !f.2).map(|f| &mut f.3).collect();
    let share = unread.len().div_ceil(READERS).max(1);
    std::thread::scope(|s| {
        for some in unread.chunks_mut(share) {
            s.spawn(move || {
                for note in some {
                    let text = fs::read_to_string(&note.path).ok();
                    note.books = text.and_then(|t| books_in(&t).ok()).unwrap_or_default();
                }
            });
        }
    });
    *seen = files.iter().map(|(when, size, _, n)| (n.path.clone(), (*when, *size, n.books.clone()))).collect();
    let mut out: Vec<Note> = files.into_iter().map(|f| f.3).collect();
    out.sort_by_cached_key(|n| (n.name.to_lowercase(), n.folder.clone()));
    out
}

fn link_to(path: &Path) -> String {
    let mut out = String::from("obsidian://open?path=");
    // Settings may say C:/ where Obsidian says C:\.
    let path: PathBuf = path.components().collect();
    for b in path.to_string_lossy().bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Without what Windows won't have in a filename, or Obsidian in a link.
fn file_name(title: &str) -> String {
    let title = title.replace(": ", " - ");
    let clean: String = title
        .chars()
        .map(|c| if c.is_control() || "\\/:*?\"<>|#^[]".contains(c) { ' ' } else { c })
        .collect();
    let short: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(120).collect();
    let short = short.trim_matches(['.', ' ']);
    if short.is_empty() { "Untitled".into() } else { short.into() }
}

fn create(dir: &Path, name: &str, file: &str) -> Result<PathBuf> {
    fs::create_dir_all(dir).with_context(|| format!("Couldn\u{2019}t make the folder {}", dir.display()))?;
    let path = dir.join(format!("{}.md", file_name(name)));
    let text = with_books("", &[file.to_string()])?;
    match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut f) => f.write_all(text.as_bytes())?,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            bail!("There\u{2019}s already a note called {name}. Search for it to link it.")
        }
        Err(e) => return Err(e).context("Couldn\u{2019}t make the note"),
    }
    Ok(path)
}

/// Rewrite one note's list of books, leaving everything else in it alone.
fn change(path: &Path, edit: impl FnOnce(&mut Vec<String>)) -> Result<()> {
    let text = fs::read_to_string(path).context("Couldn\u{2019}t read the note")?;
    let before = books_in(&text)?;
    let mut books = before.clone();
    edit(&mut books);
    if books != before {
        fs::write(path, with_books(&text, &books)?).context("Couldn\u{2019}t change the note")?;
    }
    Ok(())
}

// ---- properties ----

/// Where a note's properties are, between the two `---` lines.
fn front(text: &str) -> Option<Range<usize>> {
    let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
    let mut at = start;
    let mut inside = None;
    for line in text[start..].split_inclusive('\n') {
        let fence = line.trim_end() == "---";
        match inside {
            None if fence => inside = Some(at + line.len()),
            None => return None,
            Some(from) if fence => return Some(from..at),
            Some(_) => {}
        }
        at += line.len();
    }
    None
}

/// The properties, parsed. Empty when there are none.
fn properties(text: &str) -> Result<yaml_rust2::yaml::Hash> {
    let Some(range) = front(text) else { return Ok(Default::default()) };
    let docs = YamlLoader::load_from_str(&text[range]).context("This note\u{2019}s properties have a mistake in them")?;
    match docs.into_iter().next() {
        None | Some(Yaml::Null) => Ok(Default::default()),
        Some(Yaml::Hash(all)) => Ok(all),
        Some(_) => bail!("This note\u{2019}s properties have a mistake in them."),
    }
}

fn books_in(text: &str) -> Result<Vec<String>> {
    Ok(match properties(text)?.get(&Yaml::String(PROPERTY.into())) {
        Some(Yaml::String(one)) => vec![one.clone()],
        Some(Yaml::Array(all)) => all.iter().filter_map(|y| y.as_str().map(String::from)).collect(),
        _ => Vec::new(),
    })
}

/// The note with this list of books in its properties. Only those lines are touched, and the result is
/// read back to be sure of it.
fn with_books(text: &str, books: &[String]) -> Result<String> {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines = String::new();
    if !books.is_empty() {
        lines = format!("{PROPERTY}:{nl}");
        for b in books {
            // A JSON string is a YAML string too.
            lines += &format!("  - {}{nl}", Value::from(b.as_str()));
        }
    }
    let out = match front(text) {
        None if books.is_empty() => text.to_string(),
        None => {
            let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
            format!("{}---{nl}{lines}---{nl}{}", &text[..start], &text[start..])
        }
        Some(range) => {
            let old = property(text, &range).unwrap_or(range.end..range.end);
            let kept = format!("{}{lines}{}", &text[range.start..old.start], &text[old.end..range.end]);
            if kept.trim().is_empty() {
                // Nothing left between the fences, so they go too.
                let after = text[range.end..].find('\n').map_or(text.len(), |i| range.end + i + 1);
                let start = if text.starts_with('\u{feff}') { 3 } else { 0 };
                format!("{}{}", &text[..start], &text[after..])
            } else {
                format!("{}{kept}{}", &text[..range.start], &text[range.end..])
            }
        }
    };
    let key = Yaml::String(PROPERTY.into());
    let (mut was, mut is) = (properties(text)?, properties(&out)?);
    was.remove(&key);
    is.remove(&key);
    ensure!(was == is && books_in(&out)? == books, "This note\u{2019}s properties are laid out in a way that can\u{2019}t be changed safely.");
    Ok(out)
}

/// The lines our property takes up.
fn property(text: &str, front: &Range<usize>) -> Option<Range<usize>> {
    let mut at = front.start;
    let mut found: Option<Range<usize>> = None;
    for line in text[front.clone()].split_inclusive('\n') {
        let end = at + line.len();
        match &mut found {
            None if line.strip_prefix(PROPERTY).is_some_and(|rest| rest.starts_with(':')) => found = Some(at..end),
            None => {}
            // List items may sit at the same depth as their key.
            Some(f) if line.starts_with([' ', '\t', '-']) && !line.trim().is_empty() => f.end = end,
            Some(_) => break,
        }
        at = end;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn books(all: &[&str]) -> Vec<String> {
        all.iter().map(|s| s.to_string()).collect()
    }
    fn question(library: &Path, file: &str, title: &str) -> Question {
        let book = Book { file: file.into(), title: title.into() };
        Question { id: 1, query: String::new(), library: library.into(), book, action: None }
    }

    #[test]
    fn linking_and_unlinking_leaves_a_note_as_it_was() {
        for text in [
            "",
            "just words\n",
            "a\r\nb\r\n",
            "\u{feff}# Heading\n",
            "---\ntags:\n  - a\n# comment\ndate: 2024-01-01\n---\nbody\n---\nmore",
            "---\r\ntags: [a, b]\r\n---\r\nbody",
        ] {
            let linked = with_books(text, &books(&["Art/It's \"odd\" #1.pdf", "b.epub"])).unwrap();
            assert_eq!(books_in(&linked).unwrap(), books(&["Art/It's \"odd\" #1.pdf", "b.epub"]));
            assert_eq!(with_books(&linked, &[]).unwrap(), text);
        }
    }

    #[test]
    fn reads_what_obsidian_writes() {
        for list in ["flyleaf: a b.pdf", "flyleaf: [\"a b.pdf\"]", "flyleaf:\n- a b.pdf", "flyleaf:\n  - >-\n    a\n    b.pdf"] {
            let text = format!("---\nx: 1\n{list}\ny: 2\n---\nbody");
            assert_eq!(books_in(&text).unwrap(), books(&["a b.pdf"]), "{list}");
            assert_eq!(with_books(&text, &[]).unwrap(), "---\nx: 1\ny: 2\n---\nbody");
        }
        assert!(with_books("---\na: [\n---\n", &books(&["x"])).is_err());
        assert!(with_books("---\nnot properties\n---\n", &books(&["x"])).is_err());
    }

    #[test]
    fn names_that_sound_alike() {
        let everyday = "The Design of Everyday Things: Revised and Expanded";
        assert!(alike("The Design of Everyday Things (Don Norman)", everyday));
        assert!(alike("everyday things", everyday));
        assert!(!alike("Design", everyday));
        assert!(!alike("", everyday) && !alike("notes", "???"));
        assert_eq!(file_name("What? A/B: the \"end\"."), "What A B - the end");
        assert_eq!(file_name("???"), "Untitled");
        assert_eq!(link_to(Path::new("C:\\a é&b.md")), "obsidian://open?path=C%3A%5Ca%20%C3%A9%26b.md");
    }

    #[test]
    fn new_notes_go_where_obsidian_puts_its_own() {
        let vault = std::env::temp_dir().join(format!("flyleaf-usual-{}", std::process::id()));
        fs::create_dir_all(vault.join(".obsidian")).unwrap();
        assert_eq!(usual_folder(&vault), "Books");
        for (app, want) in [
            (r#"{"newFileLocation":"folder","newFileFolderPath":"00 Inbox"}"#, "00 Inbox/Books"),
            (r#"{"newFileLocation":"folder","newFileFolderPath":"/"}"#, "Books"),
            // Obsidian remembers the folder after you've stopped using it.
            (r#"{"newFileLocation":"current","newFileFolderPath":"Old"}"#, "Books"),
            ("not json", "Books"),
        ] {
            fs::write(vault.join(".obsidian/app.json"), app).unwrap();
            assert_eq!(usual_folder(&vault), want);
        }
        fs::remove_dir_all(&vault).unwrap();
    }

    #[test]
    fn a_whole_visit() {
        let root = std::env::temp_dir().join(format!("flyleaf-obsidian-{}", std::process::id()));
        let (vault, library) = (root.join("vault"), root.join("library"));
        fs::create_dir_all(vault.join("Areas")).unwrap();
        fs::create_dir_all(vault.join(".trash")).unwrap();
        fs::create_dir_all(library.join("New")).unwrap();
        fs::write(vault.join("Areas/On Dune.md"), "sand").unwrap();
        fs::write(vault.join(".trash/Dune.md"), "gone").unwrap();
        fs::write(library.join("New/dune.epub"), "").unwrap();
        let mut seen = Seen::new();
        let q = question(&library, "New/dune.epub", "Dune");
        let look = |seen: &mut Seen| panel(&notes(&vault, seen), &q, "", "Books");

        let first = look(&mut seen);
        assert_eq!(first[0]["rows"][0]["title"], "On Dune");
        assert_eq!(first[1]["rows"][0]["action"]["new"], "Dune");
        // A link made before the book moved still counts, because nothing is left at the old place.
        change(&vault.join("Areas/On Dune.md"), |b| b.push("Old/dune.epub".into())).unwrap();
        assert_eq!(look(&mut seen)[0]["title"], "Notes on this book");
        fs::create_dir_all(library.join("Old")).unwrap();
        fs::write(library.join("Old/dune.epub"), "").unwrap();
        assert_ne!(look(&mut seen)[0]["title"], "Notes on this book");

        create(&vault.join("Books"), "Dune", "New/dune.epub").unwrap();
        assert!(create(&vault.join("Books"), "dune", "New/dune.epub").is_err());
        let last = look(&mut seen);
        assert_eq!(last[0]["rows"][0]["title"], "Dune");
        assert!(last.as_array().unwrap().iter().all(|s| s["rows"][0]["action"]["new"].is_null()));
        fs::remove_dir_all(&root).unwrap();
    }
}
