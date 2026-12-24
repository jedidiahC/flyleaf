//! What flyleaf remembers between runs, as JSON in its data folder.
pub use platform::data_dir;
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeSet, HashMap}, fs, path::PathBuf};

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
    pub view: crate::reader::pdf::View,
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
    /// The ones among them that aren't on the shelf, by where they are.
    pub visitors: Vec<PathBuf>,
    /// Whose library it is, if they said.
    pub name: String,
    /// Folders unfolded in the sidebar.
    pub open_folders: BTreeSet<String>,
    /// Plugins you've turned on. None are to begin with.
    pub plugins: BTreeSet<String>,
    /// An assistant has called at least once.
    pub assistant: bool,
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
