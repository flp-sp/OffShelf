//! `offshelf` — ferramenta de linha de comando.
//!
//! `dump` inspeciona uma instalação real do Steam sem gravar nada; `add-shortcut` cria ou
//! atualiza uma entrada em `shortcuts.vdf` (a mesma função usada pela UI na Etapa 4).

use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Parser, Subcommand};
use offshelf_core::{
    Error, Value, appid,
    assets::{self, AssetOutcome, AssetStatus},
    grid::{self, GridEntry},
    http::UreqTransport,
    library,
    paths::{self, SteamInstall, SteamUser},
    shortcut::Shortcut,
    steam_api::SteamApi,
    vdf,
};

#[derive(Debug, Parser)]
#[command(name = "offshelf", version, about = "Ferramentas do OffShelf")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Mostra a instalação encontrada, o usuário ativo, os atalhos e a pasta grid.
    Dump {
        /// Usa este diretório do Steam em vez de detectar automaticamente.
        #[arg(long)]
        steam: Option<PathBuf>,

        /// Mostra todos os campos de cada atalho, não só os relevantes.
        #[arg(long)]
        all_fields: bool,
    },

    /// Adiciona (ou atualiza) um jogo não-Steam na biblioteca do Steam.
    AddShortcut {
        /// Nome que aparece na biblioteca do Steam.
        #[arg(long)]
        name: String,

        /// Caminho do executável; aceita com ou sem aspas.
        #[arg(long)]
        exe: String,

        /// Diretório de trabalho ao lançar (opcional).
        #[arg(long)]
        start_dir: Option<String>,

        /// Argumentos de linha de comando do jogo (opcional).
        #[arg(long)]
        launch_options: Option<String>,

        /// AppID do jogo na loja Steam, usado como origem das artes (opcional).
        ///
        /// Sem ele, `--with-assets` tenta resolver pelo nome via `storesearch`.
        #[arg(long)]
        steam_appid: Option<u32>,

        /// Baixa e grava as artes oficiais em `config/grid/`.
        #[arg(long)]
        with_assets: bool,

        /// Substitui artes que já existem (por padrão elas são preservadas).
        #[arg(long)]
        overwrite_assets: bool,

        /// Usa este diretório do Steam em vez de detectar automaticamente.
        #[arg(long)]
        steam: Option<PathBuf>,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("erro: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> offshelf_core::Result<()> {
    match cli.command {
        Command::Dump { steam, all_fields } => dump(steam, all_fields),
        Command::AddShortcut {
            name,
            exe,
            start_dir,
            launch_options,
            steam_appid,
            with_assets,
            overwrite_assets,
            steam,
        } => add_shortcut(AddShortcutArgs {
            name,
            exe,
            start_dir,
            launch_options,
            steam_appid,
            with_assets,
            overwrite_assets,
            steam,
        }),
    }
}

struct AddShortcutArgs {
    name: String,
    exe: String,
    start_dir: Option<String>,
    launch_options: Option<String>,
    steam_appid: Option<u32>,
    with_assets: bool,
    overwrite_assets: bool,
    steam: Option<PathBuf>,
}

fn add_shortcut(args: AddShortcutArgs) -> offshelf_core::Result<()> {
    if args.name.trim().is_empty() {
        return Err(Error::InvalidShortcut {
            message: "o nome não pode ser vazio".into(),
        });
    }
    if appid::strip_quotes(&args.exe).trim().is_empty() {
        return Err(Error::InvalidShortcut {
            message: "o caminho do executável não pode ser vazio".into(),
        });
    }

    let install = match args.steam {
        Some(root) => SteamInstall::from_root(root)?,
        None => paths::detect()?,
    };
    let user = install.active_user()?;

    let mut shortcut = Shortcut::new(&args.name, &args.exe).with_generated_appid();
    if let Some(start_dir) = &args.start_dir {
        shortcut.start_dir = appid::strip_quotes(start_dir).to_owned();
    }
    if let Some(launch_options) = &args.launch_options {
        shortcut.launch_options = launch_options.clone();
    }

    let outcome = library::add_or_update(&install, &user, shortcut)?;
    let entry = &outcome.shortcut;
    let path = install.shortcuts_path(&user);

    section("atalho");
    println!("ação       {}", outcome.action.as_str());
    println!("nome       {}", entry.app_name);
    println!("executável {}", entry.exe_path());
    println!("appid      {}  (u32 {})", entry.appid, entry.appid_u32());
    println!("arquivo    {}", path.display());
    match &outcome.backup {
        Some(backup) => println!("backup     {}", backup.display()),
        None => println!("backup     (não havia shortcuts.vdf; nenhum backup necessário)"),
    }

    let grid_dir = install.grid_dir(&user);
    section("artes");
    println!("diretório  {}", grid_dir.display());

    if args.with_assets {
        download_assets(
            &grid_dir,
            entry.appid_u32(),
            &args.name,
            args.steam_appid,
            args.overwrite_assets,
        );
    } else {
        println!(
            "nomes      {0}.jpg  {0}p.jpg  {0}_hero.jpg  {0}_logo.png",
            entry.appid_u32()
        );
        if args.steam_appid.is_some() || args.overwrite_assets {
            println!();
            println!("nota: --steam-appid e --overwrite-assets só têm efeito com --with-assets.");
        }
    }

    if outcome.steam_running {
        println!();
        println!(
            "atenção: o Steam parece estar aberto. A gravação foi feita, mas reinicie o cliente \
             para que o atalho apareça na biblioteca."
        );
    }

    Ok(())
}

/// Baixa as artes do appid da loja e grava com o nome do appid do atalho.
///
/// Qualquer falha aqui é aviso: o atalho já foi criado e continua válido sem a arte.
fn download_assets(
    grid_dir: &Path,
    target_appid: u32,
    name: &str,
    steam_appid: Option<u32>,
    overwrite: bool,
) {
    let api = SteamApi::new();
    let store_appid = match steam_appid {
        Some(appid) => appid,
        None => match resolve_store_appid(&api, name) {
            Ok(appid) => appid,
            Err(error) => {
                println!("aviso      não foi possível identificar o jogo na loja Steam: {error}");
                println!(
                    "aviso      o atalho foi criado sem artes; use --steam-appid para informar o jogo."
                );
                return;
            }
        },
    };

    match api.app_details(store_appid) {
        Ok(details) => {
            println!("loja       {store_appid} — {}", details.name);
            if !details.is_game() {
                println!(
                    "aviso      o AppID {store_appid} é do tipo \"{}\", não \"game\"; as artes \
                     podem não existir.",
                    details.kind
                );
            }
        }
        Err(error) => {
            println!(
                "aviso      não foi possível confirmar o AppID {store_appid} na loja: {error}"
            );
        }
    }

    // Resolve os caminhos reais; se a API falhar, cada arte cai no nome fixo da CDN.
    let resolved = api.store_assets(store_appid).ok();
    let plans = assets::plans_from_urls(store_appid, target_appid, resolved.as_ref());
    let transport = UreqTransport::new();
    let outcomes = assets::apply(grid_dir, &plans, &transport, overwrite);
    print_asset_outcomes(&outcomes);
}

/// Resolve o appid da loja pelo nome: nome exato (sem diferenciar caixa) ou resultado único.
///
/// Com mais de um candidato e sem correspondência exata, não adivinha: devolve as opções para o
/// usuário usar `--steam-appid`.
fn resolve_store_appid(api: &SteamApi, name: &str) -> offshelf_core::Result<u32> {
    let query = name.trim();
    let results = api.search(query)?;
    if results.is_empty() {
        return Err(Error::GameNotFound {
            query: query.to_owned(),
        });
    }
    let query_lower = query.to_lowercase();
    if let Some(exact) = results
        .iter()
        .find(|result| result.name.to_lowercase() == query_lower)
    {
        return Ok(exact.id);
    }
    if results.len() == 1 {
        return Ok(results[0].id);
    }

    let candidates = results
        .iter()
        .take(6)
        .map(|result| format!("{} ({})", result.name, result.id))
        .collect::<Vec<_>>()
        .join(", ");
    Err(Error::AmbiguousGame {
        query: query.to_owned(),
        candidates,
    })
}

fn print_asset_outcomes(outcomes: &[AssetOutcome]) {
    let mut saved = 0usize;
    let mut skipped = 0usize;
    let mut unavailable = 0usize;

    for outcome in outcomes {
        match &outcome.status {
            AssetStatus::Saved { bytes } => {
                saved += 1;
                println!(
                    "    {:<12} {:<20} gravada ({bytes} B)",
                    outcome.kind.label(),
                    outcome.file_name
                );
            }
            AssetStatus::SkippedExisting => {
                skipped += 1;
                println!(
                    "    {:<12} {:<20} mantida (já existia; use --overwrite-assets para substituir)",
                    outcome.kind.label(),
                    outcome.file_name
                );
            }
            AssetStatus::Unavailable { reason } => {
                unavailable += 1;
                println!(
                    "    {:<12} {:<20} indisponível: {reason}",
                    outcome.kind.label(),
                    outcome.file_name
                );
            }
        }
    }

    println!("resumo     {saved} gravada(s), {skipped} mantida(s), {unavailable} indisponível(is)");
    if unavailable > 0 {
        println!("aviso      uma ou mais artes não foram gravadas; o atalho continua válido.");
    }
}

fn dump(steam: Option<PathBuf>, all_fields: bool) -> offshelf_core::Result<()> {
    let install = match steam {
        Some(root) => SteamInstall::from_root(root)?,
        None => paths::detect()?,
    };

    section("instalação");
    println!("raiz       {}", install.root().display());
    println!("tipo       {}", install.kind().as_str());
    println!("userdata   {}", install.userdata_dir().display());

    section("contas");
    let users = install.read_login_users()?;
    if users.is_empty() {
        println!("(nenhuma conta em loginusers.vdf)");
    } else {
        for user in &users {
            println!(
                "{}{:<20} auto_login={} timestamp={}",
                if user.auto_login { "* " } else { "  " },
                display_name(user),
                user.auto_login,
                user.timestamp
            );
        }
    }

    let user = install.active_user()?;
    section("usuário ativo");
    println!("steam_id   {}", user.steam_id);
    println!("nome       {}", display_name(&user));
    if let Some(directory) = &user.directory {
        println!("diretório  {}", directory.display());
    }

    section("shortcuts.vdf");
    let shortcuts_path = install.shortcuts_path(&user);
    println!("arquivo    {}", shortcuts_path.display());

    let mut shortcut_appids: Vec<AppIdRecord> = Vec::new();
    match fs::read(&shortcuts_path) {
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            println!("(ainda não existe — crie um atalho não-Steam no cliente e rode de novo)");
        }
        Err(source) => {
            return Err(offshelf_core::Error::Read {
                path: shortcuts_path,
                source,
            });
        }
        Ok(bytes) => {
            println!("tamanho    {} bytes", bytes.len());
            let parsed = vdf::binary::parse(&bytes)?;
            let entries = parsed
                .as_object()
                .and_then(|root| root.get("shortcuts"))
                .and_then(Value::as_object);

            match entries {
                None => println!("(arquivo sem a chave raiz \"shortcuts\")"),
                Some(entries) if entries.is_empty() => println!("(nenhum atalho cadastrado)"),
                Some(entries) => {
                    for (index, (_, value)) in entries.iter().enumerate() {
                        shortcut_appids.push(print_shortcut(index, value, all_fields));
                    }
                }
            }
        }
    }

    let grid_dir = install.grid_dir(&user);
    section("config/grid");
    println!("diretório  {}", grid_dir.display());
    match grid::list(&grid_dir) {
        Ok(entries) if entries.is_empty() => println!("(vazia)"),
        Ok(entries) => print_grid(&entries, &shortcut_appids),
        Err(error) => println!("(não foi possível listar: {error})"),
    }

    println!();
    println!("Nada foi gravado: este comando é somente leitura.");
    Ok(())
}

#[derive(Debug, Clone)]
struct AppIdRecord {
    index: usize,
    name: String,
    appid_unsigned: Option<u32>,
}

fn print_shortcut(index: usize, value: &Value, all_fields: bool) -> AppIdRecord {
    let Some(fields) = value.as_object() else {
        println!("\n[{index}] (valor não é um objeto) {value}");
        return AppIdRecord {
            index,
            name: String::new(),
            appid_unsigned: None,
        };
    };

    let name = field(fields, "AppName").unwrap_or_default();
    let exe_raw = field(fields, "Exe").unwrap_or_default();
    let start_dir = field(fields, "StartDir").unwrap_or_default();
    let appid_raw = fields.get("appid").and_then(Value::as_int);
    let appid_unsigned = appid_raw.map(|value| value as u32);

    println!();
    println!("[{index}] {name}");

    if all_fields {
        for (key, field_value) in fields {
            println!(
                "    {key:<24} {:<10} {field_value}",
                field_value.type_name()
            );
        }
    } else {
        for key in [
            "AppName",
            "Exe",
            "StartDir",
            "LaunchOptions",
            "icon",
            "tags",
        ] {
            let Some(field_value) = fields.get(key) else {
                continue;
            };
            println!("    {key:<18} {field_value}");
        }
    }

    if let Some(raw) = appid_raw {
        println!("    {:<18} {}  (u32 {})", "appid", raw, raw as u32);
    } else {
        println!("    {:<18} (ausente)", "appid");
    }

    if !exe_raw.is_empty() {
        println!(
            "    {:<18} {}",
            "aspas no Exe",
            if appid::has_quotes(&exe_raw) {
                "sim"
            } else {
                "não"
            }
        );
        if !start_dir.is_empty() {
            println!(
                "    {:<18} {}",
                "aspas no StartDir",
                if appid::has_quotes(&start_dir) {
                    "sim"
                } else {
                    "não"
                }
            );
        }

        println!("    candidatos de appid (crc32):");
        for candidate in appid::candidates(&exe_raw, &name) {
            let matches = match appid_raw {
                Some(raw) => candidate.value as i32 == raw || candidate.value == raw as u32,
                None => false,
            };
            println!(
                "        {} {:<42} {:>10}  (u32 {})",
                if matches { "✓" } else { " " },
                candidate.label,
                candidate.as_i32(),
                candidate.value
            );
        }
        let any_match = appid_raw.is_some_and(|raw| {
            appid::candidates(&exe_raw, &name)
                .iter()
                .any(|candidate| candidate.value as i32 == raw || candidate.value == raw as u32)
        });
        if appid_raw.is_some() && !any_match {
            println!(
                "        · nenhum candidato bateu (esperado: o gerador do Steam não é nenhum destes)"
            );
        }
    }

    AppIdRecord {
        index,
        name,
        appid_unsigned,
    }
}

fn print_grid(entries: &[GridEntry], shortcuts: &[AppIdRecord]) {
    println!("{} arquivo(s):", entries.len());
    for entry in entries {
        let dimensions = match entry.dimensions {
            Some((width, height)) => format!("{width}x{height}"),
            None => "dimensão desconhecida".to_string(),
        };
        let owner = entry
            .appid_in_name()
            .and_then(|appid| {
                shortcuts
                    .iter()
                    .find(|shortcut| shortcut.appid_unsigned == Some(appid))
                    .map(|shortcut| format!("atalho [{}] {}", shortcut.index, shortcut.name))
            })
            .unwrap_or_else(|| "sem atalho correspondente".to_string());

        println!(
            "    {:<26} {:<12} {:>8} B  sufixo={:<8} {owner}",
            entry.name,
            dimensions,
            entry.bytes,
            entry.suffix_in_name().unwrap_or("-")
        );
    }
}

fn field(object: &offshelf_core::Object, key: &str) -> Option<String> {
    match object.get(key) {
        Some(Value::String(value)) | Some(Value::WideString(value)) => Some(value.clone()),
        Some(other) => Some(other.to_string()),
        None => None,
    }
}

fn display_name(user: &SteamUser) -> String {
    if !user.persona_name.is_empty() {
        user.persona_name.clone()
    } else if !user.account_name.is_empty() {
        user.account_name.clone()
    } else {
        "(sem nome)".to_string()
    }
}

fn section(title: &str) {
    println!();
    println!("== {title} ==");
}
