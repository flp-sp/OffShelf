//! Núcleo do OffShelf.
//!
//! Leitura (`paths`, `vdf`, `shortcut`, `grid`) e escrita (`library`) do `shortcuts.vdf`.
//! Toda escrita passa por [`library::add_or_update`], que faz backup, grava de forma atômica e
//! valida o resultado antes de devolver sucesso.

#![warn(clippy::all)]

pub mod appid;
pub mod error;
pub mod grid;
pub mod library;
pub mod paths;
pub mod shortcut;
pub mod vdf;

pub use error::{Error, Result};
pub use vdf::{Object, Value};
