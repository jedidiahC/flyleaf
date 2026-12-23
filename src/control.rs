//! What agents can do. `flyleaf-mcp` connects here over loopback with a token only this user can read.
use crate::{
    app::{Flyleaf, Screen, parent},
    gallery::{Gallery, Query, Status},
    library::{self, Book, Format},
    read_pdf::{Facing, Zoom},
    theme::Mode,
};
use anyhow::{Context as _, Result, anyhow, bail, ensure};
use gpui::{AsyncWindowContext, Context, WeakEntity, Window};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    time::{Duration, Instant},
};

const READ_CHARS: usize = 30_000;
const LONGEST_REQUEST: u64 = 4 << 20;

type Answer = async_channel::Sender<Result<Vec<Value>>>;

pub struct Call {
    tool: String,
    args: Value,
    reply: Answer,
}

// ---- the door ----

pub fn listen() -> Result<async_channel::Receiver<Call>> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|e| anyhow!("no randomness: {e}"))?;
    let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    let door = json!({ "port": listener.local_addr()?.port(), "token": token, "pid": std::process::id() });
    library::save("control.json", &door)?;
    let (tx, rx) = async_channel::unbounded();
    std::thread::Builder::new().name("control".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            let (tx, token) = (tx.clone(), token.clone());
            std::thread::spawn(move || {
                if let Err(e) = serve(stream, &token, &tx) {
                    eprintln!("control: {e:#}");
                }
            });
        }
    })?;
    Ok(rx)
}

/// Take the address down, unless a newer window has already put up its own.
pub fn close() {
    let ours = library::load::<Value>("control.json").is_some_and(|d| d["pid"] == std::process::id());
    if ours {
        let _ = std::fs::remove_file(library::data_dir().join("control.json"));
    }
}

fn serve(mut stream: TcpStream, token: &str, calls: &async_channel::Sender<Call>) -> Result<()> {
    #[derive(Deserialize)]
    struct Request {
        token: String,
        tool: String,
        args: Value,
    }
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(LONGEST_REQUEST)).read_line(&mut line)?;
    let request: Request = serde_json::from_str(&line)?;
    ensure!(request.token == token, "wrong token");
    let (reply, answer) = async_channel::bounded(1);
    calls.send_blocking(Call { tool: request.tool, args: request.args, reply })?;
    let answer = match answer.recv_blocking() {
        Ok(Ok(content)) => json!({ "content": content }),
        Ok(Err(e)) => json!({ "error": format!("{e:#}") }),
        Err(_) => json!({ "error": "flyleaf closed before answering." }),
    };
    writeln!(stream, "{answer}")?;
    Ok(())
}

// ---- the tools ----

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Nothing {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: Option<String>,
    folder: Option<String>,
    format: Option<Format>,
    status: Option<Status>,
    limit: Option<usize>,
    offset: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShowLibrary {
    gallery: Option<String>,
    search: Option<String>,
    folder: Option<String>,
    format: Option<Format>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenBook {
    book: String,
    position: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GoTo {
    position: Option<usize>,
    percent: Option<f32>,
    chapter: Option<String>,
    mark: Option<char>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadText {
    from: Option<usize>,
    to: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Find {
    text: String,
    limit: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewPage {
    page: Option<usize>,
    width: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetMark {
    letter: char,
    position: Option<usize>,
    #[serde(default)]
    remove: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetView {
    theme: Option<String>,
    font_size: Option<f32>,
    zoom: Option<Value>,
    original_colours: Option<bool>,
    facing: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Id {
    id: String,
}

fn args<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|e| anyhow!("Bad arguments: {e}"))
}

fn text(s: impl Into<String>) -> Vec<Value> {
    vec![json!({ "type": "text", "text": s.into() })]
}

pub async fn run(this: WeakEntity<Flyleaf>, calls: async_channel::Receiver<Call>, cx: &mut AsyncWindowContext) {
    while let Ok(call) = calls.recv().await {
        let this = this.clone();
        // A slow search for one agent shouldn't hold up another.
        cx.spawn(async move |cx| {
            let result = answer(&this, &call.tool, call.args, cx).await;
            let _ = call.reply.send(result).await;
        })
        .detach();
    }
}

async fn answer(
    this: &WeakEntity<Flyleaf>,
    tool: &str,
    value: Value,
    cx: &mut AsyncWindowContext,
) -> Result<Vec<Value>> {
    match tool {
        "open_book" => open_book(this, args(value)?, cx).await,
        "read_text" => read_text(this, args(value)?, cx).await,
        "find_in_book" => find_in_book(this, args(value)?, cx).await,
        "view_page" => view_page(this, args(value)?, cx).await,
        _ => this.update_in(cx, |this, window, cx| {
            let done = this.tool(tool, value, window, cx);
            cx.notify();
            done
        })?,
    }
}

async fn open_book(this: &WeakEntity<Flyleaf>, a: OpenBook, cx: &mut AsyncWindowContext) -> Result<Vec<Value>> {
    let key = this.update_in(cx, |this, _, cx| -> Result<String> {
        let book = this.find_book(&a.book)?;
        let key = book.key();
        let already = matches!(this.screen, Screen::Pdf(_) | Screen::Epub(_))
            && this.book.as_ref().is_some_and(|b| b.key() == key);
        match a.position {
            Some(p) if already => {
                let to = this.item_from(p)?;
                this.jump(to);
                this.remember_place();
                cx.notify();
            }
            None if already => {}
            p => this.open_at(book, p.map(|p| p.saturating_sub(1)), cx),
        }
        Ok(key)
    })??;
    let since = Instant::now();
    loop {
        let done = this.update_in(cx, |this, _, cx| {
            if this.book.as_ref().is_none_or(|b| b.key() != key) {
                return Some(Err(anyhow!("It was closed before it finished opening.")));
            }
            match &this.screen {
                Screen::Pdf(_) | Screen::Epub(_) => Some(Ok(text(this.status_json(cx).to_string()))),
                Screen::Failed(why) => Some(Err(anyhow!("It won't open. {why}"))),
                _ => None,
            }
        })?;
        if let Some(done) = done {
            return done;
        }
        if since.elapsed() > Duration::from_secs(60) {
            return Ok(text("Still downloading from Google Drive. It will open by itself; check with get_status."));
        }
        cx.background_executor().timer(Duration::from_millis(50)).await;
    }
}

async fn read_text(this: &WeakEntity<Flyleaf>, a: ReadText, cx: &mut AsyncWindowContext) -> Result<Vec<Value>> {
    let (engine, doc, pdf, from, to, total) = this.update_in(cx, |this, _, _| -> Result<_> {
        this.reading()?;
        let pdf = matches!(this.screen, Screen::Pdf(_));
        let from = a.from.map_or(Ok(this.place()), |p| this.item_from(p))?;
        let to = match a.to {
            Some(p) => this.item_from(p)?,
            None => (from + if pdf { 0 } else { 39 }).min(this.last_item()),
        };
        ensure!(from <= to, "`to` comes before `from`.");
        Ok((this.engine.clone(), this.doc(), pdf, from, to, this.last_item() + 1))
    })??;
    let mut out = String::new();
    let mut stopped = None;
    for item in from..=to {
        let part = if pdf {
            let words = engine.text(doc, item).await?;
            let words = if words.trim().is_empty() {
                "(No text on this page. It may be a scan: try view_page.)".into()
            } else {
                words
            };
            format!("[page {}]\n{words}\n\n", item + 1)
        } else {
            this.update_in(cx, |this, _, _| match this.screen_of(doc) {
                Some(Screen::Epub(r)) => format!("[{}] {}\n\n", item + 1, r.plain(item)),
                _ => String::new(),
            })?
        };
        // A single enormous page still comes through, cut to size.
        if !out.is_empty() && out.len() + part.len() > READ_CHARS {
            stopped = Some(item);
            break;
        }
        out.extend(part.chars().take(READ_CHARS));
    }
    if let Some(at) = stopped {
        out.push_str(&format!("(Stopped here to keep this short. Continue with from: {}.)", at + 1));
    } else if to + 1 < total {
        out.push_str(&format!("(The book goes on to {total}.)"));
    }
    Ok(text(out))
}

async fn find_in_book(this: &WeakEntity<Flyleaf>, a: Find, cx: &mut AsyncWindowContext) -> Result<Vec<Value>> {
    let want = fold(&a.text);
    ensure!(want.iter().any(|c| c.1 != ' '), "Nothing to look for.");
    let limit = a.limit.unwrap_or(20).clamp(1, 100);
    let (engine, doc, pdf, total, chapters) = this.update_in(cx, |this, _, _| -> Result<_> {
        this.reading()?;
        let pdf = matches!(this.screen, Screen::Pdf(_));
        Ok((this.engine.clone(), this.doc(), pdf, this.last_item() + 1, this.chapters()))
    })??;
    let since = Instant::now();
    let mut hits = Vec::new();
    let mut searched = total;
    let mut wordless = 0;
    if pdf {
        for page in 0..total {
            // A page that can't be read shouldn't hide the ones that can.
            let words = engine.text(doc, page).await.unwrap_or_default();
            wordless += words.trim().is_empty() as usize;
            hits.extend(snippets(&words, &want).into_iter().map(|s| (page, s)));
            if hits.len() > limit || since.elapsed() > Duration::from_secs(45) {
                searched = page + 1;
                break;
            }
        }
    } else {
        hits = this.update_in(cx, |this, _, _| match this.screen_of(doc) {
            Some(Screen::Epub(r)) => (0..total)
                .flat_map(|i| snippets(&r.plain(i), &want).into_iter().map(move |s| (i, s)))
                .take(limit + 1)
                .collect(),
            _ => Vec::new(),
        })?;
    }
    let more = hits.len() > limit;
    hits.truncate(limit);
    let found: Vec<Value> = hits
        .iter()
        .map(|(at, words)| {
            let chapter = chapters.iter().rfind(|c| c.2 <= *at).map(|c| c.0.as_ref());
            compact(json!({ "position": at + 1, "chapter": chapter, "text": words }))
        })
        .collect();
    let mut result = json!({ "matches": found, "more": more });
    if pdf && searched < total {
        result["searched_to"] = json!(searched);
    }
    if wordless * 2 > searched {
        result["warning"] = json!("Most pages have no text, so this is probably a scan. Use view_page instead.");
    }
    Ok(text(result.to_string()))
}

async fn view_page(this: &WeakEntity<Flyleaf>, a: ViewPage, cx: &mut AsyncWindowContext) -> Result<Vec<Value>> {
    let (engine, doc, page, width) = this.update_in(cx, |this, _, _| -> Result<_> {
        this.reading()?;
        let page = a.page.map_or(Ok(this.place()), |p| this.item_from(p))?;
        let Screen::Pdf(r) = &this.screen else {
            bail!("EPUBs have no fixed pages to picture. Use read_text.")
        };
        let (w, h) = r.sizes[page];
        let width = a.width.unwrap_or(1000).clamp(200, 2000);
        // Tall pages give up width so the picture stays a sensible size.
        let width = (width as f32).min(2400. * w / h.max(1.)).max(100.) as u32;
        Ok((this.engine.clone(), this.doc(), page, width))
    })??;
    let job = cx.background_executor().spawn(async move {
        use base64::Engine as _;
        let b = engine.page(doc, page, width).await?;
        let rgb: Vec<u8> = b.bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 82).encode(
            &rgb,
            b.width,
            b.height,
            image::ExtendedColorType::Rgb8,
        )?;
        anyhow::Ok(base64::engine::general_purpose::STANDARD.encode(jpeg))
    });
    let data = job.await?;
    let mut out = text(format!("Page {}", page + 1));
    out.push(json!({ "type": "image", "data": data, "mimeType": "image/jpeg" }));
    Ok(out)
}

impl Flyleaf {
    fn tool(&mut self, tool: &str, value: Value, window: &mut Window, cx: &mut Context<Self>) -> Result<Vec<Value>> {
        let said = match tool {
            "get_status" => {
                args::<Nothing>(value)?;
                self.status_json(cx)
            }
            "search_library" => self.search_library(args(value)?)?,
            "show_library" => {
                let a: ShowLibrary = args(value)?;
                if let Some(id) = a.gallery {
                    ensure!(
                        a.search.is_none() && a.folder.is_none() && a.format.is_none(),
                        "Give a gallery or filters, not both."
                    );
                    self.galleries.get(&id)?;
                    self.to_library(window, cx);
                    self.show_gallery(Some(id));
                } else {
                    let folder = a.folder.map(|f| self.find_folder(&f)).transpose()?;
                    self.to_library(window, cx);
                    self.show_gallery(None);
                    self.format = a.format;
                    self.search.update(cx, |s, cx| s.set(a.search.unwrap_or_default(), cx));
                    self.show_folder(folder, cx);
                }
                self.status_json(cx)
            }
            "go_to" => {
                let a: GoTo = args(value)?;
                self.reading()?;
                let to = match a {
                    GoTo { position: Some(p), percent: None, chapter: None, mark: None } => self.item_from(p)?,
                    GoTo { position: None, percent: Some(p), chapter: None, mark: None } => {
                        ensure!((0. ..=100.).contains(&p), "percent runs from 0 to 100.");
                        self.item_at(p / 100.).min(self.last_item())
                    }
                    GoTo { position: None, percent: None, chapter: Some(c), mark: None } => {
                        let low = c.trim().to_lowercase();
                        ensure!(!low.is_empty(), "Which chapter?");
                        let all = self.chapters();
                        let hit = all.iter().find(|x| x.0.to_lowercase() == low);
                        let hit = hit.or_else(|| all.iter().find(|x| x.0.to_lowercase().contains(&low)));
                        hit.with_context(|| format!("No chapter matches \u{201c}{c}\u{201d}. See get_contents."))?.2
                    }
                    GoTo { position: None, percent: None, chapter: None, mark: Some(m) } => *self
                        .book
                        .as_ref()
                        .and_then(|b| self.progress(b)?.marks.get(&m))
                        .with_context(|| format!("There is no mark {m}."))?,
                    _ => bail!("Give exactly one of position, percent, chapter or mark."),
                };
                self.jump(to);
                self.remember_place();
                self.status_json(cx)
            }
            "get_contents" => {
                args::<Nothing>(value)?;
                self.reading()?;
                let all = self.chapters();
                let rows: Vec<Value> = all
                    .iter()
                    .take(600)
                    .map(|(title, depth, at)| json!({ "title": title.as_ref(), "depth": depth, "position": at + 1 }))
                    .collect();
                json!({ "chapters": rows, "total": all.len() })
            }
            "set_mark" => {
                let a: SetMark = args(value)?;
                self.reading()?;
                ensure!(a.letter.is_alphanumeric(), "Marks are named with one letter or digit.");
                let at = a.position.map_or(Ok(self.place()), |p| self.item_from(p))?;
                let key = self.reading()?;
                let marks = &mut self.state.progress.entry(key).or_default().marks;
                if a.remove {
                    marks.remove(&a.letter).with_context(|| format!("There is no mark {}.", a.letter))?;
                } else {
                    marks.insert(a.letter, at);
                }
                self.remember_place();
                self.status_json(cx)
            }
            "set_view" => {
                let a: SetView = args(value)?;
                let mode = a
                    .theme
                    .map(|name| {
                        let all = Mode::ALL.iter().find(|m| m.1.eq_ignore_ascii_case(&name));
                        all.map(|m| m.0).context("Themes are day, dusk and night.")
                    })
                    .transpose()?;
                let zoom = match a.zoom {
                    None => None,
                    Some(Value::String(s)) if s == "width" => Some(Zoom::Width),
                    Some(Value::String(s)) if s == "page" => Some(Zoom::Page),
                    Some(Value::Number(n)) => {
                        let z = n.as_f64().unwrap_or(0.) as f32 / 100.;
                        ensure!((0.5..=3.).contains(&z), "Zoom runs from 50 to 300.");
                        Some(Zoom::Fixed(z))
                    }
                    Some(_) => bail!("zoom is \"width\", \"page\" or a percentage."),
                };
                let facing = match a.facing.as_deref() {
                    None => None,
                    Some("off") => Some(Facing::Off),
                    Some("cover") => Some(Facing::Cover),
                    Some("pairs") => Some(Facing::Pairs),
                    Some(_) => bail!("facing is off, cover or pairs."),
                };
                if zoom.is_some() || a.original_colours.is_some() || facing.is_some() {
                    let Screen::Pdf(r) = &mut self.screen else { bail!("Zoom, colours and facing pages need an open PDF.") };
                    if let Some(f) = facing {
                        r.set_facing(f);
                        if f != Facing::Off && r.view.zoom == Zoom::Width {
                            r.view.zoom = Zoom::Page;
                        }
                    }
                    r.view.zoom = zoom.unwrap_or(r.view.zoom);
                    r.view.original = a.original_colours.unwrap_or(r.view.original);
                    self.remember_place();
                }
                if let Some(mode) = mode {
                    self.set_mode(mode, cx);
                }
                if let Some(size) = a.font_size {
                    self.set_font_size(size, cx);
                }
                self.status_json(cx)
            }
            "close_book" => {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Close {
                    book: Option<String>,
                }
                let a: Close = args(value)?;
                let i = match a.book {
                    None => self.active.context("No book is on screen.")?,
                    Some(want) => {
                        let low = want.to_lowercase();
                        let mut open = self.tabs.iter();
                        open.position(|t| t.book.key() == want || t.book.title.to_lowercase() == low)
                            .with_context(|| format!("\u{201c}{want}\u{201d} isn't open. get_status lists the tabs."))?
                    }
                };
                self.close_tab(i, window, cx);
                self.status_json(cx)
            }
            "list_galleries" => {
                args::<Nothing>(value)?;
                let all: Vec<Value> = self
                    .galleries
                    .all
                    .iter()
                    .map(|g| compact(json!({ "id": g.id, "title": g.title, "note": g.note, "sections": g.sections.len() })))
                    .collect();
                json!({ "galleries": all })
            }
            "get_gallery" => serde_json::to_value(self.galleries.get(&args::<Id>(value)?.id)?)?,
            "save_gallery" => {
                let id = self.save_gallery(args::<Gallery>(value)?)?;
                let shown = matches!(self.screen, Screen::Library);
                if shown {
                    self.show_gallery(Some(id.clone()));
                }
                json!({ "id": id, "shown": shown })
            }
            "delete_gallery" => {
                let id = args::<Id>(value)?.id;
                self.remove_gallery(&id)?;
                json!({ "deleted": id })
            }
            _ => bail!("This version of flyleaf has no tool called {tool}."),
        };
        Ok(text(said.to_string()))
    }

    /// The open book's key, or a reason there isn't one.
    fn reading(&self) -> Result<String> {
        match (&self.screen, &self.book) {
            (Screen::Pdf(_) | Screen::Epub(_), Some(b)) => Ok(b.key()),
            (Screen::Fetching(_), _) => bail!("The book is still opening. Try again in a moment."),
            _ => bail!("No book is open. Use open_book first."),
        }
    }

    fn item_from(&self, position: usize) -> Result<usize> {
        let total = self.last_item() + 1;
        ensure!((1..=total).contains(&position), "Position {position} is outside this book, which runs from 1 to {total}.");
        Ok(position - 1)
    }

    fn chapter_at(&self, item: usize) -> Option<String> {
        self.chapters().iter().rfind(|c| c.2 <= item).map(|c| c.0.to_string())
    }

    /// By full path, or by its own name when only one folder has it.
    pub fn find_folder(&self, name: &str) -> Result<String> {
        let name = name.trim_matches('/');
        let all = || self.folders.iter().map(|f| f.0.as_str());
        if let Some(f) = all().find(|f| f.eq_ignore_ascii_case(name)) {
            return Ok(f.to_string());
        }
        let hits: Vec<_> =
            all().filter(|f| f.rsplit('/').next().is_some_and(|leaf| leaf.eq_ignore_ascii_case(name))).collect();
        match hits[..] {
            [one] => Ok(one.to_string()),
            [] => {
                let top: Vec<_> = all().filter(|f| !f.is_empty() && !f.contains('/')).collect();
                bail!("No folder called \u{201c}{name}\u{201d}. The top ones are: {}.", top.join(", "))
            }
            _ => bail!("Several folders are called \u{201c}{name}\u{201d}. Use a full path: {}.", hits.join(", ")),
        }
    }

    /// The folders directly inside one, or the top ones.
    fn folders_in(&self, folder: Option<&str>) -> Vec<Value> {
        self.folders
            .iter()
            .filter(|f| !f.0.is_empty() && parent(&f.0).as_deref() == folder)
            .map(|(name, n)| json!({ "name": name, "books": n }))
            .collect()
    }

    /// By id, then exact title, then words, as long as only one book fits.
    pub fn find_book(&self, want: &str) -> Result<Book> {
        let want = want.trim();
        ensure!(!want.is_empty(), "Which book?");
        if let Some(b) = self.books.iter().find(|b| b.key() == want) {
            return Ok(b.clone());
        }
        let low = want.to_lowercase();
        let mut hits: Vec<&Book> = self.books.iter().filter(|b| b.title.to_lowercase() == low).collect();
        if hits.is_empty() {
            let words: Vec<&str> = low.split_whitespace().collect();
            hits = self.books.iter().filter(|b| b.matches(&words)).collect();
        }
        match hits[..] {
            [] => bail!("No book matches \u{201c}{want}\u{201d}. Try search_library."),
            [one] => Ok(one.clone()),
            _ => {
                let some: Vec<_> = hits.iter().take(10).map(|b| format!("{} ({})", b.title, b.key())).collect();
                bail!("{} books match \u{201c}{want}\u{201d}. Use an id: {}", hits.len(), some.join("; "))
            }
        }
    }

    fn book_json(&self, b: &Book) -> Value {
        compact(json!({
            "id": b.key(),
            "title": b.title,
            "author": b.author,
            "folder": Some(&b.folder).filter(|f| !f.is_empty()),
            "format": b.format,
            "percent_read": self.progress(b).map(|p| p.percent()),
        }))
    }

    fn search_library(&self, a: Search) -> Result<Value> {
        let query = Query {
            search: a.query,
            folder: a.folder.map(|f| self.find_folder(&f)).transpose()?,
            format: a.format,
            status: a.status,
            limit: Some(usize::MAX),
        };
        let hits = self.matching(&query);
        let offset = a.offset.unwrap_or(0);
        let page: Vec<Value> = hits
            .iter()
            .skip(offset)
            .take(a.limit.unwrap_or(30).clamp(1, 200))
            .map(|b| self.book_json(b))
            .collect();
        let mut out = json!({ "total": hits.len(), "offset": offset, "books": page });
        if offset == 0 {
            let folders = self.folders_in(query.folder.as_deref());
            if !folders.is_empty() {
                out["folders"] = json!(folders);
            }
        }
        Ok(out)
    }

    fn status_json(&self, cx: &gpui::App) -> Value {
        let mut out = json!({ "theme": self.theme.mode.name().to_lowercase(), "font_size": self.font_size() });
        if !self.tabs.is_empty() {
            let tabs = self.tabs.iter().enumerate();
            out["tabs"] = tabs
                .map(|(i, t)| json!({ "id": t.book.key(), "title": t.book.title, "on_screen": self.active == Some(i) }))
                .collect();
        }
        if let Some(b) = &self.book {
            out["book"] = self.book_json(b);
        }
        match &self.screen {
            Screen::Library | Screen::Asleep => {
                out["screen"] = json!("library");
                out["library"] = match &self.galleries.open {
                    Some(id) => json!({ "gallery": id }),
                    None => compact(json!({
                        "folder": self.folder,
                        "format": self.format,
                        "search": Some(self.search.read(cx).text()).filter(|s| !s.is_empty()),
                        "showing": self.shown.len(),
                    })),
                };
            }
            Screen::Fetching(_) => out["screen"] = json!("opening"),
            Screen::Failed(why) => {
                out["screen"] = json!("failed");
                out["reason"] = json!(why.as_ref());
            }
            Screen::Pdf(_) | Screen::Epub(_) => {
                let at = self.place();
                let marks = self.book.as_ref().and_then(|b| self.progress(b)).map(|p| {
                    p.marks.iter().map(|(k, v)| (k.to_string(), json!(v + 1))).collect::<serde_json::Map<_, _>>()
                });
                out["screen"] = json!("reading");
                out["position"] = json!(at + 1);
                out["total"] = json!(self.last_item() + 1);
                out["unit"] = json!(if matches!(self.screen, Screen::Pdf(_)) { "page" } else { "paragraph" });
                out["chapter"] = json!(self.chapter_at(at));
                out["marks"] = json!(marks.unwrap_or_default());
                if let Screen::Pdf(r) = &self.screen {
                    let v = r.view;
                    out["view"] = json!({
                        "zoom": match v.zoom {
                            Zoom::Width => json!("width"),
                            Zoom::Page => json!("page"),
                            Zoom::Fixed(z) => json!((z * 100.).round()),
                        },
                        "original_colours": v.original,
                        "facing": match v.facing {
                            Facing::Off => "off",
                            Facing::Cover => "cover",
                            Facing::Pairs => "pairs",
                        },
                    });
                }
            }
        }
        out
    }
}

/// Leave out what isn't known; `null`s only cost the reader attention.
fn compact(mut v: Value) -> Value {
    if let Value::Object(map) = &mut v {
        map.retain(|_, v| !v.is_null());
    }
    v
}

/// Lowercase with whitespace squashed, each character remembering where it came from.
fn fold(s: &str) -> Vec<(usize, char)> {
    let mut out: Vec<(usize, char)> = Vec::with_capacity(s.len());
    for (i, c) in s.char_indices() {
        if c.is_whitespace() {
            if out.last().is_some_and(|l| l.1 != ' ') {
                out.push((i, ' '));
            }
        } else {
            let c = match c {
                '\u{2018}' | '\u{2019}' => '\'',
                '\u{201c}' | '\u{201d}' => '"',
                c => c,
            };
            out.extend(c.to_lowercase().map(|c| (i, c)));
        }
    }
    if out.last().is_some_and(|l| l.1 == ' ') {
        out.pop();
    }
    out
}

fn snippets(text: &str, want: &[(usize, char)]) -> Vec<String> {
    const AROUND: usize = 90;
    let hay = fold(text);
    let mut out = Vec::new();
    let mut at = 0;
    while at + want.len() <= hay.len() {
        if !hay[at..at + want.len()].iter().zip(want).all(|(a, b)| a.1 == b.1) {
            at += 1;
            continue;
        }
        let from = hay[at.saturating_sub(AROUND)].0;
        let to = hay.get(at + want.len() + AROUND).map_or(text.len(), |c| c.0);
        out.push(text[from..to].split_whitespace().collect::<Vec<_>>().join(" "));
        at += want.len();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_across_line_breaks_and_case() {
        let hits = snippets("The Purpose\r\nof  Design isn\u{2019}t É. purpose of design", &fold("purpose of design"));
        assert_eq!(hits.len(), 2);
        assert!(hits[0].starts_with("The Purpose of Design"));
        assert_eq!(snippets("isn\u{2019}t É", &fold("ISN'T é")).len(), 1);
        assert!(snippets("", &fold("x")).is_empty());
    }
}
