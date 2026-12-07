//! Descoberta da instalação do Steam e do usuário ativo.
//!
//! Nada aqui escreve em disco. Os caminhos seguem `SPECS/02-tecnico.md`.

use std::{
    env, fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use crate::{
    error::{Error, Result},
    vdf::{self, Object, Value},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    Native,
    Flatpak,
    Windows,
}

impl InstallKind {
    pub fn as_str(self) -> &'static str {
        match self {
            InstallKind::Native => "nativo",
            InstallKind::Flatpak => "flatpak",
            InstallKind::Windows => "windows",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SteamInstall {
    root: PathBuf,
    kind: InstallKind,
}

impl SteamInstall {
    /// Usa um diretório informado manualmente, validando no mesmo critério da detecção.
    pub fn from_root(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        if is_valid_root(&root) {
            Ok(Self {
                root,
                kind: InstallKind::Native,
            })
        } else {
            Err(Error::SteamNotFound {
                searched: root.display().to_string(),
            })
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn kind(&self) -> InstallKind {
        self.kind
    }

    pub fn userdata_dir(&self) -> PathBuf {
        self.root.join("userdata")
    }

    pub fn loginusers_path(&self) -> PathBuf {
        self.root.join("config").join("loginusers.vdf")
    }

    /// Diretório `<steam>/userdata/<account_id>/config`.
    ///
    /// Atenção: a pasta em `userdata/` é nomeada pelo **SteamID32**, não pelo SteamID64 que
    /// aparece em `loginusers.vdf`. O diretório resolvido do usuário é a fonte da verdade.
    pub fn user_config_dir(&self, user: &SteamUser) -> PathBuf {
        let dir = user
            .directory
            .clone()
            .or_else(|| self.account_dir(&user.steam_id))
            .unwrap_or_else(|| self.userdata_dir().join(&user.steam_id));
        dir.join("config")
    }

    pub fn shortcuts_path(&self, user: &SteamUser) -> PathBuf {
        self.user_config_dir(user).join("shortcuts.vdf")
    }

    pub fn grid_dir(&self, user: &SteamUser) -> PathBuf {
        self.user_config_dir(user).join("grid")
    }

    /// Usuário ativo: `AutoLogin` → maior `timestamp` → `userdata` mais recente.
    ///
    /// Contas em `loginusers.vdf` sem diretório correspondente em `userdata/` são ignoradas,
    /// para não escolher uma conta que não tem `config/` para gravar.
    pub fn active_user(&self) -> Result<SteamUser> {
        let users = self.read_login_users()?;

        let mut mapped: Vec<(bool, i64, String)> = users
            .iter()
            .filter(|user| self.account_dir(&user.steam_id).is_some())
            .map(|user| (user.auto_login, user.timestamp, user.steam_id.clone()))
            .collect();
        mapped.sort();

        if let Some((_, _, steam_id)) = mapped.pop() {
            return self.user_from_id(steam_id);
        }

        self.newest_userdata_entry()
    }

    /// Todas as contas que já logaram nesta instalação.
    pub fn read_login_users(&self) -> Result<Vec<SteamUser>> {
        let path = self.loginusers_path();
        let text = fs::read_to_string(&path).map_err(|source| Error::Read {
            path: path.clone(),
            source,
        })?;
        let parsed = vdf::text::parse(&text)?;
        let mut users = Vec::new();

        let Some(root) = parsed.as_object() else {
            return Ok(users);
        };
        let Some(Value::Object(accounts)) = root.get("users") else {
            return Ok(users);
        };

        for (steam_id, value) in accounts {
            let Value::Object(fields) = value else {
                continue;
            };
            users.push(SteamUser {
                steam_id: steam_id.clone(),
                persona_name: field_str(fields, "PersonaName").unwrap_or_default(),
                account_name: field_str(fields, "AccountName").unwrap_or_default(),
                auto_login: field_str(fields, "AutoLogin").is_some_and(|value| value == "1"),
                timestamp: field_str(fields, "timestamp")
                    .and_then(|value| value.parse::<i64>().ok())
                    .unwrap_or_default(),
                directory: None,
            });
        }

        Ok(users)
    }

    /// Diretório `<userdata>/<account_id>` correspondente a um SteamID64.
    pub fn account_dir(&self, steam_id: &str) -> Option<PathBuf> {
        let userdata = self.userdata_dir();
        let direct = userdata.join(steam_id);
        if direct.is_dir() {
            return Some(direct);
        }
        let steam_id64: u64 = steam_id.parse().ok()?;
        let account_id = steam_id64.checked_sub(Self::ACCOUNT_ID_BASE)?;
        let path = userdata.join(account_id.to_string());
        path.is_dir().then_some(path)
    }

    /// Converte SteamID64 → SteamID32 (nome usado em `userdata/`).
    ///
    /// Descoberto na Etapa 0: `76561199289564628` corresponde ao diretório `1329298900`.
    const ACCOUNT_ID_BASE: u64 = 76_561_197_960_265_728;

    fn user_from_id(&self, steam_id: String) -> Result<SteamUser> {
        let Some(dir) = self.account_dir(&steam_id) else {
            return Err(Error::ActiveUserNotFound {
                userdata: self.userdata_dir(),
            });
        };
        let users = self.read_login_users()?;
        let mut user = users
            .into_iter()
            .find(|user| user.steam_id == steam_id)
            .unwrap_or(SteamUser {
                steam_id,
                persona_name: String::new(),
                account_name: String::new(),
                auto_login: false,
                timestamp: 0,
                directory: None,
            });
        user.directory = Some(dir);
        Ok(user)
    }

    /// Fallback: conta cujo diretório em `userdata/` foi modificado mais recentemente.
    fn newest_userdata_entry(&self) -> Result<SteamUser> {
        let userdata = self.userdata_dir();
        let entries = fs::read_dir(&userdata).map_err(|source| Error::List {
            path: userdata.clone(),
            source,
        })?;

        let mut best: Option<(SystemTime, PathBuf)> = None;
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if !name.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let modified = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if best
                .as_ref()
                .is_none_or(|(best_time, _)| modified > *best_time)
            {
                best = Some((modified, path));
            }
        }

        let Some((_, path)) = best else {
            return Err(Error::ActiveUserNotFound {
                userdata: self.userdata_dir(),
            });
        };
        let steam_id = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();

        Ok(SteamUser {
            steam_id,
            persona_name: String::new(),
            account_name: String::new(),
            auto_login: false,
            timestamp: 0,
            directory: Some(path),
        })
    }
}

#[derive(Debug, Clone)]
pub struct SteamUser {
    pub steam_id: String,
    pub account_name: String,
    pub persona_name: String,
    pub auto_login: bool,
    pub timestamp: i64,
    pub directory: Option<PathBuf>,
}

/// Procura a instalação do Steam nos caminhos conhecidos.
///
/// A ordem importa: no Linux, nativo antes de Flatpak; no Windows, o registro antes dos
/// diretórios padrão. O primeiro caminho válido vence.
pub fn detect() -> Result<SteamInstall> {
    #[cfg(windows)]
    let list = windows_candidates_from_system();

    #[cfg(not(windows))]
    let list = {
        let home = home_dir();
        let xdg_data_home = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
        candidates(home.as_deref(), xdg_data_home.as_deref())
    };

    detect_candidates(list)
}

/// Candidatos em ordem de precedência, sem tocar no ambiente real.
///
/// Separado de [`detect`] para permitir testar a ordem e o Flatpak simulado sem alterar
/// variáveis de ambiente do processo (que são globais e quebram testes paralelos).
#[cfg(not(windows))]
fn candidates(home: Option<&Path>, xdg_data_home: Option<&Path>) -> Vec<(PathBuf, InstallKind)> {
    let mut candidates = Vec::new();

    if let Some(home) = home {
        candidates.push((home.join(".local/share/Steam"), InstallKind::Native));
        candidates.push((home.join(".steam/steam"), InstallKind::Native));
        candidates.push((
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
            InstallKind::Flatpak,
        ));
    }

    if let Some(xdg_data_home) = xdg_data_home {
        candidates.push((xdg_data_home.join("Steam"), InstallKind::Native));
    }

    candidates
}

/// Candidatos do Windows, também separados do ambiente para permitir teste em qualquer SO.
///
/// O registro vem primeiro porque reflete a pasta escolhida pelo usuário (inclusive fora de
/// `Program Files`); `%ProgramFiles(x86)%` e `%ProgramFiles%` são os padrões.
#[cfg(windows)]
fn windows_candidates_from_system() -> Vec<(PathBuf, InstallKind)> {
    let registry = registry_steam_path();
    let program_files_x86 = env::var_os("ProgramFiles(x86)").map(PathBuf::from);
    let program_files = env::var_os("ProgramFiles").map(PathBuf::from);
    windows_candidates(
        registry,
        program_files_x86.as_deref(),
        program_files.as_deref(),
    )
}

#[cfg(any(windows, test))]
fn windows_candidates(
    registry: Option<PathBuf>,
    program_files_x86: Option<&Path>,
    program_files: Option<&Path>,
) -> Vec<(PathBuf, InstallKind)> {
    let mut candidates = Vec::new();

    if let Some(path) = registry.filter(|path| !path.as_os_str().is_empty()) {
        candidates.push((path, InstallKind::Windows));
    }
    for root in [program_files_x86, program_files].into_iter().flatten() {
        candidates.push((root.join("Steam"), InstallKind::Windows));
    }

    candidates
}

/// Lê `SteamPath` (ou `InstallPath`) de `HKCU\Software\Valve\Steam`.
#[cfg(windows)]
fn registry_steam_path() -> Option<PathBuf> {
    use winreg::{RegKey, enums::HKEY_CURRENT_USER};

    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam")
        .ok()?;
    for name in ["SteamPath", "InstallPath"] {
        let Ok(value) = key.get_value::<String, _>(name) else {
            continue;
        };
        let value = value.trim();
        if !value.is_empty() {
            return Some(PathBuf::from(value));
        }
    }
    None
}

/// Primeiro candidato válido vence; devolve a lista pesquisada quando nenhum serve.
fn detect_candidates(candidates: Vec<(PathBuf, InstallKind)>) -> Result<SteamInstall> {
    let mut searched = Vec::new();

    for (candidate, kind) in candidates {
        searched.push(candidate.display().to_string());
        if is_valid_root(&candidate) {
            return Ok(SteamInstall {
                root: normalize(&candidate),
                kind,
            });
        }
    }

    Err(Error::SteamNotFound {
        searched: searched.join(", "),
    })
}

#[cfg(not(windows))]
fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from)
}

/// Uma instalação é válida se tiver `config/loginusers.vdf` e `userdata/`.
fn is_valid_root(root: &Path) -> bool {
    root.join("config").join("loginusers.vdf").is_file() && root.join("userdata").is_dir()
}

fn normalize(path: &Path) -> PathBuf {
    strip_verbatim(path.canonicalize().unwrap_or_else(|_| path.to_path_buf()))
}

/// Remove o prefixo verbatim (`\\?\`) que `canonicalize` acrescenta no Windows.
///
/// Sem isso, o mesmo arquivo teria duas representações (`\\?\C:\…` quando canonicalizado e
/// `C:\…` no fallback), quebrando a deduplicação. Em outros sistemas devolve o caminho intacto.
pub(crate) fn strip_verbatim(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.as_os_str().to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    path
}

fn field_str(object: &Object, key: &str) -> Option<String> {
    match object.get(key) {
        Some(Value::String(value)) | Some(Value::WideString(value)) => Some(value.clone()),
        Some(other) => Some(other.to_string()),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn fake_root(root: &Path) {
        fs::create_dir_all(root.join("config")).unwrap();
        fs::write(root.join("config/loginusers.vdf"), "\"users\"\n{\n}\n").unwrap();
        fs::create_dir_all(root.join("userdata")).unwrap();
    }

    #[cfg(not(windows))]
    #[test]
    fn candidatos_ficam_em_ordem_de_precedencia() {
        let home = Path::new("/home/teste");
        let list = candidates(Some(home), Some(Path::new("/dados")));
        let paths: Vec<&Path> = list.iter().map(|(path, _)| path.as_path()).collect();

        assert_eq!(
            paths,
            vec![
                Path::new("/home/teste/.local/share/Steam"),
                Path::new("/home/teste/.steam/steam"),
                Path::new("/home/teste/.var/app/com.valvesoftware.Steam/.local/share/Steam"),
                Path::new("/dados/Steam"),
            ]
        );
        assert_eq!(list[2].1, InstallKind::Flatpak);
        assert_eq!(list[0].1, InstallKind::Native);
    }

    #[cfg(not(windows))]
    #[test]
    fn detecta_flatpak_simulado_quando_nao_ha_nativo() {
        let temp = tempfile::tempdir().unwrap();
        let flatpak = temp
            .path()
            .join(".var/app/com.valvesoftware.Steam/.local/share/Steam");
        fake_root(&flatpak);

        let install = detect_candidates(candidates(Some(temp.path()), None)).unwrap();
        assert_eq!(install.kind(), InstallKind::Flatpak);
        assert_eq!(install.root(), flatpak.canonicalize().unwrap());
    }

    #[cfg(not(windows))]
    #[test]
    fn nativo_tem_precedencia_sobre_flatpak() {
        let temp = tempfile::tempdir().unwrap();
        let native = temp.path().join(".local/share/Steam");
        fake_root(&native);
        fake_root(
            &temp
                .path()
                .join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
        );

        let install = detect_candidates(candidates(Some(temp.path()), None)).unwrap();
        assert_eq!(install.kind(), InstallKind::Native);
        assert_eq!(install.root(), native.canonicalize().unwrap());
    }

    #[cfg(not(windows))]
    #[test]
    fn sem_candidatos_validos_o_erro_lista_os_caminhos() {
        let temp = tempfile::tempdir().unwrap();
        let erro = detect_candidates(candidates(Some(temp.path()), None))
            .unwrap_err()
            .to_string();
        assert!(erro.contains("loginusers") || erro.contains("não encontrada"));
        assert!(erro.contains(".var/app/com.valvesoftware.Steam"));
    }

    #[test]
    fn candidatos_windows_privilegiam_o_registro() {
        let list = windows_candidates(
            Some(PathBuf::from(r"C:\Steam")),
            Some(Path::new(r"C:\Program Files (x86)")),
            Some(Path::new(r"C:\Program Files")),
        );

        assert_eq!(list[0].0, PathBuf::from(r"C:\Steam"));
        assert_eq!(list[0].1, InstallKind::Windows);
        assert_eq!(
            list[1].0,
            Path::new(r"C:\Program Files (x86)").join("Steam")
        );
        assert_eq!(list[2].0, Path::new(r"C:\Program Files").join("Steam"));
    }

    #[test]
    fn candidatos_windows_sem_registro_usam_program_files() {
        let list = windows_candidates(
            None,
            Some(Path::new(r"C:\Program Files (x86)")),
            Some(Path::new(r"C:\Program Files")),
        );

        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0].0,
            Path::new(r"C:\Program Files (x86)").join("Steam")
        );
        assert_eq!(list[1].0, Path::new(r"C:\Program Files").join("Steam"));

        // Registro vazio não vira candidato.
        let list = windows_candidates(
            Some(PathBuf::new()),
            Some(Path::new(r"C:\Program Files (x86)")),
            None,
        );
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn primeiro_candidato_valido_vence() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("inexistente");
        let valid = temp.path().join("Steam");
        fake_root(&valid);

        let install = detect_candidates(vec![
            (missing, InstallKind::Native),
            (valid.clone(), InstallKind::Windows),
        ])
        .unwrap();

        assert_eq!(install.kind(), InstallKind::Windows);
        assert_eq!(install.root(), normalize(&valid));
    }

    #[cfg(windows)]
    #[test]
    fn remove_prefixo_verbatim_do_windows() {
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\C:\Steam")),
            PathBuf::from(r"C:\Steam")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"\\?\UNC\servidor\share")),
            PathBuf::from(r"\\servidor\share")
        );
        assert_eq!(
            strip_verbatim(PathBuf::from(r"C:\Steam")),
            PathBuf::from(r"C:\Steam")
        );
    }
}
