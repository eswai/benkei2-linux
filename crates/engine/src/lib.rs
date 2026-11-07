//! Naginata-style kana input logic for Benkei, ported from Benkei2 (macOS).
//! Pure logic: no device, IME, or clock access.

pub mod keys;
pub mod naginata;
pub mod remapper;
pub mod table;

pub use naginata::Naginata;
pub use remapper::{ImeMode, Output, Remapper};
pub use table::{Action, Table, TableError};

/// The bundled Linux conversion table.
pub const DEFAULT_TABLE: &str = include_str!("../../../data/naginata.yaml");
