//! Comandos expostos ao frontend.
//!
//! O frontend nunca lê disco, rede ou ambiente: cada operação vem parar aqui, que chama o
//! `offshelf-core`. Comandos que fazem rede ou I/O rodam em `spawn_blocking` para não travar a
//! thread da UI.
//!
//! Erros do core viram `String` com a mensagem em português já pronta (`Error` implementa
//! `Display`); a UI só exibe o texto, nunca um stack trace.

use std::{collections::HashMap, fs, sync::Arc};

use offshelf_core::{
    assets,
    assets::{AssetKind, AssetStatus},
    desktop, grid,
    http::UreqTransport,
    library, paths,
    shortcut::Shortcut,
    steam_api::SteamApi,
    Error,
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

pub struct AppState {
    /// Cache de sessão compartilhado entre `search_games` e `game_details`.
    pub api: Arc<SteamApi>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamInfoDto {
    pub found: bool,
    pub path: Option<String>,
    pub kind: Option<String>,
    pub persona: Option<String>,
    pub account_name: Option<String>,
    pub steam_running: bool,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchItemDto {
    pub appid: u32,
    pub name: String,
    pub tiny_image: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetInfoDto {
    pub kind: &'static str,
    pub label: &'static str,
    pub url: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameDetailsDto {
    pub appid: u32,
    pub name: String,
    pub kind: String,
    pub description: String,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub genres: Vec<String>,
    pub release_date: Option<String>,
    pub header_image: Option<String>,
    pub capsule_image: Option<String>,
    pub assets: Vec<AssetInfoDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewAssetDto {
    pub kind: &'static str,
    pub label: &'static str,
    pub url: String,
    /// Caminho local no cache de preview (protocolo `asset`), quando a arte baixou.
    pub path: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub available: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddShortcutInput {
    pub store_appid: Option<u32>,
    pub name: String,
    pub exe: String,
    pub start_dir: Option<String>,
    pub launch_options: Option<String>,
    #[serde(default)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub overwrite_assets: bool,
    #[serde(default)]
    pub create_desktop_shortcut: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetOutcomeDto {
    pub kind: &'static str,
    pub label: &'static str,
    pub file_name: String,
    pub status: &'static str,
    pub bytes: Option<u64>,
    pub reason: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddShortcutResultDto {
    pub action: String,
    pub appid: i32,
    pub appid_u32: u32,
    pub shortcuts_path: String,
    pub backup_path: Option<String>,
    pub steam_running: bool,
    pub store_appid: Option<u32>,
    pub store_name: Option<String>,
    pub assets: Vec<AssetOutcomeDto>,
    pub warnings: Vec<String>,
    /// De onde veio o ícone: `steam`, `executable`, `preserved` ou `none`.
    pub icon_source: String,
    /// Caminho gravado no campo `icon` do atalho, quando existe.
    pub icon_path: Option<String>,
    /// Caminho do atalho criado na Área de Trabalho (`.desktop` no Linux, `.url` no Windows),
    /// quando pedido e bem-sucedido.
    pub desktop_path: Option<String>,
}

/// Roda um trabalho bloqueante fora da thread da UI e converte o erro do core em mensagem.
async fn run_blocking<T, F>(task: F) -> Result<T, String>
where
    F: FnOnce() -> Result<T, Error> + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| format!("falha interna ao executar a operação: {error}"))?
        .map_err(|error| error.to_string())
}

fn kind_id(kind: AssetKind) -> &'static str {
    match kind {
        AssetKind::Header => "header",
        AssetKind::Portrait => "portrait",
        AssetKind::Hero => "hero",
        AssetKind::Logo => "logo",
        AssetKind::Icon => "icon",
    }
}

#[tauri::command]
pub async fn detect_steam() -> SteamInfoDto {
    let steam_running = library::steam_running();

    match paths::detect() {
        Ok(install) => {
            let path = Some(install.root().display().to_string());
            let kind = Some(install.kind().as_str().to_string());
            match install.active_user() {
                Ok(user) => SteamInfoDto {
                    found: true,
                    path,
                    kind,
                    persona: Some(user.persona_name),
                    account_name: Some(user.account_name),
                    steam_running,
                    error: None,
                },
                Err(error) => SteamInfoDto {
                    found: false,
                    path,
                    kind,
                    persona: None,
                    account_name: None,
                    steam_running,
                    error: Some(error.to_string()),
                },
            }
        }
        Err(error) => SteamInfoDto {
            found: false,
            path: None,
            kind: None,
            persona: None,
            account_name: None,
            steam_running,
            error: Some(error.to_string()),
        },
    }
}

#[tauri::command]
pub async fn search_games(app: AppHandle, query: String) -> Result<Vec<SearchItemDto>, String> {
    let api = app.state::<AppState>().api.clone();
    run_blocking(move || {
        Ok(api
            .search(&query)?
            .into_iter()
            .map(|item| SearchItemDto {
                appid: item.id,
                name: item.name,
                tiny_image: item.tiny_image,
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn game_details(app: AppHandle, appid: u32) -> Result<GameDetailsDto, String> {
    let api = app.state::<AppState>().api.clone();
    run_blocking(move || {
        let details = api.app_details(appid)?;
        // A resolução das artes é um extra: indisponibilidade da API não impede os detalhes.
        let resolved = api.store_assets(appid).ok();
        let mut asset_list: Vec<AssetInfoDto> =
            assets::plans_from_urls(appid, appid, resolved.as_ref())
                .into_iter()
                .map(|plan| AssetInfoDto {
                    kind: kind_id(plan.kind),
                    label: plan.kind.label(),
                    url: plan.url,
                })
                .collect();
        if let Some(plan) = assets::icon_plan(appid, resolved.as_ref()) {
            asset_list.push(AssetInfoDto {
                kind: kind_id(plan.kind),
                label: plan.kind.label(),
                url: plan.url,
            });
        }

        Ok(GameDetailsDto {
            appid,
            name: details.name,
            kind: details.kind,
            description: details.short_description,
            developers: details.developers,
            publishers: details.publishers,
            genres: details
                .genres
                .into_iter()
                .map(|genre| genre.description)
                .collect(),
            release_date: details.release_date.map(|release| release.date),
            header_image: details.header_image,
            capsule_image: details.capsule_image,
            assets: asset_list,
        })
    })
    .await
}

#[tauri::command]
pub async fn preview_assets(app: AppHandle, appid: u32) -> Result<Vec<PreviewAssetDto>, String> {
    let cache_root = app
        .path()
        .app_cache_dir()
        .map_err(|error| format!("não foi possível localizar a pasta de cache: {error}"))?;

    let api = app.state::<AppState>().api.clone();

    run_blocking(move || {
        let cache = cache_root.join("preview").join(appid.to_string());
        // O preview é descartável: começa limpo para nunca mostrar uma arte antiga.
        let _ = fs::remove_dir_all(&cache);

        // Falha da API ou campo ausente cai no nome fixo; o ícone só existe se a API o trouxer.
        let resolved = api.store_assets(appid).ok();
        let mut plans = assets::plans_from_urls(appid, appid, resolved.as_ref());
        if let Some(icon) = assets::icon_plan(appid, resolved.as_ref()) {
            plans.push(icon);
        }
        let transport = UreqTransport::new();
        let outcomes = assets::apply(&cache, &plans, &transport, true);

        let dimensions: HashMap<String, (u32, u32)> = grid::list(&cache)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|entry| entry.dimensions.map(|size| (entry.name, size)))
            .collect();

        Ok(outcomes
            .into_iter()
            .map(|outcome| {
                let (available, reason) = match &outcome.status {
                    AssetStatus::Saved { .. } | AssetStatus::SkippedExisting => (true, None),
                    AssetStatus::Unavailable { reason } => (false, Some(reason.clone())),
                };
                let (width, height) = dimensions
                    .get(&outcome.file_name)
                    .copied()
                    .map(|(width, height)| (Some(width), Some(height)))
                    .unwrap_or((None, None));
                PreviewAssetDto {
                    kind: kind_id(outcome.kind),
                    label: outcome.kind.label(),
                    url: outcome.url,
                    path: available.then(|| cache.join(&outcome.file_name).display().to_string()),
                    width,
                    height,
                    available,
                    reason,
                }
            })
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn add_shortcut(
    app: AppHandle,
    input: AddShortcutInput,
) -> Result<AddShortcutResultDto, String> {
    let api = app.state::<AppState>().api.clone();
    run_blocking(move || add_shortcut_blocking(input, &api)).await
}

fn add_shortcut_blocking(
    input: AddShortcutInput,
    api: &SteamApi,
) -> Result<AddShortcutResultDto, Error> {
    if input.name.trim().is_empty() {
        return Err(Error::InvalidShortcut {
            message: "o nome não pode ser vazio".into(),
        });
    }
    if offshelf_core::appid::strip_quotes(&input.exe)
        .trim()
        .is_empty()
    {
        return Err(Error::InvalidShortcut {
            message: "o caminho do executável não pode ser vazio".into(),
        });
    }

    let install = paths::detect()?;
    let user = install.active_user()?;

    // O appid do atalho nomeia as artes. Uma atualização preserva o appid existente (é ele que liga
    // o atalho às artes já baixadas); uma criação usa o appid gerado pelo OffShelf.
    let existing = library::find_by_exe(&install, &user, &input.exe)?;
    let existing_icon = existing
        .as_ref()
        .map(|entry| entry.icon.clone())
        .unwrap_or_default();
    let mut shortcut = Shortcut::new(&input.name, &input.exe);
    match &existing {
        Some(entry) if entry.appid != 0 => shortcut.appid = entry.appid,
        _ => shortcut = shortcut.with_generated_appid(),
    }
    let target_appid = shortcut.appid_u32();
    if let Some(start_dir) = &input.start_dir {
        shortcut.start_dir = offshelf_core::appid::strip_quotes(start_dir).to_owned();
    }
    if let Some(options) = &input.launch_options {
        shortcut.launch_options = options.clone();
    }

    let mut warnings = Vec::new();
    let mut asset_outcomes = Vec::new();
    let mut store_name = None;

    // Resolve as URLs reais uma vez; `None` faz cada arte cair no nome fixo da CDN.
    let resolved_assets = match input.store_appid {
        Some(store_appid) => {
            match api.app_details(store_appid) {
                Ok(details) => {
                    if !details.is_game() {
                        warnings.push(format!(
                            "O AppID {store_appid} é do tipo \"{}\", não \"game\"; as artes podem não existir.",
                            details.kind
                        ));
                    }
                    store_name = Some(details.name);
                }
                Err(error) => warnings.push(format!(
                    "Não foi possível confirmar o AppID {store_appid} na loja: {error}"
                )),
            }
            match api.store_assets(store_appid) {
                Ok(assets) => Some(assets),
                Err(error) => {
                    warnings.push(format!(
                        "Não foi possível resolver as artes na Steam; usando os nomes fixos: {error}"
                    ));
                    None
                }
            }
        }
        None => None,
    };

    let grid_dir = install.grid_dir(&user);
    let transport = UreqTransport::new();

    // O ícone vai no campo `icon` do atalho, então precisa estar resolvido antes da gravação.
    // Ordem: preservar um ícone custom → ícone da Steam → ícone do executável.
    let icon_selected = input
        .store_appid
        .is_some_and(|_| input.assets.iter().any(|value| value == "icon"));
    let (icon_source, icon_path) = if icon_selected {
        let choice = if !existing_icon.is_empty() && !input.overwrite_assets {
            Some((existing_icon.clone(), "preserved"))
        } else {
            assets::icon_plan(target_appid, resolved_assets.as_ref()).and_then(|plan| {
                assets::apply(
                    &grid_dir,
                    std::slice::from_ref(&plan),
                    &transport,
                    input.overwrite_assets,
                )
                .into_iter()
                .next()
                .and_then(|outcome| match outcome.status {
                    AssetStatus::Saved { .. } => Some((
                        grid_dir.join(&outcome.file_name).display().to_string(),
                        "steam",
                    )),
                    AssetStatus::SkippedExisting => Some((
                        grid_dir.join(&outcome.file_name).display().to_string(),
                        "preserved",
                    )),
                    AssetStatus::Unavailable { reason } => {
                        warnings.push(format!("ícone: {reason}"));
                        None
                    }
                })
            })
        };

        match choice {
            Some((path, source)) => {
                shortcut.icon = path.clone();
                (source.to_string(), Some(path))
            }
            None => {
                // Sem ícone da Steam (ou com falha), o campo `icon` aponta para o executável.
                let path = shortcut.exe_path().to_owned();
                shortcut.icon = path.clone();
                ("executable".to_string(), Some(path))
            }
        }
    } else if existing_icon.is_empty() {
        ("none".to_string(), None)
    } else {
        // Não pedido: `merge` preserva o ícone já configurado.
        ("preserved".to_string(), Some(existing_icon))
    };

    let outcome = library::add_or_update(&install, &user, shortcut)?;
    let entry = &outcome.shortcut;

    if let Some(store_appid) = input.store_appid {
        let selected: Vec<AssetKind> = AssetKind::ALL
            .into_iter()
            .filter(|kind| {
                let id = kind_id(*kind);
                input.assets.iter().any(|value| value == id)
            })
            .collect();

        if !selected.is_empty() {
            let plans: Vec<_> =
                assets::plans_from_urls(store_appid, entry.appid_u32(), resolved_assets.as_ref())
                    .into_iter()
                    .filter(|plan| selected.contains(&plan.kind))
                    .collect();
            let results = assets::apply(&grid_dir, &plans, &transport, input.overwrite_assets);

            for result in &results {
                let (status, bytes, reason) = match &result.status {
                    AssetStatus::Saved { bytes } => ("saved", Some(*bytes), None),
                    AssetStatus::SkippedExisting => ("skipped", None, None),
                    AssetStatus::Unavailable { reason } => {
                        ("unavailable", None, Some(reason.clone()))
                    }
                };
                if let Some(reason) = &reason {
                    warnings.push(format!("{}: {reason}", result.kind.label()));
                }
                asset_outcomes.push(AssetOutcomeDto {
                    kind: kind_id(result.kind),
                    label: result.kind.label(),
                    file_name: result.file_name.clone(),
                    status,
                    bytes,
                    reason,
                });
            }
        }
    }

    // Atalho opcional na Área de Trabalho. Erro aqui é aviso: a entrada na biblioteca já existe.
    let mut desktop_path = None;
    if input.create_desktop_shortcut {
        // Linux: só imagem serve para `Icon=`. Windows: `.ico`/`.exe`/`.dll` servem para
        // `IconFile`; o JPEG da Steam não, então cai para o ícone do próprio executável.
        let icon = icon_path
            .as_deref()
            .and_then(desktop::usable_icon)
            .or_else(|| desktop::usable_icon(entry.exe_path()));
        match desktop::create(
            &desktop::DesktopEnv::from_system(),
            &entry.app_name,
            entry.appid_u32(),
            icon,
        ) {
            Ok(created) => desktop_path = Some(created.path.display().to_string()),
            Err(error) => warnings.push(format!(
                "O atalho na Área de Trabalho não foi criado: {error}"
            )),
        }
    }

    if outcome.steam_running {
        warnings.push(
            "O Steam está aberto; reinicie o cliente para ver o jogo na biblioteca.".to_string(),
        );
    }

    Ok(AddShortcutResultDto {
        action: outcome.action.as_str().to_string(),
        appid: entry.appid,
        appid_u32: entry.appid_u32(),
        shortcuts_path: install.shortcuts_path(&user).display().to_string(),
        backup_path: outcome.backup.map(|path| path.display().to_string()),
        steam_running: outcome.steam_running,
        store_appid: input.store_appid,
        store_name,
        assets: asset_outcomes,
        warnings,
        icon_source,
        icon_path,
        desktop_path,
    })
}
