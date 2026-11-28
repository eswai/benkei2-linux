//! Control socket: one command per line, one JSON status line per reply.
//!
//! Commands: `status`, `on`, `off`, `toggle`, `reload`, `watch`.
//! `watch` keeps the connection open and sends a status line on every change.

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::FileTypeExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::daemon::Msg;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Status {
    pub enabled: bool,
    /// "ja" (kana input) or "en" (direct input).
    pub ime: String,
    pub keyboards: Vec<String>,
    pub table: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub fn serve(path: &Path, tx: Sender<Msg>) -> std::io::Result<()> {
    // A stale socket from a crashed daemon; a live one means we are a duplicate.
    if UnixStream::connect(path).is_ok() {
        return Err(std::io::Error::new(std::io::ErrorKind::AddrInUse, "benkei is already running"));
    }
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_socket() => {
            std::fs::remove_file(path)?;
        }
        Ok(_) => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "socket path exists and is not a socket",
            ));
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let listener = UnixListener::bind(path)?;
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx = tx.clone();
            thread::spawn(move || handle_client(stream, tx));
        }
    });
    Ok(())
}

fn handle_client(stream: UnixStream, tx: Sender<Msg>) {
    let Ok(read_half) = stream.try_clone() else { return };
    let _ = read_half.set_read_timeout(Some(Duration::from_secs(5)));
    let mut reader = BufReader::new(read_half);
    let mut writer = stream;
    let mut line = String::new();
    loop {
        line.clear();
        let Ok(n) = (&mut reader).take(4096).read_line(&mut line) else { return };
        if n == 0 {
            return;
        }
        let cmd = line.trim().to_string();
        if cmd == "watch" {
            let _ = tx.send(Msg::Watch(writer));
            return;
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        if tx.send(Msg::Command(cmd, reply_tx)).is_err() {
            return;
        }
        let Ok(reply) = reply_rx.recv() else { return };
        if writeln!(writer, "{reply}").is_err() {
            return;
        }
    }
}

/// Client side: sends one command and returns the reply line.
pub fn request(cmd: &str) -> std::io::Result<String> {
    let mut stream = UnixStream::connect(crate::config::socket_path())?;
    writeln!(stream, "{cmd}")?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    Ok(line.trim_end().to_string())
}

/// Client side: prints status lines as they arrive.
pub fn watch(mut on_line: impl FnMut(&str)) -> std::io::Result<()> {
    let mut stream = UnixStream::connect(crate::config::socket_path())?;
    writeln!(stream, "watch")?;
    for line in BufReader::new(stream).lines() {
        on_line(&line?);
    }
    Ok(())
}
