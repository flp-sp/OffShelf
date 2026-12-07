use std::path::PathBuf;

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
}
