/**
 * Dossier personnel et téléchargements, lus une fois au démarrage : sert à afficher « ~ » à
 * la place du chemin complet et à suggérer le dossier à surveiller.
 */
import { places as fetchPlaces } from "./api";

export const places = $state<{ home: string; downloads: string | null }>({ home: "", downloads: null });

/** Lit les emplacements auprès du cœur (sans effet si l'appel échoue). */
export async function loadPlaces(): Promise<void> {
  const r = await fetchPlaces();
  if (r.ok && r.value) {
    places.home = r.value.home;
    places.downloads = r.value.downloads;
  }
}

/** « /Users/k/Documents/a.pdf » → « ~/Documents/a.pdf ». */
export function tilde(path: string): string {
  const home = places.home;
  if (home && (path === home || path.startsWith(`${home}/`))) return `~${path.slice(home.length)}`;
  return path;
}
