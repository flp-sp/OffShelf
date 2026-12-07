use std::path::{Path, PathBuf};

use thiserror::Error;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error)]
pub enum Error {
    #[error("instalação do Steam não encontrada (procurei em: {searched})")]
    SteamNotFound { searched: String },

    #[error("não foi possível determinar o usuário ativo do Steam em {userdata}")]
    ActiveUserNotFound { userdata: PathBuf },

    #[error("falha ao ler {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("falha ao listar {path}: {source}")]
    List {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("falha ao criar {path}: {source}")]
    CreateDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("não foi possível determinar a pasta da Área de Trabalho: {reason}")]
    DesktopUnknown { reason: String },

    #[error("falha ao gravar {path}: {source}")]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("gravação em {path} não passou na validação ({reason}); o backup foi restaurado")]
    ValidationRolledBack { path: PathBuf, reason: String },

    #[error(
        "gravação em {path} não passou na validação ({reason}) e o backup {backup} não pôde ser restaurado: {restore}; restaure manualmente o arquivo antes de abrir o Steam"
    )]
    ValidationRestoreFailed {
        path: PathBuf,
        backup: PathBuf,
        reason: String,
        restore: String,
    },

    #[error("VDF inválido: {message}")]
    Vdf { message: String },

    #[error("atalho inválido: {message}")]
    InvalidShortcut { message: String },

    #[error("não foi possível consultar a Steam em {url}: {message}")]
    Api { url: String, message: String },

    #[error("imagem inválida em {path}: {message}")]
    InvalidImage { path: PathBuf, message: String },

    #[error("nenhum jogo encontrado na loja Steam para \"{query}\"")]
    GameNotFound { query: String },

    #[error(
        "mais de um jogo encontrado para \"{query}\": {candidates}. Use --steam-appid <id> para escolher"
    )]
    AmbiguousGame { query: String, candidates: String },
}

impl Error {
    pub(crate) fn vdf(message: impl Into<String>) -> Self {
        Error::Vdf {
            message: message.into(),
        }
    }

    pub(crate) fn shortcut(message: impl Into<String>) -> Self {
        Error::InvalidShortcut {
            message: message.into(),
        }
    }

    pub(crate) fn api(url: impl Into<String>, message: impl Into<String>) -> Self {
        Error::Api {
            url: url.into(),
            message: message.into(),
        }
    }

    pub(crate) fn invalid_image(path: &Path, message: impl Into<String>) -> Self {
        Error::InvalidImage {
            path: path.to_path_buf(),
            message: message.into(),
        }
    }
}
