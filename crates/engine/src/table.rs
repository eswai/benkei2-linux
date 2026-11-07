//! naginata.yaml: the conversion table, in Benkei2's schema.
//!
//! ```yaml
//! - mae: [Space]      # keys held first (shift), may be empty
//!   douji: [J]        # keys pressed together
//!   output: の        # documentation only
//!   type:             # actions, in order
//!     - tap: N
//!     - tap: O
//! ```
//!
//! Actions: `tap`, `press`, `release` (a key name), `character` (text sent
//! directly, bypassing the IME), `ime` (`on` / `off`), `repeat` (`true` /
//! `false`: allow key repeat for the held key), `reset`.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::keys::{self, Key};

/// The keys that take part in naginata chords, in Benkei2's `NG_KEYCODE` order.
pub const NG_KEYS: [Key; 32] = [
    keys::Q, keys::W, keys::E, keys::R, keys::T, keys::Y, keys::U, keys::I, keys::O, keys::P,
    keys::A, keys::S, keys::D, keys::F, keys::G, keys::H, keys::J, keys::K, keys::L, keys::SEMICOLON,
    keys::Z, keys::X, keys::C, keys::V, keys::B, keys::N, keys::M, keys::COMMA, keys::DOT, keys::SLASH,
    keys::SPACE, keys::ENTER,
];

/// A set of naginata keys, one bit per entry of [`NG_KEYS`].
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, Debug)]
pub struct KeySet(u32);

impl KeySet {
    pub const EMPTY: KeySet = KeySet(0);

    fn bit(key: Key) -> u32 {
        let i = NG_KEYS.iter().position(|&k| k == key).expect("not a naginata key");
        1 << i
    }

    pub fn of(keys: &[Key]) -> KeySet {
        KeySet(keys.iter().fold(0, |acc, &k| acc | Self::bit(k)))
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn len(self) -> u32 {
        self.0.count_ones()
    }

    pub fn contains(self, key: Key) -> bool {
        self.0 & Self::bit(key) != 0
    }

    pub fn is_subset(self, other: KeySet) -> bool {
        self.0 & !other.0 == 0
    }

    pub fn is_superset(self, other: KeySet) -> bool {
        other.is_subset(self)
    }

    pub fn union(self, other: KeySet) -> KeySet {
        KeySet(self.0 | other.0)
    }
}

pub fn is_naginata_key(key: Key) -> bool {
    NG_KEYS.contains(&key)
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action {
    Tap(Key),
    Press(Key),
    Release(Key),
    Character(String),
    Ime(bool),
    Repeat(bool),
    Reset,
    /// Keys that matched nothing in the table (Benkei2's `unmatch`). Dropped.
    Unmatch,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub mae: KeySet,
    pub douji: KeySet,
    pub output: String,
    pub actions: Vec<Action>,
}

#[derive(Clone, Debug, Default)]
pub struct Table {
    pub entries: Vec<Entry>,
}

#[derive(Debug, thiserror::Error)]
pub enum TableError {
    #[error("YAML: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("entry {index} ({output}): {message}")]
    Entry { index: usize, output: String, message: String },
}

#[derive(Deserialize)]
struct RawEntry {
    mae: Vec<String>,
    douji: Vec<String>,
    #[serde(default)]
    output: Option<serde_yaml::Value>,
    #[serde(rename = "type")]
    actions: Vec<BTreeMap<String, serde_yaml::Value>>,
}

fn scalar(v: &serde_yaml::Value) -> Option<String> {
    match v {
        serde_yaml::Value::String(s) => Some(s.clone()),
        serde_yaml::Value::Bool(b) => Some(b.to_string()),
        serde_yaml::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

impl Table {
    pub fn from_yaml(text: &str) -> Result<Table, TableError> {
        let raw: Vec<RawEntry> = serde_yaml::from_str(text)?;
        let mut entries = Vec::with_capacity(raw.len());
        for (index, r) in raw.into_iter().enumerate() {
            let output = r.output.as_ref().and_then(scalar).unwrap_or_default();
            let err = |message: String| TableError::Entry { index, output: output.clone(), message };

            let chord_keys = |names: &[String]| -> Result<KeySet, TableError> {
                let mut ks = Vec::new();
                for n in names {
                    match keys::by_name(n) {
                        Some(k) if is_naginata_key(k) => ks.push(k),
                        Some(_) => return Err(err(format!("{n} cannot be part of a chord"))),
                        None => return Err(err(format!("unknown key {n}"))),
                    }
                }
                Ok(KeySet::of(&ks))
            };
            let mae = chord_keys(&r.mae)?;
            let douji = chord_keys(&r.douji)?;

            let mut actions = Vec::new();
            for map in &r.actions {
                for (kind, value) in map {
                    let value = scalar(value).ok_or_else(|| err(format!("{kind}: value must be a scalar")))?;
                    let key = || keys::by_name(&value).ok_or_else(|| err(format!("unknown key {value}")));
                    let flag = |on: &str, off: &str| match value.as_str() {
                        v if v == on => Ok(true),
                        v if v == off => Ok(false),
                        v => Err(err(format!("{kind}: expected {on} or {off}, got {v}"))),
                    };
                    actions.push(match kind.as_str() {
                        "tap" => Action::Tap(key()?),
                        "press" => Action::Press(key()?),
                        "release" => Action::Release(key()?),
                        "character" => Action::Character(value),
                        "ime" => Action::Ime(flag("on", "off")?),
                        "repeat" => Action::Repeat(flag("true", "false")?),
                        "reset" => Action::Reset,
                        "unmatch" => Action::Unmatch,
                        other => return Err(err(format!("unknown action {other}"))),
                    });
                }
            }
            entries.push(Entry { mae, douji, output, actions });
        }
        Ok(Table { entries })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_entries() {
        let t = Table::from_yaml(
            "- mae: [Space]\n  douji: [J]\n  output: の\n  type:\n    - tap: N\n    - tap: O\n\
             - mae: []\n  douji: [H, J]\n  type:\n    - ime: on\n",
        )
        .unwrap();
        assert_eq!(t.entries.len(), 2);
        assert_eq!(t.entries[0].mae, KeySet::of(&[keys::SPACE]));
        assert_eq!(t.entries[0].actions, vec![Action::Tap(keys::N), Action::Tap(keys::O)]);
        // YAML 1.1 reads a bare `on` as a string in serde_yaml; both forms work.
        assert_eq!(t.entries[1].actions, vec![Action::Ime(true)]);
    }

    #[test]
    fn rejects_unknown_keys() {
        let e = Table::from_yaml("- mae: []\n  douji: [J]\n  type:\n    - tap: ForwardDelete\n").unwrap_err();
        assert!(e.to_string().contains("unknown key ForwardDelete"), "{e}");
    }
}
