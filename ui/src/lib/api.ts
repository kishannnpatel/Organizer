import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

/** Identité du cœur Rust, telle que renvoyée par la commande `app_info`. */
export interface AppInfo {
  core_name: string;
  core_version: string;
}

/** Un élément affiché : chemin relatif et explication. */
export interface Item {
  path: string;
  detail: string;
}

/** Un déplacement proposé par l'aperçu. */
export interface MoveRow {
  index: number;
  stage: string;
  from: string;
  to: string;
  folder: string;
  why: string;
  size: number;
}

/** Aperçu d'un dossier : rien n'a encore bougé. */
export interface Preview {
  id: number;
  root: string;
  moves: MoveRow[];
  blocked: Item[];
  skipped: Item[];
}

/** Bilan d'un rangement ou d'une annulation, constaté sur le disque. */
export interface Outcome {
  moved: Item[];
  failed: Item[];
  refused: Item[];
  kept_dirs: string[];
}

/** État au démarrage : reprise éventuelle d'un rangement interrompu. */
export interface Startup {
  journal_error: string | null;
  recovered: Item[];
  attention: Item[];
}

/** Résultat d'un appel au cœur : les erreurs remontent en valeur, jamais en exception. */
export type Result<T> = { ok: true; value: T } | { ok: false; error: string };

async function call<T>(command: string, args?: Record<string, unknown>): Promise<Result<T>> {
  try {
    return { ok: true, value: await invoke<T>(command, args) };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
}

/** Demande au cœur son identité. */
export const fetchAppInfo = () => call<AppInfo>("app_info");
/** Reprend un rangement interrompu, s'il y en a un. */
export const startup = () => call<Startup>("startup");
/** Analyse `root` et calcule l'aperçu, sans rien modifier. */
export const preview = (root: string, recursive: boolean) =>
  call<Preview>("preview", { root, recursive });
/** Applique l'aperçu `id`, limité aux lignes `keep`, avec les dossiers corrigés à la main. */
export const apply = (id: number, keep: number[], overrides: [number, string][] = []) =>
  call<Outcome>("apply", { id, keep, overrides });
/** Annule le dernier rangement. */
export const undo = () => call<Outcome>("undo");
/** Crée un dossier de démonstration en désordre et renvoie son chemin. */
export const createDemo = () => call<string>("create_demo");

/** Ouvre le sélecteur de dossier du système ; `null` si l'utilisateur annule. */
export async function pickFolder(): Promise<Result<string | null>> {
  try {
    const chosen = await open({ directory: true, multiple: false, title: "Dossier à ranger" });
    return { ok: true, value: typeof chosen === "string" ? chosen : null };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
}

/** Sous-dossier oublié. */
export interface ForgottenRow {
  path: string;
  last_used: string;
  source: string;
  files: number;
  bytes: number;
  protected: boolean;
}

/** Groupe de doublons exacts. */
export interface DuplicateRow {
  keep: string;
  copies: string[];
  size: number;
}

/** Espace disque mesuré. */
export interface Disk {
  total: number;
  files: number;
  largest_files: [string, number][];
  largest_folders: [string, number][];
  by_type: [string, number][];
}

/** Action demandée sur un élément d'une analyse. */
export interface ActRequest {
  kind: "trash" | "archive" | "move";
  path: string;
  to?: string;
}

/** Bilan d'actions, après revue des politiques. */
export interface ActResult {
  done: Item[];
  failed: Item[];
  refused: Item[];
  needs_second_confirmation: boolean;
}

/** Dossiers dont rien n'a servi depuis `years` ans. */
export const forgotten = (root: string, years: number) =>
  call<ForgottenRow[]>("forgotten", { root, years });
/** Doublons exacts. */
export const duplicates = (root: string) => call<DuplicateRow[]>("duplicates", { root });
/** Documents sensibles qui traînent. */
export const sensitive = (root: string) => call<Item[]>("sensitive", { root });
/** Ce qui occupe la place. */
export const disk = (root: string) => call<Disk>("disk", { root });
/** Recherche par mots. */
export const search = (root: string, query: string) => call<Item[]>("search", { root, query });
/** Exécute des actions (revue des politiques côté cœur). */
export const act = (root: string, actions: ActRequest[], twice: boolean) =>
  call<ActResult>("act", { root, actions, twice });

/** Santé de la machine (lecture seule). */
export interface Health {
  sensors: [string, number][];
  cpu_percent: number;
  memory_used: number;
  memory_total: number;
  top_processes: [string, number][];
  batteries: [number, number, number | null][];
  disks: [string, number, number][];
}

/** Mesure l'état de la machine. */
export const health = () => call<Health>("health");

/** Fichier arrivé dans le dossier surveillé. */
export interface NewFile {
  path: string;
  to: string;
}

/** Surveille les nouveaux fichiers du dossier. */
export const watchStart = (root: string) => call<null>("watch_start", { root });
/** Arrête la surveillance. */
export const watchStop = () => call<null>("watch_stop");

/** Règles « si … alors … » et exemples appris. */
export interface Learning {
  rules: [string | null, string | null, string][];
  examples: [string, string][];
}

/** Ce que l'organisateur a appris. */
export const learningGet = () => call<Learning>("learning_get");
/** Ajoute une règle. */
export const ruleAdd = (nameContains: string, extension: string, folder: string) =>
  call<Learning>("rule_add", {
    nameContains: nameContains.trim() || null,
    extension: extension.trim() || null,
    folder,
  });
/** Retire une règle. */
export const ruleRemove = (index: number) => call<Learning>("rule_remove", { index });
/** Oublie un exemple. */
export const exampleRemove = (index: number) => call<Learning>("example_remove", { index });

/** Bilan d'un mois, calculé à partir du journal. */
export interface Month {
  month: string;
  moved: number;
  trashed: number;
  archived: number;
  undone: number;
}

/** Bilan mois par mois. */
export const summary = () => call<Month[]>("summary");
