//! Per-key-event decisions, ported from Benkei2's `KeyRemapper.handle`.
//!
//! The remapper sees every key event from the grabbed keyboards and says what
//! to do with it: pass it through unchanged, or replace it with other output.
//! It does no I/O; the daemon performs the [`Output`]s.

use crate::keys::{self, Key};
use crate::naginata::Naginata;
use crate::table::{Action, Table};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImeMode {
    /// Kana input (fcitx5 active).
    Ja,
    /// Direct input (fcitx5 inactive).
    En,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Output {
    /// Forward the original event unchanged.
    Pass,
    /// Emit a key event (value: 1 = down, 0 = up, 2 = repeat).
    Key(Key, i32),
    /// Switch the IME on or off.
    Ime(bool),
    /// Send text directly, bypassing the IME.
    Character(String),
}

/// Keys that, pressed together in direct input mode, switch to kana input.
const KANA_ON: [Key; 2] = [keys::H, keys::J];

pub struct Remapper {
    ng: Naginata,
    enabled: bool,
    pressed: Vec<Key>,
    key_repeat: bool,
    allow_repeat: bool,
    /// First key of a possible H+J chord in direct input mode, held back.
    hj_buf: Option<Key>,
    last_mode: Option<ImeMode>,
    /// Physically held modifier keys.
    modifiers: Vec<Key>,
    /// Keys held down by `press` actions, released on `reset`.
    synthetic: Vec<Key>,
}

impl Remapper {
    pub fn new(table: Table) -> Self {
        Remapper {
            ng: Naginata::new(table),
            enabled: true,
            pressed: Vec::new(),
            key_repeat: false,
            allow_repeat: false,
            hj_buf: None,
            last_mode: None,
            modifiers: Vec::new(),
            synthetic: Vec::new(),
        }
    }

    pub fn set_table(&mut self, table: Table) -> Vec<Output> {
        self.ng.set_table(table);
        self.reset_all_state()
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Vec<Output> {
        if self.enabled != enabled {
            // Key-ups are not tracked while disabled, so drop pressed state on every change.
            self.enabled = enabled;
            return self.reset_all_state();
        }
        Vec::new()
    }

    /// No chord in progress: a safe moment to re-read the IME mode.
    pub fn is_idle(&self) -> bool {
        self.pressed.is_empty() && self.hj_buf.is_none() && self.ng.is_idle()
    }

    fn reset_all_state(&mut self) -> Vec<Output> {
        self.ng.reset();
        self.pressed.clear();
        self.hj_buf = None;
        self.allow_repeat = false;
        std::mem::take(&mut self.synthetic)
            .into_iter()
            .map(|k| Output::Key(k, 0))
            .collect()
    }

    fn ctrl_shift_only(&self) -> bool {
        let has = |a, b| self.modifiers.contains(&a) || self.modifiers.contains(&b);
        has(keys::LEFTCTRL, keys::RIGHTCTRL)
            && has(keys::LEFTSHIFT, keys::RIGHTSHIFT)
            && !has(keys::LEFTALT, keys::RIGHTALT)
            && !has(keys::LEFTMETA, keys::RIGHTMETA)
    }

    /// Handles one key event. `value`: 1 = down, 0 = up, 2 = autorepeat.
    pub fn handle(&mut self, code: Key, value: i32, mode: ImeMode) -> Vec<Output> {
        let down = value != 0;

        if keys::is_modifier(code) {
            if down {
                if !self.modifiers.contains(&code) {
                    self.modifiers.push(code);
                }
            } else {
                self.modifiers.retain(|&k| k != code);
            }
            return vec![Output::Pass];
        }

        // Ctrl+Shift+1 enables, Ctrl+Shift+0 suspends (only when no Alt/Super is held).
        if down && self.ctrl_shift_only() {
            match code {
                keys::N1 => return self.set_enabled(true),
                keys::N0 => return self.set_enabled(false),
                _ => {}
            }
        }

        // Suspended: pass everything through.
        if !self.enabled {
            return vec![Output::Pass];
        }

        let mut out = Vec::new();

        // The IME mode changed mid-chord: the held keys' key-ups would take the
        // other mode's path, so drop the pressed state.
        if self.last_mode != Some(mode) {
            self.last_mode = Some(mode);
            out.extend(self.reset_all_state());
        }

        // With a modifier held, keys are plain shortcuts.
        if !self.modifiers.is_empty() {
            // This key-up would leave naginata's pressed state behind
            // (e.g. hold F, press Shift, release F). Drop it first.
            out.extend(self.reset_all_state());
            out.push(Output::Pass);
            return out;
        }

        if !keys::is_typing_key(code) {
            out.push(Output::Pass);
            return out;
        }

        if down {
            if self.pressed.contains(&code) {
                self.key_repeat = true;
            } else {
                self.key_repeat = false;
                self.pressed.push(code);
            }
        } else {
            self.key_repeat = false;
            self.allow_repeat = false;
            if self.pressed.contains(&code) {
                self.pressed.retain(|&k| k != code);
            } else {
                // A key-up whose key-down we never saw (e.g. pressed while
                // suspended). Pass it through so nothing stays stuck, and
                // drop naginata's state if the two disagree.
                if self.ng.is_pressed(code) {
                    out.extend(self.reset_all_state());
                }
                out.push(Output::Pass);
                return out;
            }
        }

        if mode == ImeMode::En {
            if let Some(kana_out) = self.handle_kana_on(code, value) {
                out.extend(kana_out);
                return out;
            }
        }

        if mode == ImeMode::Ja && crate::table::is_naginata_key(code) {
            if !self.allow_repeat && self.key_repeat {
                return out;
            }
            let actions = if down { self.ng.press(code) } else { self.ng.release(code) };
            out.extend(self.perform(actions));
            return out;
        }

        out.push(Output::Pass);
        out
    }

    /// H+J pressed together in direct input mode switches to kana input.
    /// The first of the two is held back until it is clear whether a chord follows.
    fn handle_kana_on(&mut self, code: Key, value: i32) -> Option<Vec<Output>> {
        if value != 0 {
            match self.hj_buf {
                None if !self.key_repeat && KANA_ON.contains(&code) => {
                    self.hj_buf = Some(code);
                    Some(Vec::new())
                }
                None => None,
                Some(held) if self.key_repeat && held == code => {
                    // Held H/J entered autorepeat: flush the initial press and
                    // pass this repeat through (keeping `held` in `self.pressed`).
                    self.hj_buf = None;
                    Some(vec![Output::Key(held, 1), Output::Pass])
                }
                Some(held) if held != code && KANA_ON.contains(&code) => {
                    let mut out = self.reset_all_state();
                    out.push(Output::Ime(true));
                    Some(out)
                }
                Some(held) => {
                    // Not a chord: type the held key, then this one, in order.
                    self.pressed.retain(|&k| k != held);
                    self.hj_buf = None;
                    Some(vec![Output::Key(held, 1), Output::Key(held, 0), Output::Key(code, value)])
                }
            }
        } else if self.hj_buf == Some(code) {
            // The held key was released alone: type it.
            self.pressed.retain(|&k| k != code);
            self.hj_buf = None;
            Some(vec![Output::Key(code, 1), Output::Key(code, 0)])
        } else {
            None
        }
    }

    fn perform(&mut self, actions: Vec<Action>) -> Vec<Output> {
        let mut out = Vec::new();
        for action in actions {
            match action {
                Action::Tap(k) => {
                    out.push(Output::Key(k, 1));
                    out.push(Output::Key(k, 0));
                }
                Action::Press(k) => {
                    if !self.synthetic.contains(&k) {
                        self.synthetic.push(k);
                    }
                    out.push(Output::Key(k, 1));
                }
                Action::Release(k) => {
                    self.synthetic.retain(|&s| s != k);
                    out.push(Output::Key(k, 0));
                }
                Action::Repeat(allow) => self.allow_repeat = allow,
                Action::Reset => out.extend(self.reset_all_state()),
                Action::Character(s) => out.push(Output::Character(s)),
                Action::Ime(on) => out.push(Output::Ime(on)),
                Action::Unmatch => {}
            }
        }
        out
    }
}
