import { describe, expect, it } from "vitest";
import { errorMessage, formatTime, playerStatus, progressPercent } from "./session";

describe("playerStatus", () => {
  it("maps Archipelago client status and connection", () => {
    expect(playerStatus({ status: 0, connected: false })).toBe("waiting");
    expect(playerStatus({ status: 5, connected: true })).toBe("connected");
    expect(playerStatus({ status: 20, connected: true })).toBe("playing");
    expect(playerStatus({ status: 20, connected: false })).toBe("offline");
    expect(playerStatus({ status: 30, connected: false })).toBe("goal");
  });
});

describe("helpers", () => {
  it("formats times as HH:MM:SS", () => {
    expect(formatTime(0)).toMatch(/^\d\d:\d\d:\d\d$/);
  });

  it("computes progress safely", () => {
    expect(progressPercent({ checked: 0, total_locations: 0 })).toBe(0);
    expect(progressPercent({ checked: 50, total_locations: 203 })).toBe(25);
  });

  it("reads Tauri errors", () => {
    expect(errorMessage("port busy")).toBe("port busy");
    expect(errorMessage(new Error("x"))).toBe("x");
    expect(errorMessage(42)).toBe("Erreur inconnue");
  });
});
