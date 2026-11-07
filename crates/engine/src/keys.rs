//! Linux evdev key codes and the key names used in naginata.yaml.
//!
//! Names follow Benkei2 where the key exists on both platforms
//! (`A`, `Space`, `Return`, `LeftArrow`, ...). Keys whose meaning differs on
//! macOS use the Linux meaning: `BackSpace` deletes backwards, `Delete` forwards.

pub type Key = u16;

// Codes from linux/input-event-codes.h.
pub const ESC: Key = 1;
pub const N1: Key = 2;
pub const N0: Key = 11;
pub const MINUS: Key = 12;
pub const EQUAL: Key = 13;
pub const BACKSPACE: Key = 14;
pub const TAB: Key = 15;
pub const Q: Key = 16;
pub const W: Key = 17;
pub const E: Key = 18;
pub const R: Key = 19;
pub const T: Key = 20;
pub const Y: Key = 21;
pub const U: Key = 22;
pub const I: Key = 23;
pub const O: Key = 24;
pub const P: Key = 25;
pub const LEFTBRACE: Key = 26;
pub const RIGHTBRACE: Key = 27;
pub const ENTER: Key = 28;
pub const LEFTCTRL: Key = 29;
pub const A: Key = 30;
pub const S: Key = 31;
pub const D: Key = 32;
pub const F: Key = 33;
pub const G: Key = 34;
pub const H: Key = 35;
pub const J: Key = 36;
pub const K: Key = 37;
pub const L: Key = 38;
pub const SEMICOLON: Key = 39;
pub const APOSTROPHE: Key = 40;
pub const GRAVE: Key = 41;
pub const LEFTSHIFT: Key = 42;
pub const BACKSLASH: Key = 43;
pub const Z: Key = 44;
pub const X: Key = 45;
pub const C: Key = 46;
pub const V: Key = 47;
pub const B: Key = 48;
pub const N: Key = 49;
pub const M: Key = 50;
pub const COMMA: Key = 51;
pub const DOT: Key = 52;
pub const SLASH: Key = 53;
pub const RIGHTSHIFT: Key = 54;
pub const KPASTERISK: Key = 55;
pub const LEFTALT: Key = 56;
pub const SPACE: Key = 57;
pub const CAPSLOCK: Key = 58;
pub const F1: Key = 59;
pub const F11: Key = 87;
pub const F13: Key = 183;
pub const ZENKAKUHANKAKU: Key = 85;
pub const RO: Key = 89;
pub const KATAKANA: Key = 90;
pub const HIRAGANA: Key = 91;
pub const HENKAN: Key = 92;
pub const KATAKANAHIRAGANA: Key = 93;
pub const MUHENKAN: Key = 94;
pub const RIGHTCTRL: Key = 97;
pub const RIGHTALT: Key = 100;
pub const HOME: Key = 102;
pub const UP: Key = 103;
pub const PAGEUP: Key = 104;
pub const LEFT: Key = 105;
pub const RIGHT: Key = 106;
pub const END: Key = 107;
pub const DOWN: Key = 108;
pub const PAGEDOWN: Key = 109;
pub const INSERT: Key = 110;
pub const DELETE: Key = 111;
pub const YEN: Key = 124;
pub const LEFTMETA: Key = 125;
pub const RIGHTMETA: Key = 126;

const NAMED: &[(&str, Key)] = &[
    ("A", A), ("B", B), ("C", C), ("D", D), ("E", E), ("F", F), ("G", G),
    ("H", H), ("I", I), ("J", J), ("K", K), ("L", L), ("M", M), ("N", N),
    ("O", O), ("P", P), ("Q", Q), ("R", R), ("S", S), ("T", T), ("U", U),
    ("V", V), ("W", W), ("X", X), ("Y", Y), ("Z", Z),
    ("Return", ENTER), ("Tab", TAB), ("Space", SPACE), ("BackSpace", BACKSPACE),
    ("Delete", DELETE), ("Escape", ESC), ("Insert", INSERT),
    ("Shift", LEFTSHIFT), ("RightShift", RIGHTSHIFT),
    ("Control", LEFTCTRL), ("RightControl", RIGHTCTRL),
    ("Alt", LEFTALT), ("RightAlt", RIGHTALT),
    ("Super", LEFTMETA), ("RightSuper", RIGHTMETA),
    ("CapsLock", CAPSLOCK),
    ("Equal", EQUAL), ("Minus", MINUS), ("LeftBracket", LEFTBRACE),
    ("RightBracket", RIGHTBRACE), ("Quote", APOSTROPHE), ("Semicolon", SEMICOLON),
    ("Backslash", BACKSLASH), ("Comma", COMMA), ("Slash", SLASH), ("Period", DOT),
    ("Grave", GRAVE), ("Yen", YEN), ("Ro", RO),
    ("LeftArrow", LEFT), ("RightArrow", RIGHT), ("UpArrow", UP), ("DownArrow", DOWN),
    ("Home", HOME), ("End", END), ("PageUp", PAGEUP), ("PageDown", PAGEDOWN),
    ("Henkan", HENKAN), ("Muhenkan", MUHENKAN), ("KatakanaHiragana", KATAKANAHIRAGANA),
    ("Katakana", KATAKANA), ("Hiragana", HIRAGANA), ("ZenkakuHankaku", ZENKAKUHANKAKU),
];

/// Looks up a key by its naginata.yaml name.
pub fn by_name(name: &str) -> Option<Key> {
    if let Some(&(_, k)) = NAMED.iter().find(|(n, _)| *n == name) {
        return Some(k);
    }
    // Digits: "1".."9" are consecutive, "0" comes after "9".
    if let [c @ b'0'..=b'9'] = name.as_bytes() {
        return Some(if *c == b'0' { N0 } else { N1 + (*c - b'1') as Key });
    }
    // Function keys F1..F24 are split over three code ranges.
    let n: u16 = name.strip_prefix('F')?.parse().ok()?;
    match n {
        1..=10 => Some(F1 + n - 1),
        11..=12 => Some(F11 + n - 11),
        13..=24 => Some(F13 + n - 13),
        _ => None,
    }
}

/// Reverse lookup, for logs and test output.
pub fn name_of(key: Key) -> Option<&'static str> {
    NAMED.iter().find(|(_, k)| *k == key).map(|(n, _)| *n)
}

pub fn is_modifier(key: Key) -> bool {
    matches!(
        key,
        LEFTCTRL | RIGHTCTRL | LEFTSHIFT | RIGHTSHIFT | LEFTALT | RIGHTALT | LEFTMETA | RIGHTMETA
    )
}

/// Typing keys that Benkei handles: the Linux counterpart of Benkei2's
/// `kVK_ANSI_A ... kVK_Escape` range (letters, digits, symbols, Tab, Return,
/// Space, BackSpace, Escape). Everything else always passes through.
pub fn is_typing_key(key: Key) -> bool {
    (ESC..=SPACE).contains(&key) && !is_modifier(key) && key != KPASTERISK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_resolve() {
        assert_eq!(by_name("J"), Some(J));
        assert_eq!(by_name("1"), Some(N1));
        assert_eq!(by_name("9"), Some(10));
        assert_eq!(by_name("0"), Some(N0));
        assert_eq!(by_name("F12"), Some(88));
        assert_eq!(by_name("F13"), Some(183));
        assert_eq!(by_name("ForwardDelete"), None);
        assert_eq!(name_of(SPACE), Some("Space"));
    }

    #[test]
    fn typing_keys() {
        assert!(is_typing_key(J) && is_typing_key(SPACE) && is_typing_key(ESC));
        assert!(!is_typing_key(LEFTSHIFT) && !is_typing_key(LEFT) && !is_typing_key(CAPSLOCK));
    }
}
