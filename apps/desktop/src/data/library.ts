// The library shows every game Synchro supports: the ones found on this PC
// first and in colour, the others greyed out with what to do to get them.

import type { DetectedGame, SteamStatus } from "../lib/api";
import { GAMES } from "./games";

export type Availability =
  /** Found on this PC (Steam, an emulator, or added by hand). */
  | "ready"
  /** In the Steam account, not installed. */
  | "in_account"
  | "missing";

export interface LibraryEntry {
  gameId: string;
  availability: Availability;
  /** Where it was found, when ready. */
  found: DetectedGame[];
  /** Steam app id, for Steam games. */
  steamAppId: number | null;
}

const ORDER: Record<Availability, number> = { ready: 0, in_account: 1, missing: 2 };

export function libraryEntries(detected: DetectedGame[], steam: SteamStatus | null): LibraryEntry[] {
  return Object.keys(GAMES)
    .map((gameId) => {
      const found = detected.filter((d) => d.game_id === gameId);
      // A game sold twice on Steam (Complete Edition, Remastered): prefer the copy installed, then owned.
      const rank = (g: { installed: boolean; in_account: boolean }) => (g.installed ? 2 : g.in_account ? 1 : 0);
      const steamGame =
        steam?.games.filter((g) => g.game_id === gameId).sort((a, b) => rank(b) - rank(a))[0] ?? null;
      const availability: Availability =
        found.length > 0 ? "ready" : steamGame?.in_account ? "in_account" : "missing";
      return { gameId, availability, found, steamAppId: steamGame?.app_id ?? null };
    })
    .sort((a, b) => ORDER[a.availability] - ORDER[b.availability]);
}
