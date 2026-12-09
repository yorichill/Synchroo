import { describe, expect, it } from "vitest";
import { libraryEntries } from "./library";
import { GAMES } from "./games";

describe("libraryEntries", () => {
  it("lists every game, found ones first", () => {
    const entries = libraryEntries(
      [{ game_id: "elden-ring", name: "Elden Ring", install_path: "D:\\ER", launcher: "steam" }],
      {
        steam_found: true,
        account: { steam_id: "1", account_name: "a", persona_name: "A" },
        accounts: [],
        games: [
          { app_id: 1245620, game_id: "elden-ring", name: "Elden Ring", installed: true, in_account: true, install_path: "D:\\ER" },
          { app_id: 367520, game_id: "hollow-knight", name: "Hollow Knight", installed: false, in_account: true, install_path: null },
          { app_id: 1030300, game_id: "silksong", name: "Silksong", installed: false, in_account: false, install_path: null },
        ],
      },
    );
    expect(entries).toHaveLength(Object.keys(GAMES).length);
    expect(entries[0]).toMatchObject({ gameId: "elden-ring", availability: "ready", steamAppId: 1245620 });
    expect(entries[1]).toMatchObject({ gameId: "hollow-knight", availability: "in_account" });
    expect(entries.find((e) => e.gameId === "silksong")).toMatchObject({ availability: "missing", steamAppId: 1030300 });
    expect(entries.find((e) => e.gameId === "ocarina-of-time")).toMatchObject({ availability: "missing", steamAppId: null });
  });

  it("uses the Steam edition the player owns", () => {
    const entries = libraryEntries([], {
      steam_found: true,
      account: null,
      accounts: [],
      games: [
        { app_id: 2561580, game_id: "horizon-zero-dawn", name: "HZD Remastered", installed: false, in_account: false, install_path: null },
        { app_id: 1151640, game_id: "horizon-zero-dawn", name: "HZD Complete Edition", installed: false, in_account: true, install_path: null },
      ],
    });
    expect(entries.find((e) => e.gameId === "horizon-zero-dawn")).toMatchObject({ availability: "in_account", steamAppId: 1151640 });
  });

  it("works without Steam", () => {
    expect(libraryEntries([], null).every((e) => e.availability === "missing")).toBe(true);
  });
});
