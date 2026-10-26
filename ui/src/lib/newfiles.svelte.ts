/**
 * Surveillance des nouveaux fichiers. L'état vit ici et non dans la page : en changeant de
 * page, on ne perd ni les fichiers arrivés ni le fait que la surveillance tourne (le cœur,
 * lui, continue de surveiller et de notifier).
 */
import { listen } from "@tauri-apps/api/event";
import type { NewFile } from "./api";

/** Surveillance en cours (dossier tel que saisi) et fichiers arrivés, pas encore traités. */
export const watching = $state<{ active: boolean; root: string; arrived: NewFile[] }>({
  active: false,
  root: "",
  arrived: [],
});

let listening = false;

/** Écoute, une seule fois pour toute l'application, les fichiers signalés par le cœur. */
export function listenForNewFiles(): void {
  if (listening) return;
  listening = true;
  listen<NewFile[]>("nouveaux-fichiers", (event) => {
    if (!watching.active) return;
    const fresh = event.payload.filter((f) => !watching.arrived.some((a) => a.path === f.path));
    watching.arrived = [...watching.arrived, ...fresh];
  }).catch(() => {
    listening = false;
  });
}
