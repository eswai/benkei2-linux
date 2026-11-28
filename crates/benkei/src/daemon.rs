//! The daemon: one thread owns all state and handles messages from the
//! keyboard readers, the control socket, and a 1 s ticker.

use std::collections::HashSet;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use engine::{ImeMode, Output, Remapper};
use evdev::uinput::VirtualDevice;

use crate::config::{self, Config};
use crate::devices;
use crate::ime::Ime;
use crate::log;
use crate::ipc::{self, Status};

pub enum Msg {
    Key(u16, i32),
    Command(String, Sender<String>),
    Watch(UnixStream),
    DeviceAdded(PathBuf, String),
    DeviceGone(PathBuf),
    Tick,
    Quit,
}

struct Daemon {
    remapper: Remapper,
    out: VirtualDevice,
    ime: Ime,
    mode: ImeMode,
    keyboards: Vec<(PathBuf, String)>,
    table_source: String,
    error: Option<String>,
    watchers: Vec<UnixStream>,
    last_sent: Option<Status>,
    config: Arc<Mutex<Config>>,
}

pub fn run() -> Result<(), String> {
    let cfg = Config::load()?;
    let (table, table_source) = cfg.load_table()?;
    let mut remapper = Remapper::new(table);
    remapper.set_enabled(cfg.enabled);

    let out = devices::create_virtual().map_err(|e| {
        format!("cannot create the virtual keyboard (/dev/uinput): {e}\nrun `benkei doctor` for help")
    })?;

    let (tx, rx) = mpsc::channel();
    let socket = config::socket_path();
    ipc::serve(&socket, tx.clone()).map_err(|e| format!("{}: {e}", socket.display()))?;

    let quit = tx.clone();
    let mut signals = signal_hook::iterator::Signals::new([signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT])
        .map_err(|e| e.to_string())?;
    thread::spawn(move || {
        if signals.forever().next().is_some() {
            let _ = quit.send(Msg::Quit);
        }
    });

    let ticker = tx.clone();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(1));
        if ticker.send(Msg::Tick).is_err() {
            return;
        }
    });

    let config = Arc::new(Mutex::new(cfg));
    let grabbed: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
    devices::spawn_scanner(tx.clone(), grabbed, config.clone());

    let mut ime = Ime::new();
    let mode = ime.mode();
    let mut d = Daemon {
        remapper,
        out,
        ime,
        mode,
        keyboards: Vec::new(),
        table_source,
        error: None,
        watchers: Vec::new(),
        last_sent: None,
        config,
    };
    eprintln!("benkei: running (table: {})", d.table_source);

    for msg in rx {
        match msg {
            Msg::Key(code, value) => d.key(code, value),
            Msg::Command(cmd, reply) => {
                let r = d.command(&cmd);
                let _ = reply.send(r);
            }
            Msg::Watch(mut stream) => {
                // A stalled client must not block key handling.
                let _ = stream.set_write_timeout(Some(Duration::from_millis(100)));
                if writeln!(stream, "{}", d.status_json()).is_ok() {
                    d.watchers.push(stream);
                }
            }
            Msg::DeviceAdded(path, name) => {
                eprintln!("benkei: grabbed {name}");
                d.keyboards.push((path, name));
            }
            Msg::DeviceGone(path) => {
                if let Some(i) = d.keyboards.iter().position(|(p, _)| *p == path) {
                    let (_, name) = d.keyboards.remove(i);
                    eprintln!("benkei: released {name}");
                }
            }
            Msg::Tick => {
                // Follow IME switches made elsewhere (mouse, other keys) for the bar.
                if !d.watchers.is_empty() && d.remapper.is_idle() {
                    d.mode = d.ime.mode();
                }
            }
            Msg::Quit => break,
        }
        d.notify();
    }
    let _ = std::fs::remove_file(&socket);
    Ok(())
}

impl Daemon {
    fn key(&mut self, code: u16, value: i32) {
        // Re-read the IME mode at the start of each chord only: it is a D-Bus
        // round trip, and it must not change in the middle of one.
        if value == 1 && self.remapper.is_idle() && self.remapper.enabled() {
            self.mode = self.ime.mode();
        }
        let outputs = self.remapper.handle(code, value, self.mode);
        self.apply_outputs(outputs, Some((code, value)));
    }

    fn apply_outputs(&mut self, outputs: Vec<Output>, passthrough: Option<(u16, i32)>) {
        for o in outputs {
            match o {
                Output::Pass => {
                    if let Some((code, value)) = passthrough {
                        self.emit(code, value);
                    }
                }
                Output::Key(k, v) => self.emit(k, v),
                Output::Ime(on) => {
                    self.ime.set(on);
                    self.mode = if on { ImeMode::Ja } else { ImeMode::En };
                }
                Output::Character(text) => self.character(&text),
            }
        }
    }

    fn emit(&mut self, code: u16, value: i32) {
        if let Err(e) = self.out.emit(&[devices::key_event(code, value)]) {
            log::debug(&format!("uinput: {e}"));
        }
    }

    /// Text the IME should not convert: switch the IME off, type it through
    /// the Wayland virtual keyboard, and switch back on (Benkei2 does the
    /// same with Eisu / Unicode events / Kana).
    fn character(&mut self, text: &str) {
        // Let keys already sent reach fcitx5 before switching it off.
        thread::sleep(Duration::from_millis(15));
        self.ime.set(false);
        // Bound execution time so a hung compositor / wtype never deadlocks
        // the grabbed physical keyboards.
        match Command::new("wtype").arg("--").arg(text).spawn() {
            Ok(mut child) => {
                let deadline = Instant::now() + Duration::from_millis(500);
                loop {
                    match child.try_wait() {
                        Ok(Some(s)) => {
                            if !s.success() {
                                log::debug(&format!("wtype exited with {s}"));
                            }
                            break;
                        }
                        Ok(None) if Instant::now() < deadline => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Ok(None) => {
                            log::debug("wtype timed out; killing");
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                        Err(e) => {
                            log::debug(&format!("wtype wait: {e}"));
                            let _ = child.kill();
                            let _ = child.wait();
                            break;
                        }
                    }
                }
            }
            Err(e) => log::debug(&format!("wtype: {e}")),
        }
        // Give the compositor a moment to deliver wtype events before
        // reactivating fcitx5 or sending follow-up uinput keys (e.g. Return).
        thread::sleep(Duration::from_millis(10));
        self.ime.set(true);
        self.mode = ImeMode::Ja;
    }

    fn command(&mut self, cmd: &str) -> String {
        match cmd {
            "on" => {
                let out = self.remapper.set_enabled(true);
                self.apply_outputs(out, None);
            }
            "off" => {
                let out = self.remapper.set_enabled(false);
                self.apply_outputs(out, None);
            }
            "toggle" => {
                let on = !self.remapper.enabled();
                let out = self.remapper.set_enabled(on);
                self.apply_outputs(out, None);
            }
            "reload" => self.reload(),
            "status" | "" => {}
            other => return format!("{{\"error\":\"unknown command: {}\"}}", other.escape_default()),
        }
        if self.remapper.is_idle() {
            self.mode = self.ime.mode();
        }
        self.status_json()
    }

    fn reload(&mut self) {
        let loaded = Config::load().and_then(|cfg| cfg.load_table().map(|t| (cfg, t)));
        match loaded {
            Ok((cfg, (table, source))) => {
                let out = self.remapper.set_table(table);
                self.apply_outputs(out, None);
                let out = self.remapper.set_enabled(cfg.enabled);
                self.apply_outputs(out, None);
                self.table_source = source;
                *self.config.lock().unwrap() = cfg;
                self.error = None;
                eprintln!("benkei: reloaded (table: {})", self.table_source);
            }
            Err(e) => {
                eprintln!("benkei: reload failed: {e}");
                self.error = Some(e);
            }
        }
    }

    fn status(&self) -> Status {
        Status {
            enabled: self.remapper.enabled(),
            ime: if self.mode == ImeMode::Ja { "ja" } else { "en" }.into(),
            keyboards: self.keyboards.iter().map(|(_, n)| n.clone()).collect(),
            table: self.table_source.clone(),
            error: self.error.clone(),
        }
    }

    fn status_json(&self) -> String {
        serde_json::to_string(&self.status()).unwrap()
    }

    /// Pushes the status to `watch` clients when it changed.
    fn notify(&mut self) {
        let status = self.status();
        if self.last_sent.as_ref() == Some(&status) {
            return;
        }
        let line = serde_json::to_string(&status).unwrap();
        self.watchers.retain_mut(|w| writeln!(w, "{line}").is_ok());
        self.last_sent = Some(status);
    }
}
