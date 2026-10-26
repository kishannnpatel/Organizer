/** État d'un papier d'après sa date d'expiration (« 2031-03-12 »). */
export type PaperState = "expired" | "soon" | "ok";

/** Au-delà de six mois, rien ne presse ; en deçà, les rendez-vous se prennent maintenant. */
export const SOON_DAYS = 183;

/** Jours entre aujourd'hui (minuit, heure locale) et la date ISO ; négatif si elle est passée. */
export function daysUntil(iso: string, today: Date = new Date()): number {
  const [y = 1970, m = 1, d = 1] = iso.split("-").map(Number);
  const target = new Date(y, m - 1, d);
  const start = new Date(today.getFullYear(), today.getMonth(), today.getDate());
  return Math.round((target.getTime() - start.getTime()) / 86_400_000);
}

/** Expiré (le jour même compris), bientôt (moins de six mois) ou valable. */
export function paperState(iso: string, today: Date = new Date()): PaperState {
  const days = daysUntil(iso, today);
  if (days <= 0) return "expired";
  return days <= SOON_DAYS ? "soon" : "ok";
}

/** Nombre de papiers expirés ou qui expirent bientôt. */
export function dueCount(papers: { expires: string | null }[], today: Date = new Date()): number {
  return papers.filter((p) => p.expires !== null && paperState(p.expires, today) !== "ok").length;
}
