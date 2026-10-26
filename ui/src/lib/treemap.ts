/** Un rectangle de la carte, dans le repère `width` × `height` donné au calcul. */
export interface Tile<T> {
  item: T;
  x: number;
  y: number;
  w: number;
  h: number;
}

interface Weighted<T> {
  item: T;
  area: number;
}

const sum = <T>(row: Weighted<T>[]) => row.reduce((s, r) => s + r.area, 0);

/** Pire rapport largeur / hauteur d'une rangée posée le long d'un côté de longueur `side`. */
function worst<T>(row: Weighted<T>[], side: number): number {
  const total = sum(row);
  const largest = Math.max(...row.map((r) => r.area));
  const smallest = Math.min(...row.map((r) => r.area));
  return Math.max((side * side * largest) / (total * total), (total * total) / (side * side * smallest));
}

/** Pose une rangée le long du petit côté de `rect` ; rend la place qui reste. */
function place<T>(row: Weighted<T>[], rect: Omit<Tile<T>, "item">, tiles: Tile<T>[]) {
  const total = sum(row);
  if (rect.w >= rect.h) {
    const width = total / rect.h;
    let y = rect.y;
    for (const r of row) {
      const h = r.area / width;
      tiles.push({ item: r.item, x: rect.x, y, w: width, h });
      y += h;
    }
    return { x: rect.x + width, y: rect.y, w: rect.w - width, h: rect.h };
  }
  const height = total / rect.w;
  let x = rect.x;
  for (const r of row) {
    const w = r.area / height;
    tiles.push({ item: r.item, x, y: rect.y, w, h: height });
    x += w;
  }
  return { x: rect.x, y: rect.y + height, w: rect.w, h: rect.h - height };
}

/**
 * Carte proportionnelle (« treemap » carrée, méthode de Bruls, Huizing et van Wijk) : chaque
 * élément reçoit une surface proportionnelle à sa taille mesurée, en rectangles aussi
 * proches du carré que possible. Les tailles nulles ou invalides n'ont pas de case.
 */
export function squarify<T>(items: T[], size: (item: T) => number, width: number, height: number): Tile<T>[] {
  const measured = items
    .map((item) => ({ item, value: size(item) }))
    .filter((e) => Number.isFinite(e.value) && e.value > 0)
    .sort((a, b) => b.value - a.value);
  const total = measured.reduce((s, e) => s + e.value, 0);
  if (total <= 0 || width <= 0 || height <= 0) return [];
  const scale = (width * height) / total;
  const areas = measured.map((e) => ({ item: e.item, area: e.value * scale }));
  const tiles: Tile<T>[] = [];
  let rect = { x: 0, y: 0, w: width, h: height };
  let row: Weighted<T>[] = [];
  let i = 0;
  while (i < areas.length) {
    const next = areas[i];
    if (!next) break;
    const side = Math.min(rect.w, rect.h);
    if (row.length === 0 || worst([...row, next], side) <= worst(row, side)) {
      row.push(next);
      i += 1;
    } else {
      rect = place(row, rect, tiles);
      row = [];
    }
  }
  if (row.length > 0) place(row, rect, tiles);
  return tiles;
}
