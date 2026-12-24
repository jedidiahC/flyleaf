//! Does the packaged app work? Starts it on a library of one book, with data of its own, and has its
//! MCP server open the book, read it and look at a page. That takes in the window, the keys, the fonts,
//! PDFium, and finding everything where the package put it.
use crate::{os, stage, version};
use anyhow::{Context as _, Result, bail, ensure};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(60);
const WORDS: &str = "It was a dark and stormy night";

/// Stops the program when it goes out of scope, however that comes about.
struct Running(Child);
impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn run() -> Result<()> {
    let stage = std::path::absolute(stage(&version()?))?;
    let programs = stage.join(os::PROGRAMS_IN);
    ensure!(program(&programs, "flyleaf").exists(), "there's no package yet: run cargo xtask package first");

    let scratch = env::temp_dir().join(format!("flyleaf-smoke-{}", std::process::id()));
    let library = scratch.join("library");
    fs::create_dir_all(&library)?;
    fs::write(library.join("Storm.pdf"), pdf())?;
    fs::write(scratch.join("Elsewhere.pdf"), pdf())?;
    let result = read_a_book(&programs, &scratch, "data").and_then(|()| {
        os::try_installer(&stage, &scratch, |installed| read_a_book(installed, &scratch, "installed-data"))
    });
    let _ = fs::remove_dir_all(&scratch);
    result
}

fn program(programs: &Path, name: &str) -> PathBuf {
    programs.join(format!("{name}{}", env::consts::EXE_SUFFIX))
}

fn read_a_book(programs: &Path, scratch: &Path, data: &str) -> Result<()> {
    let (exe, server) = (program(programs, "flyleaf"), program(programs, "flyleaf-mcp"));
    let data = &scratch.join(data);
    let mut app = Running(Command::new(&exe).arg(scratch.join("library")).env("FLYLEAF_DATA", data).spawn()?);
    let since = Instant::now();
    while !data.join("control.json").exists() {
        if let Some(status) = app.0.try_wait()? {
            bail!("flyleaf stopped as it started: {status}");
        }
        ensure!(since.elapsed() < PATIENCE, "flyleaf never opened its door");
        sleep(Duration::from_millis(100));
    }

    let mut server =
        Running(Command::new(server).env("FLYLEAF_DATA", data).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?);
    let mut to = server.0.stdin.take().context("no stdin")?;
    let mut from = BufReader::new(server.0.stdout.take().context("no stdout")?).lines();
    let mut call = |tool: &str, args: Value| -> Result<Value> {
        let ask = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": tool, "arguments": args } });
        writeln!(to, "{ask}")?;
        let answer: Value = serde_json::from_str(&from.next().context("the MCP server stopped")??)?;
        ensure!(answer["result"]["content"].is_array() && answer["result"]["isError"] != true, "{tool}: {answer}");
        Ok(answer["result"]["content"].clone())
    };

    // The shelf fills in a moment after the window opens.
    while !call("search_library", json!({}))?.to_string().contains("Storm") {
        ensure!(since.elapsed() < PATIENCE, "the book never turned up on the shelf");
        sleep(Duration::from_millis(200));
    }
    call("open_book", json!({ "book": "Storm" }))?;
    let text = call("read_text", json!({}))?.to_string();
    ensure!(text.contains(WORDS), "the page doesn't say what it should: {text}");
    let picture = call("view_page", json!({}))?;
    ensure!(
        picture.as_array().is_some_and(|parts| parts.iter().any(|p| p["type"] == "image")),
        "there's no picture of the page"
    );
    // What double-clicking a file does. It should go to the window that's open, and not need the library.
    let elsewhere = Command::new(&exe).arg(scratch.join("Elsewhere.pdf")).env("FLYLEAF_DATA", data).status()?;
    ensure!(elsewhere.success(), "opening a second file: {elsewhere}");
    while !call("get_status", json!({}))?.to_string().contains("Elsewhere") {
        ensure!(since.elapsed() < PATIENCE, "a file from outside the library never opened");
        sleep(Duration::from_millis(100));
    }
    // Long enough to draw it on screen too.
    sleep(Duration::from_secs(2));
    if let Some(path) = env::var_os("SMOKE_SCREENSHOT") {
        os::screenshot(Path::new(&path))?;
    }
    ensure!(app.0.try_wait()?.is_none(), "flyleaf stopped while showing the book");
    println!("flyleaf opened a book, read it and drew it");
    Ok(())
}

/// One page, saying `WORDS`. PDFium doesn't mind that there's no index.
fn pdf() -> String {
    let words = format!("BT /F1 28 Tf 72 640 Td ({WORDS}) Tj ET");
    format!(
        "%PDF-1.4\n\
         1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
         2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
         3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Resources<</Font<</F1 4 0 R>>>>/Contents 5 0 R>>endobj\n\
         4 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\n\
         5 0 obj<</Length {}>>stream\n{words}\nendstream endobj\n\
         trailer<</Root 1 0 R>>\n%%EOF",
        words.len()
    )
}
