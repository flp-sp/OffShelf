//! Operação de adicionar/atualizar um atalho no `shortcuts.vdf`.
//!
//! Toda gravação passa por: backup do arquivo atual, serialização para um `.tmp` no mesmo
//! diretório, `rename()` atômico, releitura e validação. Se a validação falhar, o backup é
//! restaurado antes de devolver o erro — o usuário nunca fica com um arquivo pela metade.
//!
//! Nada aqui abre o Steam nem depende da UI: o `add-shortcut` do CLI e, na Etapa 4, o comando
//! Tauri chamam esta mesma função.

use std::{
    fs,
    io::Write as _,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    Error, Result, appid,
    paths::{SteamInstall, SteamUser},
    shortcut::{self, Shortcut},
    vdf::{self, Object, Value},
};

/// O que aconteceu com a entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Não havia atalho com o mesmo executável; a entrada foi criada.
    Created,
    /// Já existia atalho com o mesmo executável; a entrada foi atualizada.
    Updated,
}

impl Action {
    pub fn as_str(self) -> &'static str {
        match self {
            Action::Created => "criado",
            Action::Updated => "atualizado",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AddOutcome {
    pub action: Action,
    /// Entrada como ficou no arquivo (appid final, nome atualizado).
    pub shortcut: Shortcut,
    /// Cópia criada antes da escrita; `None` quando ainda não existia `shortcuts.vdf`.
    pub backup: Option<PathBuf>,
    /// Aviso apenas: o Steam aceita a gravação, mas precisa ser reiniciado para reler.
    pub steam_running: bool,
}

/// Cria ou atualiza o atalho do executável informado.
///
/// A deduplicação é pelo caminho normalizado de `Exe` (symlinks resolvidos quando possível). Ao
/// atualizar, o `appid` existente é preservado — é ele que liga o atalho às artes já baixadas.
/// Um `appid` zerado na entrada recebida é substituído pelo appid gerado pelo OffShelf.
pub fn add_or_update(
    install: &SteamInstall,
    user: &SteamUser,
    shortcut: Shortcut,
) -> Result<AddOutcome> {
    add_or_update_with(install, user, shortcut, validate_written)
}

fn add_or_update_with<F>(
    install: &SteamInstall,
    user: &SteamUser,
    shortcut: Shortcut,
    validate: F,
) -> Result<AddOutcome>
where
    F: Fn(&[u8], &Shortcut) -> Result<()>,
{
    let path = install.shortcuts_path(user);
    let original = read_optional(&path)?;
    let mut entries = match original.as_deref() {
        Some(bytes) => shortcut::parse_shortcuts(bytes)?,
        None => Vec::new(),
    };

    let mut incoming = shortcut;
    incoming.exe = shortcut::quote_exe(&incoming.exe);
    let key = exe_key(&incoming.exe);

    let (action, final_shortcut) = match entries.iter().position(|entry| exe_key(&entry.exe) == key)
    {
        Some(index) => {
            merge(&mut entries[index], incoming);
            (Action::Updated, entries[index].clone())
        }
        None => {
            if incoming.start_dir.is_empty() {
                incoming.start_dir = default_start_dir(&incoming.exe);
            }
            if incoming.appid == 0 {
                incoming.appid = appid::generate(&incoming.exe, &incoming.app_name) as i32;
            }
            entries.push(incoming);
            (
                Action::Created,
                entries.last().expect("acabou de inserir").clone(),
            )
        }
    };

    let tree = tree_from(&entries);
    let bytes = vdf::binary::to_bytes(&tree);

    let backup = match &original {
        Some(current) => Some(write_backup(&path, current)?),
        None => None,
    };

    ensure_parent_dir(&path)?;
    let temporary = temporary_path(&path);
    let permissions_from = original.as_ref().map(|_| path.as_path());
    let write_result = write_atomic(&path, &temporary, &bytes, permissions_from);
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }

    let written = fs::read(&path).map_err(|source| Error::Read {
        path: path.clone(),
        source,
    })?;
    if let Err(validation_error) = validate(&written, &final_shortcut) {
        let reason = validation_error.to_string();
        return match restore(&path, original.as_deref()) {
            Ok(()) => Err(Error::ValidationRolledBack { path, reason }),
            Err(error) => Err(Error::ValidationRestoreFailed {
                path,
                backup: backup.unwrap_or_default(),
                reason,
                restore: error.to_string(),
            }),
        };
    }

    Ok(AddOutcome {
        action,
        shortcut: final_shortcut,
        backup,
        steam_running: steam_running(),
    })
}

/// Junta a entrada recebida na existente, sem apagar o que o usuário configurou.
///
/// Sempre atualiza nome e opções de lançamento. Campos de configuração só são preenchidos quando
/// vêm preenchidos: um `add-shortcut` sem ícone não pode apagar um ícone já aplicado.
fn merge(existing: &mut Shortcut, incoming: Shortcut) {
    existing.app_name = incoming.app_name;
    existing.launch_options = incoming.launch_options;
    if !incoming.start_dir.is_empty() {
        existing.start_dir = incoming.start_dir;
    }
    if !incoming.icon.is_empty() {
        existing.icon = incoming.icon;
    }
    if !incoming.flatpak_app_id.is_empty() {
        existing.flatpak_app_id = incoming.flatpak_app_id;
    }
    if !incoming.sort_as.is_empty() {
        existing.sort_as = incoming.sort_as;
    }
    // Chaves desconhecidas existentes nunca são descartadas; as recebidas são acrescentadas.
    for (key, value) in incoming.extra {
        existing.extra.insert(key, value);
    }
}

/// Monta a árvore `shortcuts` com as chaves sequenciais que o Steam usa (`"0"`, `"1"`, …).
fn tree_from(entries: &[Shortcut]) -> Value {
    let mut shortcuts = Object::new();
    for (index, entry) in entries.iter().enumerate() {
        shortcuts.insert(index.to_string(), Value::Object(entry.to_object()));
    }
    let mut root = Object::new();
    root.insert("shortcuts".into(), Value::Object(shortcuts));
    Value::Object(root)
}

/// Confere que o arquivo gravado parseia e contém a entrada com o appid esperado.
fn validate_written(bytes: &[u8], expected: &Shortcut) -> Result<()> {
    let parsed = shortcut::parse_shortcuts(bytes)?;
    let key = exe_key(&expected.exe);
    let found = parsed
        .iter()
        .any(|entry| entry.appid == expected.appid && exe_key(&entry.exe) == key);
    if found {
        Ok(())
    } else {
        Err(Error::shortcut(
            "a entrada esperada não foi encontrada após a gravação",
        ))
    }
}

/// Diretório de lançamento padrão de um atalho novo.
///
/// A UI do Steam preenche `StartDir` com a pasta do executável (com separador final); seguir o
/// mesmo padrão evita entradas com `StartDir` vazio, que o cliente pode descartar. Só é usado ao
/// criar: numa atualização, um `StartDir` vazio no pedido não apaga o que o usuário configurou.
fn default_start_dir(exe_raw: &str) -> String {
    let exe = appid::strip_quotes(exe_raw);
    match exe.rfind(['/', '\\']) {
        Some(index) => exe[..=index].to_owned(),
        None => String::new(),
    }
}

/// Procura, sem escrever nada, o atalho cujo `Exe` corresponde ao caminho informado.
///
/// Serve para preservar um `icon` custom antes de atualizar a entrada: `add_or_update` só troca o
/// ícone quando o pedido traz um não vazio, então quem chama precisa saber o que já estava lá.
pub fn find_by_exe(
    install: &SteamInstall,
    user: &SteamUser,
    exe: &str,
) -> Result<Option<Shortcut>> {
    let path = install.shortcuts_path(user);
    let Some(bytes) = read_optional(&path)? else {
        return Ok(None);
    };
    let key = exe_key(exe);
    Ok(shortcut::parse_shortcuts(&bytes)?
        .into_iter()
        .find(|entry| exe_key(&entry.exe) == key))
}

/// Chave de deduplicação: caminho absoluto, sem aspas, symlinks resolvidos quando o arquivo
/// existe, separadores normalizados e caixa baixa no Windows.
pub fn exe_key(exe_raw: &str) -> String {
    let text = appid::strip_quotes(exe_raw).trim().replace('\\', "/");
    let raw = Path::new(&text);
    let absolute = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        std::path::absolute(raw).unwrap_or_else(|_| raw.to_path_buf())
    };
    let resolved = crate::paths::strip_verbatim(fs::canonicalize(&absolute).unwrap_or(absolute));
    let mut key = resolved.to_string_lossy().replace('\\', "/");
    while key.len() > 1 && key.ends_with('/') {
        key.pop();
    }
    if cfg!(windows) {
        key = key.to_lowercase();
    }
    key
}

fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Read {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Cria `shortcuts.vdf.bak-YYYYMMDD-HHMMSS` (UTC) ao lado do original, sem sobrescrever backup
/// anterior: se o nome já existir, acrescenta `-1`, `-2`, …
fn write_backup(path: &Path, bytes: &[u8]) -> Result<PathBuf> {
    let base = format!(
        "{}.bak-{}",
        file_name(path),
        timestamp_compact(SystemTime::now())
    );
    let mut candidate = path.with_file_name(&base);
    let mut counter = 0u32;
    while candidate.exists() {
        counter += 1;
        candidate = path.with_file_name(format!("{base}-{counter}"));
    }
    write_file(&candidate, bytes)?;
    Ok(candidate)
}

fn ensure_parent_dir(path: &Path) -> Result<()> {
    let Some(parent) = path.parent() else {
        return Ok(());
    };
    if parent.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(parent).map_err(|source| Error::Write {
        path: parent.to_path_buf(),
        source,
    })
}

fn temporary_path(path: &Path) -> PathBuf {
    path.with_file_name(format!("{}.tmp", file_name(path)))
}

/// Grava em `temporary` e só então renomeia sobre `path`.
///
/// `original` existe apenas para copiar as permissões do arquivo anterior (o `shortcuts.vdf` real
/// vem com modo de execução, e não queremos alterá-lo).
fn write_atomic(
    path: &Path,
    temporary: &Path,
    bytes: &[u8],
    original: Option<&Path>,
) -> Result<()> {
    write_file(temporary, bytes)?;

    #[cfg(unix)]
    if let Some(original) = original {
        if let Ok(metadata) = fs::metadata(original) {
            let _ = fs::set_permissions(temporary, metadata.permissions());
        }
    }
    #[cfg(not(unix))]
    let _ = original;

    fs::rename(temporary, path).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut file = fs::File::create(path).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })?;
    file.write_all(bytes).map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })?;
    file.sync_all().map_err(|source| Error::Write {
        path: path.to_path_buf(),
        source,
    })
}

/// Desfaz a gravação: devolve os bytes originais ou remove o arquivo que não existia antes.
///
/// O backup em disco é mantido de propósito, como rastro do que aconteceu.
fn restore(path: &Path, original: Option<&[u8]>) -> Result<()> {
    match original {
        Some(bytes) => write_file(path, bytes),
        None => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(source) => Err(Error::Write {
                path: path.to_path_buf(),
                source,
            }),
        },
    }
}

/// `YYYYMMDD-HHMMSS` em UTC, usado no nome do backup.
fn timestamp_compact(time: SystemTime) -> String {
    let seconds = time
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default();
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        rest / 3_600,
        (rest % 3_600) / 60,
        rest % 60
    )
}

/// Data civil (prolepse gregoriana) a partir de dias desde 1970-01-01.
///
/// Algoritmo de Howard Hinnant (`civil_from_days`), sem dependência de crate de data.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_prime + 2) / 5 + 1) as u32;
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Detecta um cliente Steam em execução **apenas para avisar**; nunca bloqueia a gravação.
#[cfg(target_os = "linux")]
pub fn steam_running() -> bool {
    let Ok(entries) = fs::read_dir("/proc") else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name.to_str() else {
            continue;
        };
        if !pid.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let Ok(comm) = fs::read_to_string(entry.path().join("comm")) else {
            continue;
        };
        if matches!(comm.trim_end(), "steam" | "steamwebhelper" | "steam.sh") {
            return true;
        }
    }
    false
}

#[cfg(windows)]
pub fn steam_running() -> bool {
    use std::process::{Command, Stdio};

    let Ok(output) = Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq steam.exe", "/NH"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return false;
    };
    String::from_utf8_lossy(&output.stdout)
        .to_ascii_lowercase()
        .contains("steam.exe")
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn steam_running() -> bool {
    false
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "shortcuts.vdf".to_string())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::paths::{SteamInstall, SteamUser};

    const LOGINUSERS: &str = r#""users"
{
	"76561198000000001"
	{
		"AccountName"		"teste"
		"PersonaName"		"Teste"
		"AutoLogin"		"1"
		"timestamp"		"1796640655"
	}
}
"#;

    fn setup() -> (tempfile::TempDir, SteamInstall, SteamUser) {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir_all(temp.path().join("config")).unwrap();
        fs::write(temp.path().join("config/loginusers.vdf"), LOGINUSERS).unwrap();
        let account = temp.path().join("userdata/39734273");
        fs::create_dir_all(account.join("config")).unwrap();

        let install = SteamInstall::from_root(temp.path()).unwrap();
        let user = SteamUser {
            steam_id: "76561198000000001".into(),
            account_name: "teste".into(),
            persona_name: "Teste".into(),
            auto_login: true,
            timestamp: 0,
            directory: Some(account),
        };
        (temp, install, user)
    }

    fn shortcut(name: &str, exe: &str) -> Shortcut {
        Shortcut::new(name, exe)
    }

    #[test]
    fn cria_atalho_quando_arquivo_nao_existe() {
        let (_temp, install, user) = setup();
        let path = install.shortcuts_path(&user);
        assert!(!path.exists());

        let outcome = add_or_update(&install, &user, shortcut("Jogo", "/jogos/jogo.exe")).unwrap();

        assert_eq!(outcome.action, Action::Created);
        assert!(outcome.backup.is_none(), "não havia arquivo para copiar");
        assert!(outcome.shortcut.appid < 0);
        assert_eq!(
            outcome.shortcut.appid as u32,
            appid::generate("/jogos/jogo.exe", "Jogo")
        );

        let parsed = shortcut::parse_shortcuts(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].app_name, "Jogo");
        assert_eq!(parsed[0].exe, "\"/jogos/jogo.exe\"");
        assert_eq!(
            parsed[0].start_dir, "/jogos/",
            "atalho novo segue o padrão da UI do Steam"
        );
    }

    #[test]
    fn diretorio_padrao_e_a_pasta_do_executavel() {
        assert_eq!(default_start_dir("\"/jogos/sub/Jogo.exe\""), "/jogos/sub/");
        assert_eq!(default_start_dir(r"C:\Games\Jogo.exe"), r"C:\Games\");
        assert_eq!(default_start_dir("Jogo.exe"), "");
    }

    #[test]
    fn adicionar_duas_vezes_mantem_uma_entrada_e_o_appid() {
        let (_temp, install, user) = setup();
        let first = add_or_update(&install, &user, shortcut("Jogo", "/jogos/jogo.exe")).unwrap();
        let second = add_or_update(
            &install,
            &user,
            shortcut("Jogo (renomeado)", "/jogos/jogo.exe"),
        )
        .unwrap();

        assert_eq!(second.action, Action::Updated);
        assert_eq!(second.shortcut.appid, first.shortcut.appid);

        let parsed =
            shortcut::parse_shortcuts(&fs::read(install.shortcuts_path(&user)).unwrap()).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].app_name, "Jogo (renomeado)");
        assert_eq!(parsed[0].appid, first.shortcut.appid);
    }

    #[test]
    fn atualizacao_preserva_appid_customizado_e_configuracao() {
        let (_temp, install, user) = setup();
        let path = install.shortcuts_path(&user);

        let mut existing = shortcut("Jogo", "/jogos/jogo.exe");
        existing.appid = -1_196_506_412;
        existing.icon = "/home/user/icone.png".into();
        existing.start_dir = "/jogos/".into();
        fs::write(
            &path,
            vdf::binary::to_bytes(&tree_from(&[existing.clone()])),
        )
        .unwrap();

        let outcome =
            add_or_update(&install, &user, shortcut("Outro nome", "/jogos/jogo.exe")).unwrap();

        assert_eq!(outcome.action, Action::Updated);
        assert_eq!(outcome.shortcut.appid, -1_196_506_412);
        assert_eq!(outcome.shortcut.icon, "/home/user/icone.png");
        assert_eq!(outcome.shortcut.start_dir, "/jogos/");
        assert_eq!(outcome.shortcut.app_name, "Outro nome");
    }

    #[test]
    fn find_by_exe_encontra_sem_escrever_e_tolera_aspas() {
        let (_temp, install, user) = setup();
        assert!(
            find_by_exe(&install, &user, "/jogos/jogo.exe")
                .unwrap()
                .is_none()
        );

        let path = install.shortcuts_path(&user);
        let mut existing = shortcut("Jogo", "/jogos/jogo.exe");
        existing.appid = -123;
        existing.icon = "/home/user/custom.png".into();
        fs::write(&path, vdf::binary::to_bytes(&tree_from(&[existing]))).unwrap();
        let before = fs::read(&path).unwrap();

        let found = find_by_exe(&install, &user, "\"/jogos/jogo.exe\"")
            .unwrap()
            .expect("entrada encontrada");
        assert_eq!(found.appid, -123);
        assert_eq!(found.icon, "/home/user/custom.png");
        assert!(
            find_by_exe(&install, &user, "/jogos/outro.exe")
                .unwrap()
                .is_none()
        );
        assert_eq!(fs::read(&path).unwrap(), before, "consulta não escreve");
    }

    #[test]
    fn atualizacao_preserva_campos_desconhecidos() {
        let (_temp, install, user) = setup();
        let path = install.shortcuts_path(&user);

        let mut existing = shortcut("Jogo", "/jogos/jogo.exe");
        existing.appid = -77;
        existing
            .extra
            .insert("CampoFuturo".into(), Value::String("original".into()));
        fs::write(&path, vdf::binary::to_bytes(&tree_from(&[existing]))).unwrap();

        add_or_update(&install, &user, shortcut("Jogo", "/jogos/jogo.exe")).unwrap();

        let parsed = shortcut::parse_shortcuts(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            parsed[0].extra.get("CampoFuturo").and_then(Value::as_str),
            Some("original"),
            "campo desconhecido do cliente não pode sumir na atualização"
        );
    }

    #[test]
    fn preserva_atalhos_existentes_e_adiciona_no_fim() {
        let (_temp, install, user) = setup();
        let path = install.shortcuts_path(&user);

        let mut primeiro = shortcut("Primeiro", "/jogos/primeiro.exe");
        primeiro.appid = -11;
        let mut segundo = shortcut("Segundo", "/jogos/segundo.exe");
        segundo.appid = -22;
        fs::write(
            &path,
            vdf::binary::to_bytes(&tree_from(&[primeiro.clone(), segundo.clone()])),
        )
        .unwrap();

        add_or_update(&install, &user, shortcut("Terceiro", "/jogos/terceiro.exe")).unwrap();

        let parsed = shortcut::parse_shortcuts(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[0], primeiro);
        assert_eq!(parsed[1], segundo);
        assert_eq!(parsed[2].app_name, "Terceiro");
    }

    #[test]
    fn cria_backup_com_os_bytes_originais() {
        let (_temp, install, user) = setup();
        let path = install.shortcuts_path(&user);
        let original =
            vdf::binary::to_bytes(&tree_from(&[shortcut("Antigo", "/jogos/antigo.exe")]));
        fs::write(&path, &original).unwrap();

        let outcome = add_or_update(&install, &user, shortcut("Novo", "/jogos/novo.exe")).unwrap();

        let backup = outcome.backup.expect("backup criado");
        let name = backup.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("shortcuts.vdf.bak-"), "nome: {name}");
        assert_eq!(fs::read(&backup).unwrap(), original);
        assert_ne!(fs::read(&path).unwrap(), original);
    }

    #[test]
    fn falha_de_validacao_restaura_o_original() {
        let (_temp, install, user) = setup();
        let path = install.shortcuts_path(&user);
        let original =
            vdf::binary::to_bytes(&tree_from(&[shortcut("Antigo", "/jogos/antigo.exe")]));
        fs::write(&path, &original).unwrap();

        let error = add_or_update_with(
            &install,
            &user,
            shortcut("Novo", "/jogos/novo.exe"),
            |_, _| Err(Error::vdf("falha injetada")),
        )
        .unwrap_err();

        assert!(matches!(error, Error::ValidationRolledBack { .. }));
        assert!(error.to_string().contains("backup"));
        assert_eq!(fs::read(&path).unwrap(), original, "original restaurado");
        assert!(!temporary_path(&path).exists(), ".tmp não pode sobrar");
    }

    #[test]
    fn falha_de_validacao_remove_arquivo_que_nao_existia() {
        let (_temp, install, user) = setup();
        let path = install.shortcuts_path(&user);

        let error = add_or_update_with(
            &install,
            &user,
            shortcut("Novo", "/jogos/novo.exe"),
            |_, _| Err(Error::vdf("falha injetada")),
        )
        .unwrap_err();

        assert!(matches!(error, Error::ValidationRolledBack { .. }));
        assert!(!path.exists(), "nada pode ficar para trás");
    }

    #[cfg(unix)]
    #[test]
    fn preserva_as_permissoes_do_arquivo_original() {
        use std::os::unix::fs::PermissionsExt;

        let (_temp, install, user) = setup();
        let path = install.shortcuts_path(&user);
        fs::write(
            &path,
            vdf::binary::to_bytes(&tree_from(&[shortcut("Antigo", "/jogos/antigo.exe")])),
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();

        add_or_update(&install, &user, shortcut("Novo", "/jogos/novo.exe")).unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o750);
    }

    #[cfg(unix)]
    #[test]
    fn deduplica_symlink_do_mesmo_executavel() {
        use std::os::unix::fs::symlink;

        let (temp, install, user) = setup();
        let real = temp.path().join("jogo.exe");
        fs::write(&real, b"binario").unwrap();
        let link = temp.path().join("atalho-para-jogo.exe");
        symlink(&real, &link).unwrap();

        add_or_update(&install, &user, shortcut("Jogo", real.to_str().unwrap())).unwrap();
        let outcome =
            add_or_update(&install, &user, shortcut("Jogo", link.to_str().unwrap())).unwrap();

        assert_eq!(outcome.action, Action::Updated);
        let parsed =
            shortcut::parse_shortcuts(&fs::read(install.shortcuts_path(&user)).unwrap()).unwrap();
        assert_eq!(parsed.len(), 1, "symlink e alvo são o mesmo executável");
    }

    #[test]
    fn timestamp_compact_em_utc() {
        let epoch = UNIX_EPOCH + std::time::Duration::from_secs(1_796_630_400);
        assert_eq!(timestamp_compact(epoch), "20261207-080000");
        assert_eq!(timestamp_compact(UNIX_EPOCH), "19700101-000000");
    }

    #[cfg(not(windows))]
    #[test]
    fn normaliza_chave_do_executavel() {
        assert_eq!(exe_key("\"/jogos/Jogo.exe\""), "/jogos/Jogo.exe");
        assert_eq!(exe_key("  /jogos/Jogo.exe/  "), "/jogos/Jogo.exe");
        assert_eq!(exe_key("/jogos//Jogo.exe"), "/jogos//Jogo.exe");
        assert_eq!(
            exe_key(r"\\servidor\jogos\Jogo.exe"),
            "//servidor/jogos/Jogo.exe"
        );
    }

    #[cfg(windows)]
    #[test]
    fn normaliza_chave_do_executavel_no_windows() {
        assert_eq!(exe_key(r#""C:\Jogos\Jogo.exe""#), "c:/jogos/jogo.exe");
        assert_eq!(exe_key("C:/Jogos/Jogo.exe/"), "c:/jogos/jogo.exe");
        assert_eq!(
            exe_key(r"\\Servidor\Jogos\Jogo.exe"),
            "//servidor/jogos/jogo.exe"
        );
        assert_eq!(
            exe_key(r"C:\Jogos\Jogo.exe"),
            exe_key(r"c:\jogos\jogo.exe"),
            "a chave é case-insensitive no Windows"
        );
    }

    #[cfg(unix)]
    #[test]
    fn chave_de_caminho_relativo_fica_absoluta() {
        let key = exe_key("jogos/Jogo.exe");
        assert!(key.starts_with('/'), "chave: {key}");
        assert!(key.ends_with("/jogos/Jogo.exe"), "chave: {key}");
    }
}
