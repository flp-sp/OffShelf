//! Atalho opcional no desktop do Linux (`.desktop`).
//!
//! O destino é `steam://rungameid/<appid_nao_assinado>`: abrir pelo Steam preserva overlay e
//! contagem de horas e não depende do caminho do executável.
//!
//! A pasta vem de `$XDG_DESKTOP_DIR` (quando exportado) ou de `~/.config/user-dirs.dirs`, que é a
//! fonte que o próprio ambiente usa — nela o diretório costuma ser localizado
//! (`~/Área de trabalho`, `~/Escritorio`, …) e **não** necessariamente `~/Desktop`. O nome do
//! arquivo é derivado do nome exibido, sem sobrescrever nada: colisão vira `Nome (2).desktop`.
//!
//! Nada aqui é essencial: o chamador trata erro como aviso e a entrada na biblioteca continua
//! valendo (ver `01-escopo.md`).

use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::{Error, Result};

/// Limite de caracteres no nome do arquivo, para não estourar `ENAMETOOLONG`.
const MAX_STEM_CHARS: usize = 80;
/// Quantas variações de nome são tentadas antes de desistir.
const MAX_COLLISION_TRIES: u32 = 99;
const USER_DIRS_PATH: &str = ".config/user-dirs.dirs";

/// Programa usado na linha `Exec` para entregar a URI ao Steam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launcher {
    /// `steam "steam://rungameid/…"` — preferido quando o Steam está no `PATH`.
    Steam,
    /// `xdg-open "steam://rungameid/…"` — deixa o handler do esquema resolver.
    XdgOpen,
    /// URI crua: última opção, quando nenhum lançador foi encontrado.
    Uri,
}

impl Launcher {
    pub fn command(self, appid: u32) -> String {
        match self {
            Launcher::Steam => format!("steam \"steam://rungameid/{appid}\""),
            Launcher::XdgOpen => format!("xdg-open \"steam://rungameid/{appid}\""),
            Launcher::Uri => format!("steam://rungameid/{appid}"),
        }
    }
}

/// Dados do sistema que a decisão precisa, separados do ambiente real para permitir testes.
#[derive(Debug, Clone, Default)]
pub struct DesktopEnv {
    pub home: Option<PathBuf>,
    /// `XDG_DESKTOP_DIR` exportado no ambiente (raro, mas tem precedência).
    pub desktop_from_env: Option<PathBuf>,
    /// Conteúdo de `~/.config/user-dirs.dirs`, quando existir.
    pub user_dirs: Option<String>,
    pub has_steam: bool,
    pub has_xdg_open: bool,
}

impl DesktopEnv {
    pub fn from_system() -> Self {
        let home = env::var_os("HOME").map(PathBuf::from);
        let desktop_from_env = env::var_os("XDG_DESKTOP_DIR").map(PathBuf::from);
        let user_dirs = home
            .as_ref()
            .and_then(|home| fs::read_to_string(home.join(USER_DIRS_PATH)).ok());
        Self {
            has_steam: on_path("steam"),
            has_xdg_open: on_path("xdg-open"),
            home,
            desktop_from_env,
            user_dirs,
        }
    }

    pub fn launcher(&self) -> Launcher {
        if self.has_steam {
            Launcher::Steam
        } else if self.has_xdg_open {
            Launcher::XdgOpen
        } else {
            Launcher::Uri
        }
    }
}

/// Atalho criado; `dir` ajuda a explicar o resultado na UI.
#[derive(Debug, Clone)]
pub struct DesktopShortcut {
    pub path: PathBuf,
    pub dir: PathBuf,
    pub launcher: Launcher,
}

/// Cria o `.desktop` com nome livre a partir de `name`.
pub fn create(
    env: &DesktopEnv,
    name: &str,
    appid: u32,
    icon: Option<&Path>,
) -> Result<DesktopShortcut> {
    let dir = desktop_dir(env)?;
    let stem = sanitize_file_name(name);
    let path = unique_path(&dir, &stem)?;
    let launcher = env.launcher();
    write_executable(&path, &entry_contents(name, appid, icon, launcher))?;
    Ok(DesktopShortcut {
        path,
        dir,
        launcher,
    })
}

/// Resolve a pasta do desktop e garante que ela exista.
///
/// Ordem: `XDG_DESKTOP_DIR` do ambiente → `user-dirs.dirs` → `~/Desktop` (se existir) →
/// `~/Área de Trabalho` / `~/Área de trabalho` (se existirem) → `~/Desktop` (criado).
pub fn desktop_dir(env: &DesktopEnv) -> Result<PathBuf> {
    let mut chosen = None;

    if let Some(dir) = env
        .desktop_from_env
        .as_ref()
        .filter(|dir| dir.is_absolute())
    {
        chosen = Some(dir.clone());
    }

    if chosen.is_none() {
        if let (Some(text), Some(home)) = (env.user_dirs.as_deref(), env.home.as_ref()) {
            chosen = parse_user_dirs(text, home);
        }
    }

    if chosen.is_none() {
        let Some(home) = env.home.as_ref() else {
            return Err(Error::DesktopUnknown {
                reason: "HOME não está definido e nenhum XDG_DESKTOP_DIR foi configurado".into(),
            });
        };
        let known = ["Desktop", "Área de Trabalho", "Área de trabalho"];
        chosen = known
            .iter()
            .map(|name| home.join(name))
            .find(|dir| dir.is_dir())
            .or_else(|| Some(home.join("Desktop")));
    }

    let dir = chosen.expect("um diretório é sempre escolhido pelo bloco anterior");
    fs::create_dir_all(&dir).map_err(|source| Error::CreateDir {
        path: dir.clone(),
        source,
    })?;
    Ok(dir)
}

/// Lê `XDG_DESKTOP_DIR` de `user-dirs.dirs`, aceitando `"$HOME/x"` e `"/absoluto"`.
///
/// O formato é o documentado no topo do próprio arquivo; qualquer outra forma é ignorada em vez
/// de adivinhada.
fn parse_user_dirs(text: &str, home: &Path) -> Option<PathBuf> {
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "XDG_DESKTOP_DIR" {
            continue;
        }
        let value = value.trim();
        let value = value.strip_prefix('"').unwrap_or(value);
        let value = value.strip_suffix('"').unwrap_or(value);

        if let Some(rest) = value.strip_prefix("$HOME") {
            let rest = rest.trim_start_matches('/');
            return Some(if rest.is_empty() {
                home.to_path_buf()
            } else {
                home.join(rest)
            });
        }
        if value.starts_with('/') {
            return Some(PathBuf::from(value));
        }
    }
    None
}

/// Nome de arquivo seguro, derivado do nome exibido.
///
/// Separadores de caminho e caracteres de controle viram `-`; espaços e acentos são mantidos
/// porque o sistema de arquivos e o desktop os aceitam.
pub fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || c == '/' || c == '\\' {
                '-'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_end_matches(['.', ' ']);
    let stem: String = cleaned.chars().take(MAX_STEM_CHARS).collect();
    let stem = stem.trim_end_matches(['.', ' ']).to_owned();
    if stem.is_empty() {
        "Jogo".to_owned()
    } else {
        stem
    }
}

/// Primeiro nome livre em `dir`, sem sobrescrever arquivo existente.
fn unique_path(dir: &Path, stem: &str) -> Result<PathBuf> {
    for attempt in 1..=MAX_COLLISION_TRIES {
        let candidate = if attempt == 1 {
            dir.join(format!("{stem}.desktop"))
        } else {
            dir.join(format!("{stem} ({attempt}).desktop"))
        };
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err(Error::Write {
        path: dir.join(format!("{stem}.desktop")),
        source: io::Error::new(
            io::ErrorKind::AlreadyExists,
            "já existem 99 atalhos com esse nome",
        ),
    })
}

/// Conteúdo do `.desktop` (função pura para testes).
pub fn entry_contents(name: &str, appid: u32, icon: Option<&Path>, launcher: Launcher) -> String {
    let mut out = String::new();
    out.push_str("[Desktop Entry]\n");
    out.push_str("Type=Application\n");
    out.push_str("Version=1.0\n");
    out.push_str(&format!("Name={}\n", escape_value(name)));
    out.push_str("Comment=Jogo não-Steam adicionado pelo OffShelf\n");
    out.push_str(&format!("Exec={}\n", launcher.command(appid)));
    if let Some(icon) = icon {
        out.push_str(&format!(
            "Icon={}\n",
            escape_value(&icon.display().to_string())
        ));
    }
    out.push_str("Terminal=false\n");
    out.push_str("Categories=Game;\n");
    out.push_str("StartupNotify=false\n");
    out
}

/// Escapa uma string do arquivo `.desktop` (spec Desktop Entry: `\s`, `\n`, `\t`, `\r`, `\\`).
fn escape_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// Escreve via `.tmp` + `rename`, com bit de execução (o desktop exige para confiar no arquivo).
fn write_executable(path: &Path, contents: &str) -> Result<()> {
    let tmp = path.with_extension("desktop.tmp");
    let write = || -> io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        set_executable(&tmp)?;
        fs::rename(&tmp, path)
    };
    write().map_err(|source| {
        let _ = fs::remove_file(&tmp);
        Error::Write {
            path: path.to_path_buf(),
            source,
        }
    })
}

#[cfg(unix)]
fn set_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Executável encontrado no `PATH` (sem `which`, para não depender de processo externo).
fn on_path(binary: &str) -> bool {
    let Some(path) = env::var_os("PATH") else {
        return false;
    };
    env::split_paths(&path).any(|dir| {
        let candidate = dir.join(binary);
        candidate.is_file()
    })
}

/// Ícone que pode ser apontado no `.desktop`: só arquivos de imagem.
///
/// O campo `icon` do atalho pode apontar para o próprio executável; nesse caso o `.desktop` fica
/// sem `Icon=` em vez de apontar para um binário.
pub fn usable_icon(path: &str) -> Option<&Path> {
    let path = Path::new(path);
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(str::to_ascii_lowercase)?;
    matches!(
        extension.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "ico" | "svg"
    )
    .then_some(path)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    const USER_DIRS: &str = r#"# escrito por xdg-user-dirs-update
XDG_DESKTOP_DIR="$HOME/Área de trabalho"
XDG_DOWNLOAD_DIR="$HOME/Downloads"
"#;

    fn env_with_temp() -> (tempfile::TempDir, DesktopEnv) {
        let temp = tempfile::tempdir().unwrap();
        let env = DesktopEnv {
            home: Some(temp.path().to_path_buf()),
            desktop_from_env: None,
            user_dirs: Some(USER_DIRS.to_owned()),
            has_steam: true,
            has_xdg_open: true,
        };
        (temp, env)
    }

    #[test]
    fn user_dirs_localizado_tem_precedencia_sobre_desktop() {
        let (temp, env) = env_with_temp();
        fs::create_dir_all(temp.path().join("Desktop")).unwrap();

        let dir = desktop_dir(&env).unwrap();
        assert_eq!(dir, temp.path().join("Área de trabalho"));
        assert!(dir.is_dir(), "a pasta é criada quando não existe");
    }

    #[test]
    fn variavel_de_ambiente_vence_o_arquivo() {
        let (temp, mut env) = env_with_temp();
        env.desktop_from_env = Some(temp.path().join("Meu Desktop"));

        assert_eq!(desktop_dir(&env).unwrap(), temp.path().join("Meu Desktop"));
    }

    #[test]
    fn sem_configuracao_usa_desktop_ou_nome_localizado_existente() {
        let (temp, mut env) = env_with_temp();
        env.user_dirs = None;

        // Nada existe: cria ~/Desktop.
        assert_eq!(desktop_dir(&env).unwrap(), temp.path().join("Desktop"));

        // Com "Área de trabalho" existente, ela vence.
        let (temp2, mut env2) = env_with_temp();
        env2.user_dirs = None;
        fs::create_dir_all(temp2.path().join("Área de trabalho")).unwrap();
        assert_eq!(
            desktop_dir(&env2).unwrap(),
            temp2.path().join("Área de trabalho")
        );
    }

    #[test]
    fn sem_home_e_sem_configuracao_vira_erro_acionavel() {
        let env = DesktopEnv::default();
        let error = desktop_dir(&env).unwrap_err().to_string();
        assert!(error.contains("Área de Trabalho"), "erro: {error}");
        assert!(error.contains("HOME"), "erro: {error}");
    }

    #[test]
    fn user_dirs_aceita_caminho_absoluto_e_ignora_outras_chaves() {
        let text = "XDG_DOWNLOAD_DIR=\"$HOME/Downloads\"\nXDG_DESKTOP_DIR=\"/mnt/desk\"\n";
        assert_eq!(
            parse_user_dirs(text, Path::new("/home/x")),
            Some(PathBuf::from("/mnt/desk"))
        );
        assert_eq!(
            parse_user_dirs("XDG_DESKTOP_DIR=\"$HOME\"\n", Path::new("/home/x")),
            Some(PathBuf::from("/home/x"))
        );
        assert_eq!(
            parse_user_dirs("XDG_DESKTOP_DIR=relativo\n", Path::new("/h")),
            None
        );
        assert_eq!(
            parse_user_dirs("# XDG_DESKTOP_DIR=\"/x\"\n", Path::new("/h")),
            None
        );
    }

    #[test]
    fn exec_usa_steam_quando_disponivel_e_cai_para_alternativas() {
        assert_eq!(
            Launcher::Steam.command(42),
            "steam \"steam://rungameid/42\""
        );
        assert_eq!(
            Launcher::XdgOpen.command(42),
            "xdg-open \"steam://rungameid/42\""
        );
        assert_eq!(Launcher::Uri.command(42), "steam://rungameid/42");

        let mut env = DesktopEnv {
            has_steam: false,
            has_xdg_open: true,
            ..DesktopEnv::default()
        };
        assert_eq!(env.launcher(), Launcher::XdgOpen);
        env.has_xdg_open = false;
        assert_eq!(env.launcher(), Launcher::Uri);
    }

    #[test]
    fn nome_do_arquivo_e_seguro_e_preserva_acentos() {
        assert_eq!(sanitize_file_name("007 First Light"), "007 First Light");
        assert_eq!(sanitize_file_name("Ação/Jogo"), "Ação-Jogo");
        assert_eq!(sanitize_file_name("  "), "Jogo");
        assert_eq!(sanitize_file_name("nome."), "nome");
        assert_eq!(sanitize_file_name("a\nb"), "a-b");

        let long = "x".repeat(200);
        assert_eq!(sanitize_file_name(&long).chars().count(), MAX_STEM_CHARS);
    }

    #[test]
    fn conteudo_tem_os_campos_obrigatorios_e_escapa_valores() {
        let content = entry_contents("Jogo \"X\"", 123, None, Launcher::Steam);
        assert!(content.starts_with("[Desktop Entry]\n"));
        assert!(content.contains("Type=Application\n"));
        assert!(content.contains("Name=Jogo \"X\"\n"));
        assert!(content.contains("Exec=steam \"steam://rungameid/123\"\n"));
        assert!(content.contains("Terminal=false\n"));
        assert!(!content.contains("Icon="), "sem ícone não inventa linha");
        assert!(content.ends_with('\n'));

        assert_eq!(escape_value("a\\b"), "a\\\\b");
        assert_eq!(escape_value("a\tb"), "a\\tb");
    }

    #[test]
    fn icone_so_entra_quando_e_imagem() {
        let icon = Path::new("/steam/grid/3937701392_icon.jpg");
        assert!(
            entry_contents("Jogo", 1, Some(icon), Launcher::Steam)
                .contains("Icon=/steam/grid/3937701392_icon.jpg\n")
        );

        assert_eq!(usable_icon("/steam/grid/3937701392_icon.jpg"), Some(icon));
        assert_eq!(usable_icon("/jogos/jogo.exe"), None);
        assert_eq!(usable_icon("/sem/extensao"), None);
    }

    #[test]
    fn colisao_gera_sufixo_e_nunca_sobrescreve() {
        let (_temp, env) = env_with_temp();
        let first = create(&env, "Meu Jogo", 10, None).unwrap();
        let original = fs::read_to_string(&first.path).unwrap();

        let second = create(&env, "Meu Jogo", 10, None).unwrap();
        assert_eq!(
            second.path.file_name().unwrap().to_str().unwrap(),
            "Meu Jogo (2).desktop"
        );
        assert_eq!(
            fs::read_to_string(&first.path).unwrap(),
            original,
            "o primeiro arquivo não é tocado"
        );

        let third = create(&env, "Meu Jogo", 10, None).unwrap();
        assert!(
            third
                .path
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .ends_with("(3).desktop")
        );
    }

    #[test]
    fn arquivo_e_gravado_como_executavel_e_sem_temporario() {
        let (_temp, env) = env_with_temp();
        let created = create(&env, "Jogo", 77, None).unwrap();
        assert!(created.path.is_file());
        assert_eq!(created.launcher, Launcher::Steam);

        let unix_mode = {
            use std::os::unix::fs::PermissionsExt;
            fs::metadata(&created.path).unwrap().permissions().mode() & 0o777
        };
        assert_eq!(unix_mode, 0o755);

        let leftovers: Vec<_> = fs::read_dir(&created.dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temporários: {leftovers:?}");
    }

    #[test]
    fn entrada_passa_no_desktop_file_validate_quando_disponivel() {
        let (_temp, env) = env_with_temp();
        let created = create(&env, "Jogo de Teste", 4_000_000_000, None).unwrap();

        match Command::new("desktop-file-validate")
            .arg(&created.path)
            .output()
        {
            Ok(output) => assert!(
                output.status.success(),
                "desktop-file-validate reprovou:\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                fs::read_to_string(&created.path).unwrap()
            ),
            Err(error) => {
                eprintln!("desktop-file-validate indisponível, teste não aplicado: {error}")
            }
        }
    }
}
