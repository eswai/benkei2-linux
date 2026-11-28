//! Finding, grabbing and reading keyboards; the virtual output keyboard.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use evdev::uinput::VirtualDevice;
use evdev::{
    AbsoluteAxisCode, AttributeSet, AttributeSetRef, Device, EventType, InputEvent, KeyCode, RelativeAxisCode,
};

use crate::daemon::Msg;
use crate::log;

pub const VIRTUAL_NAME: &str = "benkei virtual keyboard";

/// A keyboard: has letter keys and Space, and is not a pointing device.
///
/// Composite mice (e.g. Logitech Unifying / HID++ receivers) often advertise
/// full keyboard keys alongside pointer axes on the same evdev node. Grabbing
/// them would swallow pointer movement and clicks because our virtual device
/// only forwards keyboard events.
fn is_keyboard(dev: &Device) -> bool {
    is_keyboard_caps(dev.supported_keys(), dev.supported_relative_axes(), dev.supported_absolute_axes())
}

fn is_keyboard_caps(
    keys: Option<&AttributeSetRef<KeyCode>>,
    rel: Option<&AttributeSetRef<RelativeAxisCode>>,
    abs: Option<&AttributeSetRef<AbsoluteAxisCode>>,
) -> bool {
    let Some(keys) = keys else {
        return false;
    };
    let has_letters =
        keys.contains(KeyCode::KEY_A) && keys.contains(KeyCode::KEY_Z) && keys.contains(KeyCode::KEY_SPACE);
    if !has_letters {
        return false;
    }
    let has_pointer_rel = rel.is_some_and(|r| {
        r.contains(RelativeAxisCode::REL_X) || r.contains(RelativeAxisCode::REL_Y)
    });
    let has_pointer_abs = abs.is_some_and(|a| {
        a.contains(AbsoluteAxisCode::ABS_X)
            || a.contains(AbsoluteAxisCode::ABS_Y)
            || a.contains(AbsoluteAxisCode::ABS_MT_POSITION_X)
            || a.contains(AbsoluteAxisCode::ABS_MT_POSITION_Y)
    });
    let has_mouse_btn = keys.contains(KeyCode::BTN_LEFT);
    !(has_pointer_rel || has_pointer_abs || has_mouse_btn)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn letter_keys() -> AttributeSet<KeyCode> {
        let mut keys = AttributeSet::new();
        keys.insert(KeyCode::KEY_A);
        keys.insert(KeyCode::KEY_Z);
        keys.insert(KeyCode::KEY_SPACE);
        keys
    }

    #[test]
    fn plain_keyboard_is_accepted() {
        let keys = letter_keys();
        assert!(is_keyboard_caps(Some(&keys), None, None));
    }

    #[test]
    fn keyboard_with_non_pointer_axes_is_accepted() {
        let keys = letter_keys();
        let mut rel = AttributeSet::new();
        rel.insert(RelativeAxisCode::REL_WHEEL);
        rel.insert(RelativeAxisCode::REL_DIAL);
        let mut abs = AttributeSet::new();
        abs.insert(AbsoluteAxisCode::ABS_VOLUME);
        assert!(is_keyboard_caps(Some(&keys), Some(&rel), Some(&abs)));
    }

    #[test]
    fn composite_mouse_with_rel_xy_is_rejected() {
        let keys = letter_keys();
        let mut rel = AttributeSet::new();
        rel.insert(RelativeAxisCode::REL_X);
        rel.insert(RelativeAxisCode::REL_Y);
        assert!(!is_keyboard_caps(Some(&keys), Some(&rel), None));
    }

    #[test]
    fn composite_mouse_with_btn_left_is_rejected() {
        let mut keys = letter_keys();
        keys.insert(KeyCode::BTN_LEFT);
        assert!(!is_keyboard_caps(Some(&keys), None, None));
    }

    #[test]
    fn composite_touch_device_is_rejected() {
        let keys = letter_keys();
        let mut abs = AttributeSet::new();
        abs.insert(AbsoluteAxisCode::ABS_MT_POSITION_X);
        abs.insert(AbsoluteAxisCode::ABS_MT_POSITION_Y);
        assert!(!is_keyboard_caps(Some(&keys), None, Some(&abs)));
    }

    #[test]
    fn non_keyboard_without_letters_is_rejected() {
        let mut keys = AttributeSet::new();
        keys.insert(KeyCode::KEY_POWER);
        assert!(!is_keyboard_caps(Some(&keys), None, None));
        assert!(!is_keyboard_caps(None, None, None));
    }
}
