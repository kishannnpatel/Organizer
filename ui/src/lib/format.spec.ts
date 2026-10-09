import { describe, expect, it } from "vitest";

import { formatSize, groupBy, plural } from "./format";

describe("format", () => {
  it("affiche des tailles calculées, jamais inventées", () => {
    expect(formatSize(0)).toBe("0 o");
    expect(formatSize(1536)).toBe("1,5 Ko");
    expect(formatSize(5 * 1024 ** 3)).toBe("5,0 Go");
    expect(formatSize(Number.NaN)).toBe("-");
    expect(formatSize(-1)).toBe("-");
  });

  it("accorde au pluriel", () => {
    expect(plural(1, "fichier")).toBe("1 fichier");
    expect(plural(2, "fichier")).toBe("2 fichiers");
    expect(plural(0, "fichier rangé", "fichiers rangés")).toBe("0 fichiers rangés");
  });

  it("regroupe en gardant l'ordre d'apparition", () => {
    expect(groupBy(["b1", "a1", "b2"], (s) => s[0] ?? "")).toEqual([
      ["b", ["b1", "b2"]],
      ["a", ["a1"]],
    ]);
  });
});
