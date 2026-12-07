// Única ponte entre a UI e o sistema. O frontend não lê disco, rede nem variáveis de ambiente:
// tudo passa por estes comandos `#[tauri::command]`.
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type {
  AddShortcutInput,
  AddShortcutResult,
  GameDetails,
  PreviewAsset,
  SearchItem,
  SteamInfo,
} from "./types";

export function detectSteam(): Promise<SteamInfo> {
  return invoke<SteamInfo>("detect_steam");
}

export function searchGames(query: string): Promise<SearchItem[]> {
  return invoke<SearchItem[]>("search_games", { query });
}

export function gameDetails(appid: number): Promise<GameDetails> {
  return invoke<GameDetails>("game_details", { appid });
}

export function previewAssets(appid: number): Promise<PreviewAsset[]> {
  return invoke<PreviewAsset[]>("preview_assets", { appid });
}

export function addShortcut(input: AddShortcutInput): Promise<AddShortcutResult> {
  return invoke<AddShortcutResult>("add_shortcut", { input });
}

/// Converte um caminho local em URL que o webview consegue renderizar (protocolo asset).
export function localFileUrl(path: string): string {
  return convertFileSrc(path);
}
