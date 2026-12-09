// Typed wrappers for the launcher's Tauri commands (src-tauri/src/commands.rs).

import { invoke } from "@tauri-apps/api/core";
import type { SessionInfo, SessionState } from "./session";

export interface ManualGame {
  game_id: string;
  install_path: string;
}

export type EmulatorKind = "biz_hawk" | "retro_arch" | "cemu" | "ryujinx" | "dolphin" | "project64" | "pcsx2" | "shad_ps4";

export interface Connections {
  steam: boolean;
  steam_account: boolean;
  /** SteamID64 of the account to use; "" = the last one signed in on this PC. */
  steam_account_id: string;
  epic: boolean;
  gog: boolean;
  emulators: { kind: EmulatorKind; path: string }[];
}

export interface FoundEmulator {
  kind: EmulatorKind;
  name: string;
  systems: string;
  path: string | null;
  manual: boolean;
}

export interface Settings {
  theme: "dark" | "light" | "system" | "pastel" | "pastel-night";
  display_name: string;
  default_port: number;
  archipelago_dir: string;
  overlay_enabled: boolean;
  overlay_port: number;
  manual_games: ManualGame[];
  connections: Connections;
}

export const DEFAULT_SETTINGS: Settings = {
  theme: "dark",
  display_name: "",
  default_port: 38281,
  archipelago_dir: "",
  overlay_enabled: true,
  overlay_port: 38283,
  manual_games: [],
  connections: { steam: true, steam_account: false, steam_account_id: "", epic: true, gog: true, emulators: [] },
};

export interface DetectedGame {
  game_id: string;
  name: string;
  install_path: string;
  launcher: string;
}

export interface SessionOptions {
  seed: number | null;
  slots: { name: string; game: string; options?: Record<string, boolean> }[];
  port: number;
  password: string | null;
  archipelago_dir: string | null;
  death_link: boolean;
  free_hints: boolean;
  /** Hint price, % of the player's locations (0 = free). */
  hint_cost: number;
  /** With DeathLink, one death in N is sent to the others. */
  death_link_amnesty: number;
  /** A !path hint costs this many hints; 0 = off. */
  path_hint_cost: number;
  race: boolean;
  release_on_goal: boolean;
}

export interface PastPlayer {
  name: string;
  game: string;
  checked: number;
  total: number;
  goal: boolean;
}

export interface PastSession {
  session_id: string;
  created: number;
  players: PastPlayer[];
  running: boolean;
  has_spoiler: boolean;
  has_patches: boolean;
}

export type WorldState = "installed" | "other_version" | "missing";

export interface WorldStatus {
  game_id: string;
  name: string;
  file: string;
  version: string;
  homepage: string;
  license: string;
  url: string;
  state: WorldState;
}

export interface WorldsReport {
  /** Archipelago folder in use, or null when none was found. */
  archipelago_dir: string | null;
  worlds: WorldStatus[];
}

export interface SteamAccount {
  steam_id: string;
  account_name: string;
  persona_name: string;
}

export interface SteamGame {
  app_id: number;
  game_id: string;
  name: string;
  installed: boolean;
  in_account: boolean;
  install_path: string | null;
}

export interface SteamStatus {
  steam_found: boolean;
  account: SteamAccount | null;
  accounts: SteamAccount[];
  games: SteamGame[];
}

export interface ConnectionsStatus {
  /** null when the Steam connection is off. */
  steam: SteamStatus | null;
  emulators: FoundEmulator[];
}

export interface UpdateInfo {
  current: string;
  available: string | null;
  notes: string | null;
}

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  detectGames: () => invoke<DetectedGame[]>("detect_games"),
  addManualGame: (gameId: string, installPath: string) =>
    invoke<Settings>("add_manual_game", { gameId, installPath }),
  removeManualGame: (gameId: string) => invoke<Settings>("remove_manual_game", { gameId }),
  networkInfo: () => invoke<{ local_ip: string | null }>("network_info"),
  createSession: (config: SessionOptions) => invoke<SessionInfo>("create_session", { config }),
  listSessions: () => invoke<string[]>("list_sessions"),
  sessionState: (sessionId: string) => invoke<SessionState>("get_session_state", { sessionId }),
  stopServer: (sessionId: string) => invoke<void>("stop_server", { sessionId }),
  listHistory: () => invoke<PastSession[]>("list_history"),
  resumeSession: (sessionId: string, port: number) =>
    invoke<SessionInfo>("resume_session", { sessionId, port }),
  readSpoiler: (sessionId: string) => invoke<string>("read_spoiler", { sessionId }),
  openSessionFolder: (sessionId: string, patches = false) =>
    invoke<void>("open_session_folder", { sessionId, patches }),
  listWorlds: () => invoke<WorldsReport>("list_worlds"),
  installWorld: (gameId: string) => invoke<WorldsReport>("install_world", { gameId }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  connectionsStatus: () => invoke<ConnectionsStatus>("connections_status"),
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
};

/** A random seed for a new session (fits in JavaScript numbers and in Rust u64). */
export function randomSeed(): number {
  return Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
}

/** Parse a seed typed by the host: digits only, at most MAX_SAFE_INTEGER. */
export function parseSeed(text: string): number | null {
  const t = text.trim();
  if (!/^\d{1,16}$/.test(t)) return null;
  const n = Number(t);
  return Number.isSafeInteger(n) ? n : null;
}

/** "host:port" for players: the local IP when known, else this computer's name. */
export function shareAddress(localIp: string | null, port: number): string {
  return `${localIp ?? "localhost"}:${port}`;
}
