//! The door agents come in by. `flyleaf-mcp` connects here over loopback with a token only this user can
//! read. A second flyleaf uses it too, to pass on the file it was asked to open. The `door` crate is the way in.
mod tools;

pub use tools::run;

use crate::store;
use anyhow::{Result, anyhow, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, time::Duration};

const LONGEST_REQUEST: u64 = 4 << 20;

type Answer = async_channel::Sender<Result<Vec<Value>>>;

pub struct Call {
    tool: String,
    args: Value,
    reply: Answer,
}

pub fn listen() -> Result<async_channel::Receiver<Call>> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).map_err(|e| anyhow!("no randomness: {e}"))?;
    let token: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    let door = json!({ "port": listener.local_addr()?.port(), "token": token, "pid": std::process::id() });
    store::save(door::ADDRESS, &door)?;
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
    let ours = store::load::<Value>(door::ADDRESS).is_some_and(|d| d["pid"] == std::process::id());
    if ours {
        let _ = std::fs::remove_file(store::data_dir().join(door::ADDRESS));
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
