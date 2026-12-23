//! Plugins: small programs that add a panel to the reader. They run beside flyleaf and talk in lines of
//! JSON, so one can be written in anything and can't take the reader down with it. See docs/plugins.md.
pub mod panel;
pub mod settings;

use crate::store;
use anyhow::{Context as _, Result, ensure};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap}, fs, io::{BufRead, BufReader, Write}, path::{Path, PathBuf},
    process::{Child, Command, Stdio}, sync::{Arc, Mutex, mpsc},
};

/// The conversation this flyleaf knows how to have.
const VERSION: u32 = 1;

/// `plugin.json`. The folder it's in names the plugin.
#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    flyleaf: u32,
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// The program and its arguments.
    run: Vec<String>,
    /// A Segoe Fluent Icons character.
    #[serde(default = "puzzle")]
    pub icon: String,
    /// Opens the panel. Keys flyleaf already uses keep their meaning.
    #[serde(default)]
    pub key: Option<char>,
    /// What the empty search field says.
    #[serde(default = "search")]
    pub search: String,
    #[serde(default)]
    pub settings: Vec<Field>,
}

/// One thing you can set.
#[derive(Clone, Debug, Deserialize)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub kind: Kind,
    /// The folder setting this folder has to be inside. It's then kept relative to that one.
    #[serde(default)]
    pub within: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Folder,
    Text,
}

fn puzzle() -> String {
    "\u{EA86}".into()
}
fn search() -> String {
    "Search".into()
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Reply {
    pub id: u64,
    pub error: Option<String>,
    /// A link to open, in whatever app it belongs to.
    pub open: Option<String>,
    pub panel: Option<Vec<Section>>,
    /// What it uses for settings you haven't chosen.
    pub defaults: Option<serde_json::Map<String, Value>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct Section {
    pub title: Option<String>,
    pub note: Option<String>,
    pub rows: Vec<Row>,
}

#[derive(Debug, Deserialize)]
pub struct Row {
    pub title: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    /// Handed back as it came when the row is chosen. Without one the row is only for reading.
    #[serde(default)]
    pub action: Option<Value>,
    #[serde(default)]
    pub side: Option<Side>,
}

/// A small button at the end of a row.
#[derive(Debug, Deserialize)]
pub struct Side {
    pub icon: String,
    pub label: String,
    pub action: Value,
}

type Answer = async_channel::Sender<Result<Reply>>;
/// Questions still to be answered. `None` once the program has gone.
type Waiting = Arc<Mutex<Option<HashMap<u64, Answer>>>>;

/// The line to a running plugin. Dropping it closes the plugin's stdin, which asks it to leave.
struct Line {
    tx: mpsc::Sender<String>,
    waiting: Waiting,
    child: Arc<Mutex<Option<Child>>>,
}

pub struct Plugin {
    pub id: String,
    /// Or what's wrong with it.
    pub manifest: Result<Manifest, String>,
    dir: PathBuf,
    line: Option<Line>,
}

fn hang_up(waiting: &Waiting, why: &str) {
    for (_, answer) in waiting.lock().unwrap().take().into_iter().flatten() {
        let _ = answer.try_send(Err(anyhow::anyhow!("{why}")));
    }
}

impl Line {
    /// Start a program with its first question already waiting, in case it fails at once.
    /// Starting can take a moment, so that happens on the line's own thread too.
    fn start(mut command: Command, id: u64, answer: Answer) -> Self {
        let (tx, rx) = mpsc::channel::<String>();
        let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::from([(id, answer)]))));
        let child = Arc::new(Mutex::new(None));
        let (answers, holder) = (waiting.clone(), child.clone());
        std::thread::spawn(move || {
            let mut child = match command.spawn() {
                Ok(child) => child,
                Err(e) => return hang_up(&answers, &format!("It wouldn\u{2019}t start. {e}")),
            };
            let (mut stdin, stdout) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
            *holder.lock().unwrap() = Some(child);
            std::thread::spawn(move || {
                for line in BufReader::new(stdout).lines() {
                    let Ok(line) = line else { break };
                    match serde_json::from_str::<Reply>(&line) {
                        Ok(reply) => {
                            let answer = answers.lock().unwrap().as_mut().and_then(|w| w.remove(&reply.id));
                            if let Some(answer) = answer {
                                let _ = answer.try_send(Ok(reply));
                            }
                        }
                        Err(e) => eprintln!("plugin said something odd: {e}"),
                    }
                }
                hang_up(&answers, "It stopped before answering.");
            });
            for line in rx {
                if writeln!(stdin, "{line}").and_then(|_| stdin.flush()).is_err() {
                    break;
                }
            }
        });
        Self { tx, waiting, child }
    }
}

impl Plugin {
    fn read(dir: PathBuf) -> Option<Self> {
        // A folder without one only holds a plugin's settings.
        let bytes = fs::read(dir.join("plugin.json")).ok()?;
        let id = dir.file_name()?.to_string_lossy().into_owned();
        let manifest = serde_json::from_slice::<Manifest>(&bytes)
            .context("plugin.json has a mistake in it")
            .and_then(|m| {
                ensure!(m.flyleaf == VERSION, "It was made for a different version of flyleaf.");
                ensure!(!m.run.is_empty(), "plugin.json doesn\u{2019}t say what to run.");
                Ok(m)
            })
            .map_err(|e| format!("{e:#}"));
        Some(Self { id, manifest, dir, line: None })
    }

    fn command(&self, run: &[String]) -> Command {
        let beside = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()));
        // In its own folder, then next to flyleaf, then anywhere Windows would look.
        let program = [Some(self.dir.clone()), beside]
            .into_iter()
            .flatten()
            .flat_map(|d| [d.join(&run[0]), d.join(format!("{}{}", run[0], std::env::consts::EXE_SUFFIX))])
            .find(|p| p.is_file())
            .unwrap_or_else(|| PathBuf::from(&run[0]));
        let mut command = Command::new(program);
        command
            .args(&run[1..])
            .current_dir(&self.dir)
            .env("FLYLEAF_PLUGIN_DATA", own_folder().join(&self.id))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        command
    }

    /// Ask it something, starting it if it isn't running. The answer comes down the channel.
    pub fn ask(&mut self, id: u64, mut question: Value) -> Result<async_channel::Receiver<Result<Reply>>> {
        let run = self.manifest.as_ref().map_err(|e| anyhow::anyhow!("{e}"))?.run.clone();
        let (tx, rx) = async_channel::bounded(1);
        let running = self.line.as_ref().is_some_and(|l| match l.waiting.lock().unwrap().as_mut() {
            Some(waiting) => {
                waiting.insert(id, tx.clone());
                true
            }
            None => false,
        });
        if !running {
            self.line = Some(Line::start(self.command(&run), id, tx));
        }
        question["id"] = id.into();
        let _ = self.line.as_ref().unwrap().tx.send(question.to_string());
        Ok(rx)
    }

    /// Let it go. `now` is for one that has stopped listening.
    pub fn stop(&mut self, now: bool) {
        let Some(line) = self.line.take() else { return };
        if now && let Some(child) = line.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
    }
}

/// Plugins people add, and every plugin's settings.
pub fn own_folder() -> PathBuf {
    let dir = store::data_dir().join("plugins");
    std::path::absolute(&dir).unwrap_or(dir)
}

/// The ones that come with flyleaf: next to the exe, or in the checkout it was built in.
fn bundled() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors().skip(1).take(3).map(|d| d.join("plugins")).find(|d| d.is_dir())
}

/// Look for plugins again, keeping the ones already running.
pub fn find(had: Vec<Plugin>) -> Vec<Plugin> {
    find_in(bundled().iter().map(PathBuf::as_path).chain([own_folder().as_path()]), had)
}

fn find_in<'a>(places: impl Iterator<Item = &'a Path>, had: Vec<Plugin>) -> Vec<Plugin> {
    let mut all = BTreeMap::new();
    for place in places {
        for entry in fs::read_dir(place).into_iter().flatten().flatten() {
            // Later places win, so you can replace one that came with flyleaf.
            if let Some(p) = Plugin::read(entry.path()) {
                all.insert(p.id.clone(), p);
            }
        }
    }
    for old in had {
        if let Some(new) = all.get_mut(&old.id).filter(|p| p.dir == old.dir) {
            new.line = old.line;
        }
    }
    all.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn plugin(place: &Path, id: &str, manifest: Value) {
        let dir = place.join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("plugin.json"), manifest.to_string()).unwrap();
    }

    #[test]
    fn found_replaced_and_faulted() {
        let root = std::env::temp_dir().join(format!("flyleaf-plugins-{}", std::process::id()));
        let (a, b) = (root.join("a"), root.join("b"));
        plugin(&a, "one", json!({ "flyleaf": 1, "name": "Old", "run": ["x"] }));
        plugin(&b, "one", json!({ "flyleaf": 1, "name": "New", "run": ["x"] }));
        plugin(&a, "later", json!({ "flyleaf": 99, "name": "Later", "run": ["x"] }));
        plugin(&a, "wrong", json!({ "flyleaf": 1 }));
        fs::create_dir_all(b.join("only-settings")).unwrap();
        let all = find_in([a.as_path(), b.as_path(), &root.join("nowhere")].into_iter(), Vec::new());
        fs::remove_dir_all(&root).unwrap();
        let ids: Vec<_> = all.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["later", "one", "wrong"]);
        assert!(all[0].manifest.is_err() && all[2].manifest.is_err());
        assert_eq!(all[1].manifest.as_ref().unwrap().name, "New");
    }

    #[test]
    fn a_plugin_that_fails_says_so() {
        let ask = |run: &[&str]| {
            let manifest = json!({ "flyleaf": 1, "name": "T", "run": run });
            let mut p = Plugin {
                id: "t".into(),
                manifest: Ok(serde_json::from_value(manifest).unwrap()),
                dir: std::env::temp_dir(),
                line: None,
            };
            p.ask(1, json!({})).unwrap().recv_blocking().unwrap()
        };
        assert!(ask(&["flyleaf-no-such-program"]).unwrap_err().to_string().contains("start"));
        assert!(ask(&["cmd", "/c", "exit"]).unwrap_err().to_string().contains("stopped"));
        let file = std::env::temp_dir().join(format!("flyleaf-reply-{}.json", std::process::id()));
        fs::write(&file, r#"{"id":1,"panel":[{"rows":[{"title":"hi"}]}]}"#).unwrap();
        let reply = ask(&["cmd", "/c", "type", file.to_str().unwrap()]);
        fs::remove_file(&file).unwrap();
        assert_eq!(reply.unwrap().panel.unwrap()[0].rows[0].title, "hi");
    }
}
