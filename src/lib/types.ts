// Tipos compartilhados com os comandos Tauri (espelham os DTOs de `src-tauri/src/commands.rs`).

export type AssetKind = "header" | "portrait" | "hero" | "logo" | "icon";

export const ASSET_KINDS: AssetKind[] = ["header", "portrait", "hero", "logo", "icon"];

export type SteamInfo = {
  found: boolean;
  path: string | null;
  kind: string | null;
  persona: string | null;
  accountName: string | null;
  steamRunning: boolean;
  error: string | null;
};

export type SearchItem = {
  appid: number;
  name: string;
  tinyImage: string | null;
};

export type AssetInfo = {
  kind: AssetKind;
  label: string;
  url: string;
};

export type GameDetails = {
  appid: number;
  name: string;
  kind: string;
  description: string;
  developers: string[];
  publishers: string[];
  genres: string[];
  releaseDate: string | null;
  headerImage: string | null;
  capsuleImage: string | null;
  assets: AssetInfo[];
};

export type PreviewAsset = {
  kind: AssetKind;
  label: string;
  url: string;
  path: string | null;
  width: number | null;
  height: number | null;
  available: boolean;
  reason: string | null;
};

export type AssetSelection = Record<AssetKind, boolean>;

export type AddShortcutInput = {
  storeAppid: number | null;
  name: string;
  exe: string;
  startDir: string | null;
  launchOptions: string | null;
  assets: AssetKind[];
  overwriteAssets: boolean;
  createDesktopShortcut: boolean;
};

export type AssetOutcomeDto = {
  kind: AssetKind;
  label: string;
  fileName: string;
  status: "saved" | "skipped" | "unavailable";
  bytes: number | null;
  reason: string | null;
};

export type IconSource = "steam" | "executable" | "preserved" | "none";

export type AddShortcutResult = {
  action: string;
  appid: number;
  appidU32: number;
  shortcutsPath: string;
  backupPath: string | null;
  steamRunning: boolean;
  storeAppid: number | null;
  storeName: string | null;
  assets: AssetOutcomeDto[];
  warnings: string[];
  iconSource: IconSource;
  iconPath: string | null;
  desktopPath: string | null;
};
