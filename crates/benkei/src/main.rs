//! benkei: naginata-style kana input for Linux (Omarchy / fcitx5).

mod config;
mod daemon;
mod devices;
mod ime;
mod ipc;
mod setup;

pub mod log {
    use std::sync::atomic::{AtomicBool, Ordering};

    pub static VERBOSE: AtomicBool = AtomicBool::new(false);

    pub fn debug(msg: &str) {
        if VERBOSE.load(Ordering::Relaxed) {
            eprintln!("benkei: {msg}");
        }
    }
}

const USAGE: &str = "\
benkei — 薙刀式かな入力 (naginata-style kana input)

Usage:
  benkei daemon [-v]       Run the input daemon (normally started by systemd)
  benkei on | off | toggle Enable, suspend, or toggle conversion
  benkei status [--json]   Show the current state
  benkei watch             Print the state as JSON on every change
  benkei reload            Reload config.toml and naginata.yaml
  benkei doctor            Check permissions, fcitx5 and the service
  benkei omarchy-setup     Install the Omarchy bar widget and enable autostart
  benkei check-table FILE  Validate a naginata.yaml

While running: Ctrl+Shift+0 suspends, Ctrl+Shift+1 resumes.
In direct input, H+J turns kana input on; in kana input, F+G turns it off.";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str);

    let result = match arg(0) {
        Some("daemon") => {
            if args.iter().any(|a| a == "-v" || a == "--verbose") {
                log::VERBOSE.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            daemon::run()
        }
        Some(cmd @ ("on" | "off" | "toggle" | "reload")) => request(cmd).map(|s| print_status(&s, false)),
        Some("status") => request("status").map(|s| print_status(&s, arg(1) == Some("--json"))),
        Some("watch") => ipc::watch(|line| println!("{line}")).map_err(not_running),
        Some("doctor") => setup::doctor(),
        Some("omarchy-setup") => setup::omarchy_setup(arg(1)),
        Some("check-table") => match arg(1) {
            Some(path) => check_table(path),
            None => Err(USAGE.into()),
        },
        Some("-h" | "--help" | "help") | None => {
            println!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(format!("unknown command: {other}\n\n{USAGE}")),
    };
    if let Err(e) = result {
        eprintln!("benkei: {e}");
        std::process::exit(1);
    }
}

fn not_running(e: std::io::Error) -> String {
    format!("cannot reach the daemon ({e}). Is it running? Try: systemctl --user start benkei")
}

fn request(cmd: &str) -> Result<String, String> {
    ipc::request(cmd).map_err(not_running)
}

fn print_status(line: &str, json: bool) {
    if json {
        println!("{line}");
        return;
    }
    match serde_json::from_str::<ipc::Status>(line) {
        Ok(s) => {
            let state = match (s.enabled, s.ime.as_str()) {
                (false, _) => "suspended",
                (true, "ja") => "on (kana input)",
                (true, _) => "on (direct input)",
            };
            println!("benkei: {state}");
            println!("table: {}", s.table);
            println!("keyboards: {}", if s.keyboards.is_empty() { "none".into() } else { s.keyboards.join(", ") });
            if let Some(e) = s.error {
                println!("error: {e}");
            }
        }
        Err(_) => println!("{line}"),
    }
}

fn check_table(path: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let table = engine::Table::from_yaml(&text).map_err(|e| format!("{path}: {e}"))?;
    println!("{path}: {} entries OK", table.entries.len());
    Ok(())
}
