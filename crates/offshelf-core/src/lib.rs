//! Núcleo do OffShelf.
//!
//! A Etapa 0 é estritamente **somente leitura**: nada aqui grava em arquivos do Steam.
//! Toda funcionalidade de escrita entra na Etapa 2, depois que o formato real do
//! `shortcuts.vdf` e o cálculo do appid forem validados contra um atalho criado à mão.

#![warn(clippy::all)]

pub mod appid;
pub mod error;
pub mod grid;
pub mod paths;
pub mod shortcut;
pub mod vdf;

pub use error::{Error, Result};
pub use vdf::{Object, Value};
