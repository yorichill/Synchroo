import { describe, expect, it } from "vitest";
import { parseSeed, randomSeed, shareAddress } from "./api";

describe("seeds", () => {
  it("parses typed seeds", () => {
    expect(parseSeed(" 4242 ")).toBe(4242);
    expect(parseSeed("12a")).toBeNull();
    expect(parseSeed("")).toBeNull();
    expect(parseSeed("99999999999999999")).toBeNull();
  });
  it("draws safe integers", () => {
    for (let i = 0; i < 50; i++) expect(Number.isSafeInteger(randomSeed())).toBe(true);
  });
});

describe("shareAddress", () => {
  it("prefers the local IP", () => {
    expect(shareAddress("192.168.1.20", 38281)).toBe("192.168.1.20:38281");
    expect(shareAddress(null, 1234)).toBe("localhost:1234");
  });
});
