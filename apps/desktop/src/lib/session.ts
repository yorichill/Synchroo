// Types and helpers for sessions hosted by the launcher (mirrors the Rust commands).

export interface LogEntry {
  time: number;
  kind: string;
  text: string;
}

export interface PlayerSnapshot {
  slot: number;
  name: string;
  game: string;
  status: number;
  connected: boolean;
  checked: number;
  total_locations: number;
  received: number;
  goal_time?: number | null;
  deaths?: number;
}

export interface HintView {
  finder: string;
  receiver: string;
  item: string;
  location: string;
  entrance: string;
  found: boolean;
}

export interface SessionState {
  session_id: string;
  port: number;
  dir: string;
  overlay_url: string | null;
  has_patches: boolean;
  room: {
    seed_name: string;
    players: PlayerSnapshot[];
    events: LogEntry[];
    hints: HintView[];
  };
}

export interface SessionInfo {
  session_id: string;
  seed: number;
  port: number;
  dir: string;
  overlay_url: string | null;
}

export type PlayerStatus = "goal" | "playing" | "connected" | "waiting" | "offline";

/** Archipelago ClientStatus (0/5/10/20/30) + live connection → display status. */
export function playerStatus(p: Pick<PlayerSnapshot, "status" | "connected">): PlayerStatus {
  if (p.status >= 30) return "goal";
  if (!p.connected) return p.status === 0 ? "waiting" : "offline";
  return p.status >= 20 ? "playing" : "connected";
}

export const STATUS_LABEL: Record<PlayerStatus, string> = {
  goal: "Objectif atteint",
  playing: "En jeu",
  connected: "Connecté",
  waiting: "Jamais connecté",
  offline: "Déconnecté",
};

/** `[HH:MM:SS]` in local time for a Unix timestamp in seconds. */
export function formatTime(unixSeconds: number): string {
  const d = new Date(unixSeconds * 1000);
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

/** Share of a player's locations already checked, 0–100. */
export function progressPercent(p: Pick<PlayerSnapshot, "checked" | "total_locations">): number {
  if (p.total_locations === 0) return 0;
  return Math.round((p.checked / p.total_locations) * 100);
}

/** Error text from a failed Tauri `invoke` (commands reject with a string). */
export function errorMessage(err: unknown): string {
  if (typeof err === "string") return err;
  if (err instanceof Error) return err.message;
  return "Erreur inconnue";
}
