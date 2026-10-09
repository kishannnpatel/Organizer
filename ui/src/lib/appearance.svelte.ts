/**
 * Apparence choisie par l'utilisateur : thème, couleur principale, police, taille du texte.
 * Appliquée par des attributs sur <html> (voir tokens.css) et retenue sur cet ordinateur.
 */

export type Theme = "systeme" | "clair" | "sombre";
export type Accent = "cobalt" | "emeraude" | "violet" | "ambre" | "rose" | "graphite";
export type Font = "defaut" | "systeme" | "arrondie" | "empattements" | "lisible" | "avenir" | "machine";
export type Size = "petit" | "normal" | "grand" | "tres-grand";

export interface Appearance {
  theme: Theme;
  accent: Accent;
  font: Font;
  size: Size;
}

const KEY = "organizer-apparence";
const DEFAULTS: Appearance = { theme: "systeme", accent: "cobalt", font: "defaut", size: "normal" };

function load(): Appearance {
  try {
    const saved = JSON.parse(globalThis.localStorage?.getItem(KEY) ?? "{}") as Partial<Appearance>;
    return { ...DEFAULTS, ...saved };
  } catch {
    return { ...DEFAULTS };
  }
}

/** Apparence courante (réactive). */
export const appearance = $state<Appearance>(load());

/** Pose les attributs sur <html> ; une valeur par défaut retire l'attribut. */
export function applyAppearance(): void {
  if (typeof document === "undefined") return;
  const root = document.documentElement;
  const set = (name: string, value: string, fallback: string) => {
    if (value === fallback) root.removeAttribute(name);
    else root.setAttribute(name, value);
  };
  set("data-theme", appearance.theme, "systeme");
  set("data-accent", appearance.accent, "cobalt");
  set("data-font", appearance.font, "defaut");
  set("data-size", appearance.size, "normal");
}

/** Change un réglage, l'applique et le retient. */
export function setAppearance<K extends keyof Appearance>(key: K, value: Appearance[K]): void {
  appearance[key] = value;
  applyAppearance();
  try {
    globalThis.localStorage?.setItem(KEY, JSON.stringify(appearance));
  } catch {
    // Stockage indisponible : le réglage vaut pour cette session.
  }
}

/** Revient aux réglages d'origine. */
export function resetAppearance(): void {
  (Object.keys(DEFAULTS) as (keyof Appearance)[]).forEach((key) => setAppearance(key, DEFAULTS[key]));
}
