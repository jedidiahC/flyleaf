//! The way in to a flyleaf that's already running, for anything else on this computer. The app writes down
//! where it's listening, with a token only this user can read; `control` in the app is the other side.
use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

/// Where the running app writes its address, in the data folder.
pub const ADDRESS: &str = "control.json";

/// What flyleaf asks itself. The MCP server doesn't offer these to agents.
pub const OPEN_FILE: &str = "open_file";
pub const QUIT: &str = "quit";

pub struct Door {
    stream: TcpStream,
    token: Value,
    /// The process on the other side.
    pub pid: u32,
}

impl Door {
    pub fn find() -> Option<Self> {
        let door = std::fs::read(platform::data_dir().join(ADDRESS)).ok()?;
        let door: Value = serde_json::from_slice(&door).ok()?;
        let port = u16::try_from(door["port"].as_u64()?).ok()?;
        let pid = u32::try_from(door["pid"].as_u64()?).ok()?;
        let stream = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port)), Duration::from_secs(2)).ok()?;
        Some(Self { stream, token: door["token"].clone(), pid })
    }

    pub fn ask(mut self, tool: &str, args: &Value, patience: Duration) -> Result<Value> {
        self.stream.set_read_timeout(Some(patience))?;
        writeln!(self.stream, "{}", json!({ "token": self.token, "tool": tool, "args": args }))?;
        let mut line = String::new();
        BufReader::new(self.stream).read_line(&mut line).context("waiting for flyleaf")?;
        if line.is_empty() {
            bail!("flyleaf closed before answering.");
        }
        let mut answer: Value = serde_json::from_str(&line)?;
        match answer["error"].as_str() {
            Some(why) => bail!("{why}"),
            None => Ok(answer["content"].take()),
        }
    }
}
