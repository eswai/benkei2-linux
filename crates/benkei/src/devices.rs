//! Finding, grabbing and reading keyboards; the virtual output keyboard.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, Device, EventType, InputEvent, KeyCode};

use crate::daemon::Msg;
use crate::log;

pub const VIRTUAL_NAME: &str = "benkei virtual keyboard";

/// A keyboard: has letter keys and Space (rules out power buttons, mice, ...).
fn is_keyboard(dev: &Device) -> bool {
    dev.supported_keys().is_some_and(|k| {
        k.contains(KeyCode::KEY_A) && k.contains(KeyCode::KEY_Z) && k.contains(KeyCode::KEY_SPACE)
    })
}

pub fn create_virtual() -> std::io::Result<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    // All key codes except the BTN_* range, so libinput sees only a keyboard.
    for code in (1..=0xff).chain(0x160..=0x2ff) {
        keys.insert(KeyCode(code));
    }
    VirtualDevice::builder()?.name(VIRTUAL_NAME).with_keys(&keys)?.build()
}

pub fn key_event(code: u16, value: i32) -> InputEvent {
    InputEvent::new(EventType::KEY.0, code, value)
}

/// Lists keyboards that are not grabbed yet, as (path, name).
pub fn scan(grabbed: &HashSet<PathBuf>, wants: &dyn Fn(&str) -> bool) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for (path, dev) in evdev::enumerate() {
        if grabbed.contains(&path) {
            continue;
        }
        let name = dev.name().unwrap_or("").to_string();
        if name == VIRTUAL_NAME || !is_keyboard(&dev) || !wants(&name) {
            continue;
        }
        found.push((path, name));
    }
    found.sort();
    found
}

/// Opens and grabs a keyboard, then forwards its key events to the daemon
/// from a thread of its own until the device goes away.
pub fn spawn_reader(path: PathBuf, name: String, tx: Sender<Msg>, grabbed: Arc<Mutex<HashSet<PathBuf>>>) {
    grabbed.lock().unwrap().insert(path.clone());
    thread::spawn(move || {
        let mut added = false;
        if let Err(e) = read_device(&path, &name, &tx, &mut added) {
            log::debug(&format!("{} ({name}): {e}", path.display()));
        }
        grabbed.lock().unwrap().remove(&path);
        if added {
            let _ = tx.send(Msg::DeviceGone(path));
        }
    });
}

fn read_device(path: &Path, name: &str, tx: &Sender<Msg>, added: &mut bool) -> std::io::Result<()> {
    let mut dev = Device::open(path)?;
    // Grabbing while a key is down (e.g. the Enter that started us) would
    // leave it stuck down for the compositor. Wait for all keys to be up.
    let deadline = Instant::now() + Duration::from_secs(10);
    while dev.get_key_state().map(|s| s.iter().next().is_some()).unwrap_or(false) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    dev.grab()?;
    *added = true;
    let _ = tx.send(Msg::DeviceAdded(path.to_path_buf(), name.to_string()));
    loop {
        for ev in dev.fetch_events()? {
            if ev.event_type() == EventType::KEY && tx.send(Msg::Key(ev.code(), ev.value())).is_err() {
                return Ok(());
            }
        }
    }
}

/// Rescans for new keyboards every two seconds (hotplug).
pub fn spawn_scanner(
    tx: Sender<Msg>,
    grabbed: Arc<Mutex<HashSet<PathBuf>>>,
    filter: Arc<Mutex<crate::config::Config>>,
) {
    thread::spawn(move || loop {
        let snapshot = grabbed.lock().unwrap().clone();
        let cfg = filter.lock().unwrap().clone();
        for (path, name) in scan(&snapshot, &|n| cfg.wants_device(n)) {
            spawn_reader(path, name, tx.clone(), grabbed.clone());
        }
        thread::sleep(Duration::from_secs(2));
    });
}
