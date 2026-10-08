import { invoke } from "@tauri-apps/api/core";

/** Identité du cœur Rust, telle que renvoyée par la commande `app_info`. */
export interface AppInfo {
  core_name: string;
  core_version: string;
}

/** Résultat d'un appel au cœur : les erreurs remontent en valeur, jamais en exception. */
export type Result<T> = { ok: true; value: T } | { ok: false; error: string };

/** Demande au cœur son identité ; renvoie l'erreur au lieu de la lancer. */
export async function fetchAppInfo(): Promise<Result<AppInfo>> {
  try {
    return { ok: true, value: await invoke<AppInfo>("app_info") };
  } catch (error) {
    return { ok: false, error: String(error) };
  }
}
