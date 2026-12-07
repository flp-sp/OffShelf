//! Casca Tauri do OffShelf. Toda a lógica fica em `offshelf-core`; aqui só há comandos que
//! traduzem tipos para a UI e mantêm o cache de sessão da loja.

pub mod commands;

use std::sync::Arc;

use offshelf_core::steam_api::SteamApi;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(commands::AppState {
            api: Arc::new(SteamApi::new()),
        })
        .invoke_handler(tauri::generate_handler![
            commands::detect_steam,
            commands::search_games,
            commands::game_details,
            commands::preview_assets,
            commands::add_shortcut,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o OffShelf");
}
