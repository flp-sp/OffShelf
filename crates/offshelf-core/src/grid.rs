//! Listagem do diretório `config/grid/` (somente leitura).

use std::{
    fs,
    path::{Path, PathBuf},
};

use crate::error::{Error, Result};

#[derive(Debug, Clone)]
pub struct GridEntry {
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    /// `None` quando o arquivo não é uma imagem reconhecida.
    pub dimensions: Option<(u32, u32)>,
}

impl GridEntry {
    /// AppID embutido no nome do arquivo, quando o padrão do Steam é reconhecível.
    ///
    /// Confirmado na Etapa 0 (D7): o Steam grava `<appid><sufixo>.<ext>`, com o appid na forma
    /// não assinada — `<appid>.jpg`, `<appid>p.jpg`, `<appid>_hero.jpg`, `<appid>_logo.jpg`.
    pub fn appid_in_name(&self) -> Option<u32> {
        let digits: String = self.name.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return None;
        }
        digits.parse().ok()
    }

    /// Sufixo depois dos dígitos, antes da extensão (`p`, `_hero`, `_logo`, ...).
    pub fn suffix_in_name(&self) -> Option<&str> {
        let digits = self
            .name
            .chars()
            .take_while(|c: &char| c.is_ascii_digit())
            .count();
        let rest = &self.name[digits..];
        let stem = match rest.rfind('.') {
            Some(dot) => &rest[..dot],
            None => rest,
        };
        if stem.is_empty() { None } else { Some(stem) }
    }
}

pub fn list(dir: &Path) -> Result<Vec<GridEntry>> {
    let entries = fs::read_dir(dir).map_err(|source| Error::List {
        path: dir.to_path_buf(),
        source,
    })?;

    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if !metadata.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        out.push(GridEntry {
            dimensions: image::image_dimensions(&path).ok(),
            name,
            path,
            bytes: metadata.len(),
        });
    }

    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}
