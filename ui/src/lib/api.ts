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
/** Applique l'aperçu `id`, limité aux lignes `keep`. */
export const apply = (id: number, keep: number[]) => call<Outcome>("apply", { id, keep });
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
