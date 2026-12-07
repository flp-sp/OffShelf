//! Núcleo do OffShelf.
//!
//! Leitura (`paths`, `vdf`, `shortcut`, `grid`) e escrita (`library`) do `shortcuts.vdf`.
//! Toda escrita passa por [`library::add_or_update`], que faz backup, grava de forma atômica e
//! valida o resultado antes de devolver sucesso.
//!
//! `steam_api` consulta a loja e `assets` baixa as artes para `config/grid/`. Nenhuma arte
//! ausente aborta a operação principal: cada uma tem o próprio resultado.
//!
//! `desktop` cria o atalho opcional na Área de Trabalho (`steam://rungameid/<appid>`); erro ali
//! também é aviso, nunca falha da operação principal.

#![warn(clippy::all)]

pub mod appid;
pub mod assets;
pub mod desktop;
pub mod error;
pub mod grid;
pub mod http;
pub mod library;
pub mod paths;
pub mod shortcut;
pub mod steam_api;
pub mod vdf;

pub use error::{Error, Result};
pub use vdf::{Object, Value};
