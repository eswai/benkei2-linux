//! Chord recognition, ported from Benkei2's `Naginata.swift`.
//!
//! There is no timing: chords are decided only by the order of presses and
//! releases. A chord is typed as soon as the table leaves exactly one
//! candidate, or when another chord starts, or when every key is released.

use crate::keys::{self, Key};
use crate::table::{Action, KeySet, Table};

/// Shift keys for continuous shift (連続シフト), in Benkei2's `NGSHIFT` order.
const NG_SHIFT: &[&[Key]] = &[
    &[keys::D, keys::F],
    &[keys::C, keys::V],
    &[keys::J, keys::K],
    &[keys::M, keys::COMMA],
    &[keys::SPACE],
    &[keys::ENTER],
    &[keys::F],
    &[keys::V],
    &[keys::J],
    &[keys::M],
];

pub struct Naginata {
    table: Table,
    pressed: Vec<Key>,
    /// Untyped input: groups of keys pressed together, e.g. [[M], [J, W]] for なぎ.
    input: Vec<Vec<Key>>,
}

/// Enter is looked up as Space: both are the shift key.
fn lookup_key(k: Key) -> Key {
    if k == keys::ENTER { keys::SPACE } else { k }
}

fn set(keys: &[Key]) -> KeySet {
    let mapped: Vec<Key> = keys.iter().map(|&k| lookup_key(k)).collect();
    KeySet::of(&mapped)
}

impl Naginata {
    pub fn new(table: Table) -> Self {
        Naginata { table, pressed: Vec::new(), input: Vec::new() }
    }

    pub fn set_table(&mut self, table: Table) {
        self.table = table;
        self.reset();
    }

    pub fn reset(&mut self) {
        self.pressed.clear();
        self.input.clear();
    }

    pub fn is_pressed(&self, k: Key) -> bool {
        self.pressed.contains(&k)
    }

    pub fn is_idle(&self) -> bool {
        self.pressed.is_empty() && self.input.is_empty()
    }

    pub fn press(&mut self, kc: Key) -> Vec<Action> {
        if !crate::table::is_naginata_key(kc) {
            return Vec::new();
        }
        if !self.pressed.contains(&kc) {
            self.pressed.push(kc);
        }

        if kc == keys::SPACE || kc == keys::ENTER {
            // No post-shift: Space/Enter always start a new group.
            self.input.push(vec![kc]);
        } else if let Some(last) = self.input.last()
            .filter(|last| last.last() != Some(&kc))
            .map(|last| [last.as_slice(), &[kc]].concat())
            .filter(|joined| self.number_of_candidates(joined) > 0)
        {
            // Could form a chord with the previous group: join it.
            // V, H, E rolled over gives こくて = [[V,H],[E]]; こりゃ is [[V],[H,E]].
            *self.input.last_mut().unwrap() = last;
        } else {
            self.input.push(vec![kc]);
        }

        // Continuous shift: a shift key still held from an earlier chord
        // applies to this one too.
        // Membership tests here use the raw keys (Enter is not Space), as in Benkei2.
        let pressed = KeySet::of(&self.pressed);
        let last = self.input.last().unwrap().clone();
        for rs in NG_SHIFT {
            let rs_set = KeySet::of(rs);
            let rskc: Vec<Key> = rs.iter().copied().chain(last.iter().copied()).collect();
            if !rs.contains(&kc)
                && !rs_set.is_subset(KeySet::of(&last))
                && rs_set.is_subset(pressed)
                && self.number_of_matches(&rskc) > 0
            {
                *self.input.last_mut().unwrap() = rskc;
                break;
            }
        }

        let mut out = Vec::new();
        while self.input.len() > 1
            || (self.input.len() == 1 && self.number_of_candidates(&self.input[0]) == 1)
        {
            let first = self.input.remove(0);
            out.extend(self.ng_type(&first));
        }
        out
    }

    pub fn release(&mut self, kc: Key) -> Vec<Action> {
        if !crate::table::is_naginata_key(kc) {
            return Vec::new();
        }
        self.pressed.retain(|&k| k != kc);

        let mut out = Vec::new();
        if self.pressed.is_empty() {
            // Everything released: flush the whole buffer.
            for group in std::mem::take(&mut self.input) {
                out.extend(self.ng_type(&group));
            }
        } else {
            // An empty group separates what came before from what follows
            // (avoid pushing duplicate empty groups).
            if self.input.last().is_some_and(|l| !l.is_empty()) {
                self.input.push(Vec::new());
            }
            if self
                .input
                .first()
                .is_some_and(|first| !first.is_empty() && self.number_of_candidates(first) == 1)
            {
                let first = self.input.remove(0);
                out.extend(self.ng_type(&first));
            }
        }
        out
    }

    fn ng_type(&self, keys: &[Key]) -> Vec<Action> {
        if keys.is_empty() {
            return Vec::new();
        }
        if keys == [keys::ENTER] {
            return vec![Action::Tap(keys::ENTER)];
        }
        let skc = set(keys);
        if let Some(e) = self.table.entries.iter().find(|e| e.mae.union(e.douji) == skc) {
            return e.actions.clone();
        }
        // e.g. many chords contain J+I but J+I alone is not one:
        // type the last key separately.
        if keys.len() > 1 {
            let (rest, last) = keys.split_at(keys.len() - 1);
            let mut out = self.ng_type(rest);
            out.extend(self.ng_type(last));
            return out;
        }
        vec![Action::Unmatch]
    }

    fn number_of_matches(&self, keys: &[Key]) -> usize {
        if keys.is_empty() {
            return 0;
        }
        let all = set(keys);
        let mut n = 0;
        for k in &self.table.entries {
            match keys.len() {
                1 => {
                    n += (k.mae == all) as usize;
                    n += (k.mae.is_empty() && k.douji == all) as usize;
                }
                2 => {
                    n += (k.mae == all) as usize;
                    n += (k.mae == set(&keys[..1]) && k.douji == set(&keys[1..])) as usize;
                    n += (k.mae.is_empty() && k.douji == all) as usize;
                }
                _ => {
                    n += (k.mae == set(&keys[..2]) && k.douji == set(&keys[2..])) as usize;
                    n += (k.mae == set(&keys[..1]) && k.douji == set(&keys[1..])) as usize;
                    n += (k.mae.is_empty() && k.douji == all) as usize;
                }
            }
        }
        n
    }

    fn number_of_candidates(&self, keys: &[Key]) -> usize {
        if keys.is_empty() {
            return 0;
        }
        let all = set(keys);
        let mut n = 0;
        for k in &self.table.entries {
            match keys.len() {
                1 => {
                    n += k.mae.is_superset(all) as usize;
                    n += (k.mae.is_empty() && k.douji.is_superset(all)) as usize;
                }
                2 => {
                    n += (k.mae == all) as usize;
                    n += (k.mae == set(&keys[..1]) && k.douji.is_superset(set(&keys[1..]))) as usize;
                    if k.mae.is_empty() && k.douji.is_superset(all) {
                        // Do not decide シェ/チェ before the third key arrives.
                        if k.douji.len() > 2 { n = 2 } else { n += 1 }
                    }
                }
                _ => {
                    n += (k.mae == set(&keys[..2]) && k.douji.is_superset(set(&keys[2..]))) as usize;
                    n += (k.mae == set(&keys[..1]) && k.douji.is_superset(set(&keys[1..]))) as usize;
                    n += (k.mae.is_empty() && k.douji.is_superset(all)) as usize;
                }
            }
        }
        n
    }
}
