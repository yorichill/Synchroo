import { describe, expect, it } from "vitest";
import { Names, normalizeAddress, renderParts } from "./apclient";

describe("normalizeAddress", () => {
  it("adds the scheme and the default port", () => {
    expect(normalizeAddress("192.168.1.20")).toBe("ws://192.168.1.20:38281");
    expect(normalizeAddress(" host:1234 ")).toBe("ws://host:1234");
    expect(normalizeAddress("wss://archipelago.gg:38281")).toBe("wss://archipelago.gg:38281");
    expect(normalizeAddress("")).toBe("");
  });
});

describe("renderParts", () => {
  it("resolves players, items and locations by game", () => {
    const names = new Names();
    names.add("Hollow Knight", { item_name_to_id: { "Mantis Claw": 11 }, location_name_to_id: { Chest: 7 } });
    names.add("Elden Ring", { item_name_to_id: { "Rold Medallion": 3 }, location_name_to_id: { Gate: 8 } });
    const players = [
      { slot: 1, name: "Alice", game: "Hollow Knight" },
      { slot: 2, name: "Bob", game: "Elden Ring" },
    ];
    const text = renderParts(
      [
        { type: "player_id", text: "2" },
        { text: " sent " },
        { type: "item_id", text: "11", player: 1 },
        { text: " to " },
        { type: "player_id", text: "1" },
        { text: " (" },
        { type: "location_id", text: "8", player: 2 },
        { text: ")" },
      ],
      players,
      names,
    );
    expect(text).toBe("Bob sent Mantis Claw to Alice (Gate)");
    expect(renderParts([{ type: "item_id", text: "99", player: 1 }], players, names)).toBe("Objet 99");
  });
});
