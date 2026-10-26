import { describe, expect, it } from "vitest";
import { squarify } from "./treemap";

const W = 1600;
const H = 700;

describe("carte de l'espace", () => {
  it("chaque case a une surface proportionnelle à la taille mesurée, sans déborder ni se chevaucher", () => {
    const sizes = [500, 250, 120, 80, 30, 15, 4, 1];
    const tiles = squarify(sizes, (s) => s, W, H);
    const total = sizes.reduce((a, b) => a + b, 0);
    expect(tiles).toHaveLength(sizes.length);
    for (const tile of tiles) {
      expect((tile.w * tile.h) / (W * H)).toBeCloseTo(tile.item / total, 6);
      expect(tile.x).toBeGreaterThanOrEqual(-1e-9);
      expect(tile.y).toBeGreaterThanOrEqual(-1e-9);
      expect(tile.x + tile.w).toBeLessThanOrEqual(W + 1e-6);
      expect(tile.y + tile.h).toBeLessThanOrEqual(H + 1e-6);
    }
    for (const a of tiles) {
      for (const b of tiles) {
        if (a === b) continue;
        const overlapX = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x);
        const overlapY = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y);
        expect(overlapX <= 1e-6 || overlapY <= 1e-6).toBe(true);
      }
    }
  });

  it("le plus gros élément a la plus grande case, et les cases restent lisibles (pas de lamelles)", () => {
    const tiles = squarify([10, 10, 10, 10, 60], (s) => s, W, H);
    expect(tiles[0]?.item).toBe(60);
    for (const tile of tiles) expect(Math.max(tile.w / tile.h, tile.h / tile.w)).toBeLessThan(4);
  });

  it("une taille nulle ou invalide n'a pas de case ; rien à mesurer, rien à dessiner", () => {
    expect(squarify([0, Number.NaN, -3, 5], (s) => s, W, H).map((t) => t.item)).toEqual([5]);
    expect(squarify([0, 0], (s) => s, W, H)).toEqual([]);
    expect(squarify([], (s: number) => s, W, H)).toEqual([]);
  });
});
