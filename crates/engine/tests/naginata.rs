//! Ported from Benkei2Tests.swift, run against the bundled Linux table,
//! plus Linux-specific cases.

use engine::keys::*;
use engine::{Action, ImeMode, Naginata, Output, Remapper, Table, DEFAULT_TABLE};

fn table() -> Table {
    Table::from_yaml(DEFAULT_TABLE).expect("bundled naginata.yaml must load")
}

fn ng() -> Naginata {
    Naginata::new(table())
}

enum Ev {
    Dn(Key),
    Up(Key),
}
use Ev::*;

fn emit(ng: &mut Naginata, events: &[Ev]) -> Vec<Action> {
    let mut out = Vec::new();
    for e in events {
        out.extend(match e {
            Dn(k) => ng.press(*k),
            Up(k) => ng.release(*k),
        });
    }
    out
}

fn tap(ng: &mut Naginata, k: Key) -> Vec<Action> {
    emit(ng, &[Dn(k), Up(k)])
}

/// Press in order, release in reverse.
fn chord(ng: &mut Naginata, ks: &[Key]) -> Vec<Action> {
    let mut evs: Vec<Ev> = ks.iter().map(|&k| Dn(k)).collect();
    evs.extend(ks.iter().rev().map(|&k| Up(k)));
    emit(ng, &evs)
}

fn taps(ks: &[Key]) -> Vec<Action> {
    ks.iter().map(|&k| Action::Tap(k)).collect()
}

#[test]
fn bundled_table_loads() {
    assert!(table().entries.len() > 200);
}

#[test]
fn basic_key_press() {
    let mut ng = ng();
    assert_eq!(tap(&mut ng, J), taps(&[A])); // あ
    assert_eq!(tap(&mut ng, K), taps(&[I])); // い
    assert_eq!(tap(&mut ng, G), taps(&[X, T, U])); // っ
}

#[test]
fn space_shift_combination() {
    let mut ng = ng();
    assert_eq!(chord(&mut ng, &[SPACE, J]), taps(&[N, O])); // の
}

#[test]
fn dakuten_combination() {
    let mut ng = ng();
    assert_eq!(chord(&mut ng, &[J, F]), taps(&[G, A])); // が
}

#[test]
fn edit_mode_combination() {
    let mut ng = ng();
    assert_eq!(chord(&mut ng, &[J, K, T]), taps(&[SLASH])); // ・
}

#[test]
fn ime_toggle_keys() {
    let mut ng = ng();
    assert_eq!(chord(&mut ng, &[H, J]), vec![Action::Ime(true)]);
    assert_eq!(chord(&mut ng, &[F, G]), vec![Action::Ime(false)]);
}

#[test]
fn special_controls() {
    let mut ng = ng();
    assert_eq!(tap(&mut ng, U), taps(&[BACKSPACE]));
    assert_eq!(tap(&mut ng, T), taps(&[LEFT]));
    assert_eq!(tap(&mut ng, Y), taps(&[RIGHT]));
}

#[test]
fn sequential_input() {
    let mut ng = ng();
    assert_eq!(tap(&mut ng, J), taps(&[A]));
    assert_eq!(tap(&mut ng, K), taps(&[I]));
    assert!(ng.is_idle());
}

#[test]
fn reset_clears_buffer() {
    let mut ng = ng();
    ng.press(SPACE);
    ng.reset();
    assert!(ng.is_idle());
}

#[test]
fn enter_is_a_shift_key() {
    let mut ng = ng();
    assert_eq!(chord(&mut ng, &[ENTER, J]), taps(&[N, O])); // の
    assert_eq!(tap(&mut ng, ENTER), taps(&[ENTER]));
}

#[test]
fn continuous_shift() {
    // Holding Space across chords shifts each of them: の の
    let mut ng = ng();
    let out = emit(&mut ng, &[Dn(SPACE), Dn(J), Up(J), Dn(J), Up(J), Up(SPACE)]);
    assert_eq!(out, taps(&[N, O, N, O]));
}

#[test]
fn rollover_kokute() {
    // V, H, E rolled over: こくて
    let mut ng = ng();
    let out = emit(&mut ng, &[Dn(V), Dn(H), Up(V), Dn(E), Up(H), Up(E)]);
    assert_eq!(out, taps(&[K, O, K, U, T, E]));
}

#[test]
fn linux_edit_keys() {
    let mut ng = ng();
    // {Home}: Command+Left on macOS
    assert_eq!(chord(&mut ng, &[D, F, Y]), taps(&[HOME]));
    // ^c: copy
    assert_eq!(
        chord(&mut ng, &[C, V, H]),
        vec![Action::Press(LEFTCTRL), Action::Tap(C), Action::Release(LEFTCTRL)]
    );
    // ^y: redo
    assert_eq!(
        chord(&mut ng, &[C, V, SLASH]),
        vec![Action::Press(LEFTCTRL), Action::Tap(Y), Action::Release(LEFTCTRL)]
    );
    // {Del}: forward delete
    assert_eq!(chord(&mut ng, &[D, F, O]), taps(&[DELETE]));
    // 「
    assert_eq!(chord(&mut ng, &[J, K, F]), vec![Action::Character("「".into())]);
}

// ---- Remapper ----

fn remapper() -> Remapper {
    Remapper::new(table())
}

fn keys_of(out: &[Output]) -> Vec<(Key, i32)> {
    out.iter()
        .filter_map(|o| match o {
            Output::Key(k, v) => Some((*k, *v)),
            _ => None,
        })
        .collect()
}

#[test]
fn ja_mode_converts() {
    let mut r = remapper();
    assert_eq!(r.handle(J, 1, ImeMode::Ja), vec![]);
    let out = r.handle(J, 0, ImeMode::Ja);
    assert_eq!(keys_of(&out), vec![(A, 1), (A, 0)]);
}

#[test]
fn en_mode_passes_through() {
    let mut r = remapper();
    assert_eq!(r.handle(A, 1, ImeMode::En), vec![Output::Pass]);
    assert_eq!(r.handle(A, 0, ImeMode::En), vec![Output::Pass]);
}

#[test]
fn en_mode_hj_turns_ime_on() {
    let mut r = remapper();
    assert_eq!(r.handle(H, 1, ImeMode::En), vec![]);
    assert_eq!(r.handle(J, 1, ImeMode::En), vec![Output::Ime(true)]);
}

#[test]
fn en_mode_held_h_keeps_order() {
    let mut r = remapper();
    assert_eq!(r.handle(H, 1, ImeMode::En), vec![]);
    let out = r.handle(U, 1, ImeMode::En);
    assert_eq!(keys_of(&out), vec![(H, 1), (H, 0), (U, 1)]);
    // H released alone after being held back
    let mut r = remapper();
    r.handle(J, 1, ImeMode::En);
    assert_eq!(keys_of(&r.handle(J, 0, ImeMode::En)), vec![(J, 1), (J, 0)]);
}

#[test]
fn modifiers_pass_through() {
    let mut r = remapper();
    assert_eq!(r.handle(LEFTCTRL, 1, ImeMode::Ja), vec![Output::Pass]);
    assert_eq!(r.handle(C, 1, ImeMode::Ja), vec![Output::Pass]);
    assert_eq!(r.handle(C, 0, ImeMode::Ja), vec![Output::Pass]);
    assert_eq!(r.handle(LEFTCTRL, 0, ImeMode::Ja), vec![Output::Pass]);
}

#[test]
fn ctrl_shift_suspend_and_resume() {
    let mut r = remapper();
    r.handle(LEFTCTRL, 1, ImeMode::Ja);
    r.handle(LEFTSHIFT, 1, ImeMode::Ja);
    assert_eq!(r.handle(N0, 1, ImeMode::Ja), vec![]);
    assert!(!r.enabled());
    r.handle(LEFTSHIFT, 0, ImeMode::Ja);
    r.handle(LEFTCTRL, 0, ImeMode::Ja);
    assert_eq!(r.handle(J, 1, ImeMode::Ja), vec![Output::Pass]);
    assert_eq!(r.handle(J, 0, ImeMode::Ja), vec![Output::Pass]);
    r.handle(RIGHTCTRL, 1, ImeMode::Ja);
    r.handle(RIGHTSHIFT, 1, ImeMode::Ja);
    assert_eq!(r.handle(N1, 1, ImeMode::Ja), vec![]);
    assert!(r.enabled());
}

#[test]
fn repeat_is_suppressed() {
    let mut r = remapper();
    r.handle(J, 1, ImeMode::Ja);
    assert_eq!(r.handle(J, 2, ImeMode::Ja), vec![]);
    assert_eq!(keys_of(&r.handle(J, 0, ImeMode::Ja)), vec![(A, 1), (A, 0)]);
}

#[test]
fn stray_key_up_passes() {
    let mut r = remapper();
    assert_eq!(r.handle(J, 0, ImeMode::Ja), vec![Output::Pass]);
}

#[test]
fn non_typing_keys_pass() {
    let mut r = remapper();
    assert_eq!(r.handle(LEFT, 1, ImeMode::Ja), vec![Output::Pass]);
}

#[test]
fn en_mode_hj_repeat_does_not_break() {
    let mut r = remapper();
    // Initial press is held back to detect H+J chord.
    assert_eq!(r.handle(H, 1, ImeMode::En), vec![]);
    // Autorepeat flushes initial press and passes the repeat through.
    assert_eq!(r.handle(H, 2, ImeMode::En), vec![Output::Key(H, 1), Output::Pass]);
    // Subsequent repeats pass through without re-buffering.
    assert_eq!(r.handle(H, 2, ImeMode::En), vec![Output::Pass]);
    // Release passes through cleanly.
    assert_eq!(r.handle(H, 0, ImeMode::En), vec![Output::Pass]);
    assert!(r.is_idle());
}

#[test]
fn continuous_shift_flushes_without_empty_buffer_lag() {
    let mut ng = ng();
    // Holding Space: V (2 candidates: Space+V and Space+V+M), release V, then press K (Space+K = も).
    assert_eq!(ng.press(SPACE), vec![]);
    assert_eq!(ng.press(V), vec![]);
    assert_eq!(ng.release(V), vec![]);
    let on_k_press = ng.press(K);
    // Both Space+V (、\n) and Space+K (も) flush immediately on K press.
    assert_eq!(on_k_press, taps(&[COMMA, ENTER, M, O]));
    assert_eq!(ng.release(K), vec![]);
    assert_eq!(ng.release(SPACE), vec![]);
    assert!(ng.is_idle());
}

#[test]
fn reconversion_uses_henkan() {
    let mut ng = ng();
    assert_eq!(chord(&mut ng, &[D, F, I]), taps(&[HENKAN]));
    assert_eq!(chord(&mut ng, &[C, V, I]), taps(&[HENKAN]));
}

#[test]
fn ctrl_shift_shortcut_ignores_extra_modifiers() {
    let mut r = remapper();
    // Super+Ctrl+Shift+0 should not suspend Benkei.
    r.handle(LEFTMETA, 1, ImeMode::Ja);
    r.handle(LEFTCTRL, 1, ImeMode::Ja);
    r.handle(LEFTSHIFT, 1, ImeMode::Ja);
    assert_eq!(r.handle(N0, 1, ImeMode::Ja), vec![Output::Pass]);
    assert!(r.enabled());
    r.handle(LEFTSHIFT, 0, ImeMode::Ja);
    r.handle(LEFTCTRL, 0, ImeMode::Ja);
    r.handle(LEFTMETA, 0, ImeMode::Ja);

    // Alt+Ctrl+Shift+0 should not suspend Benkei either.
    r.handle(LEFTALT, 1, ImeMode::Ja);
    r.handle(LEFTCTRL, 1, ImeMode::Ja);
    r.handle(LEFTSHIFT, 1, ImeMode::Ja);
    assert_eq!(r.handle(N0, 1, ImeMode::Ja), vec![Output::Pass]);
    assert!(r.enabled());
}

#[test]
fn synthetic_keys_released_on_reset_paths() {
    let custom = Table::from_yaml(
        "- mae: []\n  douji: [J]\n  type:\n    - press: Shift\n",
    )
    .unwrap();
    let mut r = Remapper::new(custom.clone());
    assert_eq!(r.handle(J, 1, ImeMode::Ja), vec![Output::Key(LEFTSHIFT, 1)]);
    assert_eq!(r.set_enabled(false), vec![Output::Key(LEFTSHIFT, 0)]);

    let mut r = Remapper::new(custom);
    assert_eq!(r.handle(J, 1, ImeMode::Ja), vec![Output::Key(LEFTSHIFT, 1)]);
    // Mode switch drops state and releases synthetic Shift.
    assert_eq!(r.handle(A, 1, ImeMode::En), vec![Output::Key(LEFTSHIFT, 0), Output::Pass]);
}

#[test]
fn non_naginata_key_does_not_panic() {
    let mut ng = ng();
    assert_eq!(ng.press(TAB), vec![]);
    assert_eq!(ng.release(TAB), vec![]);
    assert!(ng.is_idle());
}
