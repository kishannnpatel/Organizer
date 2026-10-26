import { pl, t } from "./i18n.svelte";

/**
 * Ce qu'une annulation a fait, en une phrase : éléments revenus à leur place et fichiers créés
 * par l'action (copies, archives) mis à la corbeille.
 */
export function undoneSummary(moved: number, removed: number): string {
  const parts = [
    moved > 0 ? t(moved === 1 ? "{n} à sa place" : "{n} à leur place", { n: pl(moved, "élément revenu", "éléments revenus") }) : "",
    removed > 0 ? pl(removed, "fichier créé mis à la corbeille", "fichiers créés mis à la corbeille") : "",
  ].filter(Boolean);
  return parts.length > 0 ? parts.join(" · ") : t("rien à remettre");
}
