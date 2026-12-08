import { existsSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { GAMES } from "./games";

const CONFIGS_DIR = resolve(__dirname, "../../../../packages/game-configs");

describe("GAMES catalogue", () => {
  it("has a game-config for every game shown in the launcher", () => {
    for (const id of Object.keys(GAMES)) {
      expect(existsSync(resolve(CONFIGS_DIR, id, "config.yml")), id).toBe(true);
    }
  });

  it("gives every game a short label", () => {
    for (const meta of Object.values(GAMES)) {
      expect(meta.short.length).toBeGreaterThan(0);
    }
  });
});
