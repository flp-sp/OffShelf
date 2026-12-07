//! Modelo tipado de um atalho não-Steam dentro de `shortcuts.vdf`.
//!
//! O arquivo é uma árvore VDF genérica (`Object`/`Value`); este módulo dá tipo aos campos que o
//! Steam realmente usa, sem perder os que não conhecemos: qualquer chave desconhecida vai para
//! [`Shortcut::extra`] e volta na serialização. Isso evita que uma versão futura do cliente perca
//! dados quando o OffShelf reescrever o arquivo.
//!
//! Ordem dos campos: a mesma que o Steam grava (confirmada na Etapa 0, D3). Manter a ordem é o que
//! permite o round-trip byte a byte usado nos testes.

use indexmap::IndexMap;

use crate::{
    Result, appid,
    vdf::{Object, Value},
};

/// Ordem canônica dos campos conhecidos, igual à observada no `shortcuts.vdf` real.
pub const FIELD_ORDER: [&str; 18] = [
    "appid",
    "AppName",
    "Exe",
    "StartDir",
    "icon",
    "ShortcutPath",
    "LaunchOptions",
    "IsHidden",
    "AllowDesktopConfig",
    "AllowOverlay",
    "OpenVR",
    "Devkit",
    "DevkitGameID",
    "DevkitOverrideAppID",
    "LastPlayTime",
    "FlatpakAppID",
    "sortas",
    "tags",
];

/// Valores padrão de um atalho novo, iguais aos que o Steam grava (D3).
///
/// O `appid` fica em `0` até o chamador decidir: atualizar uma entrada existente preserva o appid
/// original, enquanto criar uma nova usa [`Shortcut::with_generated_appid`].
#[derive(Debug, Clone, PartialEq)]
pub struct Shortcut {
    pub appid: i32,
    pub app_name: String,
    /// Caminho do executável **como o Steam grava**: com aspas literais dentro da string (D4).
    /// Use [`Shortcut::exe_path`] para obter o caminho limpo.
    pub exe: String,
    pub start_dir: String,
    pub icon: String,
    pub shortcut_path: String,
    pub launch_options: String,
    pub is_hidden: i32,
    pub allow_desktop_config: i32,
    pub allow_overlay: i32,
    pub open_vr: i32,
    pub devkit: i32,
    pub devkit_game_id: String,
    pub devkit_override_appid: i32,
    pub last_play_time: i32,
    pub flatpak_app_id: String,
    pub sort_as: String,
    /// `tags` é um objeto com chaves numéricas (`"0"`, `"1"`, …) e o nome da tag como valor.
    pub tags: IndexMap<String, String>,
    /// Campos que este modelo não conhece, na ordem original. Nunca descartar.
    pub extra: Object,
}

impl Shortcut {
    /// Cria um atalho novo com os padrões do Steam e `appid` ainda zerado.
    ///
    /// `exe` pode vir com ou sem aspas; o valor é gravado com aspas, como o Steam faz.
    pub fn new(name: impl Into<String>, exe: impl AsRef<str>) -> Self {
        let name = name.into();
        let exe_path = appid::strip_quotes(exe.as_ref()).to_owned();
        Self {
            appid: 0,
            app_name: name,
            exe: quote_exe(&exe_path),
            start_dir: String::new(),
            icon: String::new(),
            shortcut_path: String::new(),
            launch_options: String::new(),
            is_hidden: 0,
            allow_desktop_config: 1,
            allow_overlay: 1,
            open_vr: 0,
            devkit: 0,
            devkit_game_id: String::new(),
            devkit_override_appid: 0,
            last_play_time: 0,
            flatpak_app_id: String::new(),
            sort_as: String::new(),
            tags: IndexMap::new(),
            extra: Object::new(),
        }
    }

    /// Define o appid gerado pelo OffShelf a partir de `(exe, nome)`.
    ///
    /// Só deve ser chamado ao **criar** uma entrada. Ao atualizar uma existente, o appid original
    /// é preservado para não perder a arte já baixada.
    pub fn with_generated_appid(mut self) -> Self {
        self.appid = appid::generate(&self.exe, &self.app_name) as i32;
        self
    }

    /// Caminho do executável sem as aspas literais do Steam.
    pub fn exe_path(&self) -> &str {
        appid::strip_quotes(&self.exe)
    }

    /// AppID na forma não assinada, usado nos nomes de `config/grid/`.
    pub fn appid_u32(&self) -> u32 {
        self.appid as u32
    }

    /// Lê um atalho de um objeto VDF.
    ///
    /// Campos ausentes assumem os padrões do Steam; chaves desconhecidas vão para [`Self::extra`].
    /// A única exigência é que `Exe` ou `AppName` existam — sem nenhum dos dois a entrada não é
    /// identificável e o erro aponta o problema em vez de gerar um atalho vazio.
    pub fn from_object(object: &Object) -> Result<Self> {
        let app_name = string(object, "AppName");
        let exe = string(object, "Exe");
        if app_name.is_empty() && exe.is_empty() {
            return Err(crate::Error::shortcut(
                "entrada sem AppName e sem Exe não é um atalho válido",
            ));
        }

        let mut shortcut = Self {
            appid: int(object, "appid"),
            app_name,
            exe,
            start_dir: string(object, "StartDir"),
            icon: string(object, "icon"),
            shortcut_path: string(object, "ShortcutPath"),
            launch_options: string(object, "LaunchOptions"),
            is_hidden: int(object, "IsHidden"),
            allow_desktop_config: int(object, "AllowDesktopConfig"),
            allow_overlay: int(object, "AllowOverlay"),
            open_vr: int(object, "OpenVR"),
            devkit: int(object, "Devkit"),
            devkit_game_id: string(object, "DevkitGameID"),
            devkit_override_appid: int(object, "DevkitOverrideAppID"),
            last_play_time: int(object, "LastPlayTime"),
            flatpak_app_id: string(object, "FlatpakAppID"),
            sort_as: string(object, "sortas"),
            tags: IndexMap::new(),
            extra: Object::new(),
        };

        if let Some(Value::Object(tags)) = object.get("tags") {
            for (key, value) in tags {
                let tag = match value {
                    Value::String(value) | Value::WideString(value) => value.clone(),
                    other => other.to_string(),
                };
                shortcut.tags.insert(key.clone(), tag);
            }
        }

        for (key, value) in object {
            // `tags` fora do formato esperado também é preservado, em vez de descartado.
            let tags_inesperado = key == "tags" && value.as_object().is_none();
            if !FIELD_ORDER.contains(&key.as_str()) || tags_inesperado {
                shortcut.extra.insert(key.clone(), value.clone());
            }
        }

        Ok(shortcut)
    }

    /// Converte de volta para a árvore VDF, na ordem canônica do Steam.
    pub fn to_object(&self) -> Object {
        let mut object = Object::new();
        object.insert("appid".into(), Value::Int(self.appid));
        object.insert("AppName".into(), Value::String(self.app_name.clone()));
        object.insert("Exe".into(), Value::String(self.exe.clone()));
        object.insert("StartDir".into(), Value::String(self.start_dir.clone()));
        object.insert("icon".into(), Value::String(self.icon.clone()));
        object.insert(
            "ShortcutPath".into(),
            Value::String(self.shortcut_path.clone()),
        );
        object.insert(
            "LaunchOptions".into(),
            Value::String(self.launch_options.clone()),
        );
        object.insert("IsHidden".into(), Value::Int(self.is_hidden));
        object.insert(
            "AllowDesktopConfig".into(),
            Value::Int(self.allow_desktop_config),
        );
        object.insert("AllowOverlay".into(), Value::Int(self.allow_overlay));
        object.insert("OpenVR".into(), Value::Int(self.open_vr));
        object.insert("Devkit".into(), Value::Int(self.devkit));
        object.insert(
            "DevkitGameID".into(),
            Value::String(self.devkit_game_id.clone()),
        );
        object.insert(
            "DevkitOverrideAppID".into(),
            Value::Int(self.devkit_override_appid),
        );
        object.insert("LastPlayTime".into(), Value::Int(self.last_play_time));
        object.insert(
            "FlatpakAppID".into(),
            Value::String(self.flatpak_app_id.clone()),
        );
        object.insert("sortas".into(), Value::String(self.sort_as.clone()));

        let mut tags = Object::new();
        for (key, value) in &self.tags {
            tags.insert(key.clone(), Value::String(value.clone()));
        }
        object.insert("tags".into(), Value::Object(tags));

        for (key, value) in &self.extra {
            object.insert(key.clone(), value.clone());
        }
        object
    }
}

/// Coloca o caminho entre aspas, como o Steam grava em `Exe`. Idempotente.
pub fn quote_exe(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed.to_owned()
    } else {
        format!("\"{trimmed}\"")
    }
}

/// Lê todos os atalhos de um `shortcuts.vdf` já carregado em memória.
///
/// Devolve na ordem em que estão no arquivo. Chaves ausentes (arquivo vazio) resultam em lista
/// vazia, que é o caso legitimo de uma conta sem nenhum atalho não-Steam.
pub fn parse_shortcuts(bytes: &[u8]) -> Result<Vec<Shortcut>> {
    let parsed = crate::vdf::binary::parse(bytes)?;
    let mut shortcuts = Vec::new();
    let Some(root) = parsed.as_object() else {
        return Ok(shortcuts);
    };
    let Some(Value::Object(entries)) = root.get("shortcuts") else {
        return Ok(shortcuts);
    };

    for (key, value) in entries {
        let Some(object) = value.as_object() else {
            return Err(crate::Error::shortcut(format!(
                "entrada {key:?} não é um objeto"
            )));
        };
        shortcuts.push(Shortcut::from_object(object)?);
    }
    Ok(shortcuts)
}

fn string(object: &Object, key: &str) -> String {
    match object.get(key) {
        Some(Value::String(value)) | Some(Value::WideString(value)) => value.clone(),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

fn int(object: &Object, key: &str) -> i32 {
    object.get(key).and_then(Value::as_int).unwrap_or_default()
}
