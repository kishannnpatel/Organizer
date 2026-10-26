import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
const listeners = vi.hoisted(() => new Map<string, (e: { payload: unknown }) => void>());
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, cb: (e: { payload: unknown }) => void) => {
    listeners.set(name, cb);
    return () => listeners.delete(name);
  }),
}));

import ActOutcome from "./ActOutcome.svelte";
import AppearanceTab from "./AppearanceTab.svelte";
import PrivacyTab from "./PrivacyTab.svelte";
import Assistant from "./Assistant.svelte";
import Duplicates from "./Duplicates.svelte";
import EmptyFolders from "./EmptyFolders.svelte";
import ManualTrash from "./ManualTrash.svelte";
import { open as pickDialog } from "@tauri-apps/plugin-dialog";
import FansTab from "./FansTab.svelte";
import HistoryTab from "./HistoryTab.svelte";
import DiskUsage from "./DiskUsage.svelte";
import Forgotten from "./Forgotten.svelte";
import HealthTab from "./HealthTab.svelte";
import NewFiles from "./NewFiles.svelte";
import OldDownloads from "./OldDownloads.svelte";
import Backup from "./Backup.svelte";
import CloudOffline from "./CloudOffline.svelte";
import Disks from "./Disks.svelte";
import Papers from "./Papers.svelte";
import Traces from "./Traces.svelte";
import BuildKit from "./BuildKit.svelte";
import WorkSessions from "./WorkSessions.svelte";
import Rules from "./Rules.svelte";
import Search from "./Search.svelte";
import Sensitive from "./Sensitive.svelte";

let app: ReturnType<typeof mount> | undefined;

async function settle() {
  for (let i = 0; i < 6; i += 1) {
    await tick();
    await Promise.resolve();
  }
  flushSync();
}

import type { Component } from "svelte";

async function render(component: Component<{ root: string }>): Promise<HTMLElement> {
  const target = document.createElement("div");
  document.body.append(target);
  app = mount(component, { target, props: { root: "/tmp/demo" } });
  await settle();
  return target;
}

function click(view: HTMLElement, text: string) {
  const found = [...view.querySelectorAll("button")].find((b) => b.textContent?.includes(text));
  if (!found) throw new Error(`bouton « ${text} » introuvable`);
  found.click();
}

/** Aucune version d'un même fichier (la page Doublons la demande aussi). */
const NO_VERSIONS = { root: "/Users/k", scope: ["Desktop"], complete: true, rows: [] };

const DONE = { done: [{ path: "x", detail: "mis à la corbeille" }], failed: [], refused: [], needs_second_confirmation: false };

afterEach(() => {
  if (app) unmount(app);
  document.body.innerHTML = "";
  invoke.mockReset();
});

describe("onglets", () => {
  it("dossiers oubliés : suggestions trouvées seules, archivage proposé ; un dossier protégé ne va jamais à la corbeille", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "forgotten"
        ? {
            root: "/Users/k",
            scope: ["Desktop", "Documents"],
            complete: true,
            rows: [
              { path: "Documents/Vacances 2015", last_used: "2016-08-01", source: "dernière ouverture", files: 120, bytes: 9e8, protected: true },
              { path: "Desktop/Vieux projet", last_used: "2019-01-01", source: "date de modification", files: 3, bytes: 900, protected: false },
            ],
          }
        : DONE,
    );
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Forgotten, { target });
    await settle();
    expect(invoke).toHaveBeenCalledWith("forgotten", { root: null, months: 24 });
    expect(target.textContent).toContain("Bureau, Documents");
    const radios = [...target.querySelectorAll<HTMLInputElement>('input[type="radio"][value="trash"]')];
    expect(radios[0]?.disabled).toBe(true);
    radios[1]?.click();
    await settle();
    click(target, "Appliquer mes choix");
    await settle();
    // La corbeille demande une confirmation avant d'agir.
    expect(invoke).not.toHaveBeenCalledWith("act", expect.anything());
    // Bug : la confirmation annonçait « 2 élément(s) à la corbeille » alors qu'un des deux
    // est seulement archivé.
    expect(target.textContent).toContain("Mettre 1 élément(s) à la corbeille et en archiver 1 ?");
    click(target, "Oui, à la corbeille");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", {
      root: "/Users/k",
      actions: [
        { kind: "archive", path: "Documents/Vacances 2015" },
        { kind: "trash", path: "Desktop/Vieux projet" },
      ],
      twice: false,
    });
    expect(target.textContent).toContain("mis à la corbeille");
  });

  it("doublons : trouvés seuls dans tous les dossiers habituels ; seules les copies cochées partent ; seconde confirmation", async () => {
    invoke.mockImplementation(async (command: string, args: { twice?: boolean }) => {
      if (command === "versions") return NO_VERSIONS;
      if (command === "duplicates")
        return { root: "/Users/k", scope: ["Desktop", "Downloads"], complete: true, rows: [{ keep: "Downloads/a.pdf", copies: ["Desktop/a (copie).pdf", "Desktop/a (2).pdf"], size: 10 }] };
      return args.twice ? DONE : { ...DONE, done: [], needs_second_confirmation: true };
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Duplicates, { target });
    await settle();
    expect(invoke).toHaveBeenCalledWith("duplicates", { root: null });
    target.querySelector<HTMLInputElement>('input[aria-label="Mettre Desktop/a (2).pdf à la corbeille"]')?.click();
    await settle();
    click(target, "Mettre les copies à la corbeille");
    await settle();
    click(target, "Oui, à la corbeille");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("act", { root: "/Users/k", actions: [{ kind: "trash", path: "Desktop/a (copie).pdf" }], twice: false });
    click(target, "Je confirme une seconde fois");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", { root: "/Users/k", actions: [{ kind: "trash", path: "Desktop/a (copie).pdf" }], twice: true });
  });

  // Bug : les copies que les politiques refusent (photo, papier, code, récent) étaient
  // cochées d'office, et « Mettre à la corbeille » finissait en « 0 action effectuée ».
  it("doublons : une copie protégée par les politiques est montrée avec la raison, jamais cochée", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "versions"
        ? NO_VERSIONS
        : command === "duplicates"
        ? {
            root: "/Users/k",
            scope: ["Desktop", "Downloads"],
            complete: true,
            rows: [
              {
                keep: "Documents/a.txt",
                copies: ["Desktop/a (copie).txt", "Downloads/IMG_1.jpg"],
                size: 10,
                refused: [{ path: "Downloads/IMG_1.jpg", detail: "photos ou vidéos personnelles, jamais à la corbeille" }],
              },
            ],
          }
        : DONE,
    );
    const view = await render(Duplicates as never);
    expect(view.textContent).toContain("1 sélectionné(s) sur 1");
    expect(view.textContent).toContain("photos ou vidéos personnelles, jamais à la corbeille");
    expect(view.querySelector<HTMLInputElement>('input[aria-label="Copie protégée : Downloads/IMG_1.jpg"]')?.disabled).toBe(true);
    click(view, "Mettre les copies à la corbeille (1)");
    await settle();
    click(view, "Oui, à la corbeille");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", { root: "/Users/k", actions: [{ kind: "trash", path: "Desktop/a (copie).txt" }], twice: false });
  });

  it("doublons : les versions d'un même fichier sont montrées, rien n'est coché d'office, la plus récente est gardée", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "duplicates") return { root: "/Users/k", scope: ["Downloads"], complete: true, rows: [] };
      if (command === "versions")
        return {
          root: "/Users/k",
          scope: ["Downloads"],
          complete: true,
          rows: [
            {
              newest: { path: "Downloads/devis (1).pdf", modified: "2026-10-01", size: 2048, refused: null },
              older: [
                { path: "Downloads/devis.pdf", modified: "2026-01-02", size: 1024, refused: null },
                { path: "Downloads/devis (2).pdf", modified: "2026-09-30", size: 1024, refused: "modifié il y a moins de 30 jours, jamais à la corbeille" },
              ],
            },
          ],
        };
      return DONE;
    });
    const view = await render(Duplicates as never);
    expect(invoke).toHaveBeenCalledWith("versions", { root: null });
    expect(view.textContent).toContain("Aucun doublon exact.");
    expect(view.textContent).toContain("Versions d'un même fichier : 1 fichier");
    expect(view.textContent).toContain("(la plus récente, 2026-10-01)");
    const trash = [...view.querySelectorAll("button")].find((b) => b.textContent?.includes("Mettre les anciennes versions à la corbeille"));
    expect(trash?.disabled).toBe(true);
    expect(view.querySelector<HTMLInputElement>('input[aria-label="Mettre Downloads/devis (2).pdf à la corbeille"]')?.disabled).toBe(true);
    view.querySelector<HTMLInputElement>('input[aria-label="Mettre Downloads/devis.pdf à la corbeille"]')?.click();
    await settle();
    click(view, "Mettre les anciennes versions à la corbeille (1)");
    await settle();
    click(view, "Oui, à la corbeille");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", { root: "/Users/k", actions: [{ kind: "trash", path: "Downloads/devis.pdf" }], twice: false });
  });

  it("doublons : « Tout désélectionner » puis je coche moi-même la copie à jeter ; « Tout sélectionner » recoche tout", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "versions") return NO_VERSIONS;
      if (command === "duplicates")
        return {
          root: "/Users/k",
          scope: ["Desktop"],
          complete: true,
          rows: [
            { keep: "Downloads/a.pdf", copies: ["Desktop/a (copie).pdf", "Desktop/a (2).pdf"], size: 10 },
            { keep: "Downloads/b.jpg", copies: ["Desktop/b.jpg"], size: 20 },
          ],
        };
      return DONE;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Duplicates, { target });
    await settle();
    expect(target.textContent).toContain("3 sélectionné(s) sur 3");
    click(target, "Tout désélectionner");
    await settle();
    expect(target.textContent).toContain("0 sélectionné(s) sur 3");
    expect([...target.querySelectorAll<HTMLInputElement>('input[type="checkbox"]')].every((c) => !c.checked)).toBe(true);
    target.querySelector<HTMLInputElement>('input[aria-label="Mettre Desktop/b.jpg à la corbeille"]')?.click();
    await settle();
    expect(target.textContent).toContain("1 sélectionné(s) sur 3");
    click(target, "Mettre les copies à la corbeille");
    await settle();
    click(target, "Oui, à la corbeille");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", { root: "/Users/k", actions: [{ kind: "trash", path: "Desktop/b.jpg" }], twice: false });
    click(target, "Tout sélectionner");
    await settle();
    expect(target.textContent).toContain("3 sélectionné(s) sur 3");
  });

  it("vieux téléchargements : installeurs et inachevés cochés d'office, dossiers à choisir, photo gardée par les politiques", async () => {
    const rows = [
      { path: "film.mp4.crdownload", kind: "unfinished", bytes: 700, last_used: "2025-01-02", source: "dernière ouverture", refused: null },
      { path: "installeur.dmg", kind: "installer", bytes: 5000, last_used: "2024-03-01", source: "dernière ouverture", refused: null },
      { path: "Projet", kind: "folder", bytes: 900, last_used: "2024-05-01", source: "dernière ouverture", refused: null },
      { path: "IMG_1.jpg", kind: "other", bytes: 300, last_used: "2024-05-01", source: "dernière ouverture", refused: "photos ou vidéos personnelles, jamais à la corbeille" },
    ];
    invoke.mockImplementation(async (command: string) =>
      command === "old_downloads" ? { root: "/Users/k/Downloads", scope: ["Downloads"], complete: true, rows } : DONE,
    );
    const view = await render(OldDownloads as never);
    expect(invoke).toHaveBeenCalledWith("old_downloads", { months: 3 });
    expect(view.textContent).toContain("Dans Téléchargements.");
    expect(view.textContent).toContain("2 sélectionné(s) sur 3");
    expect(view.textContent).toContain("5,6 Ko récupérables");
    expect(view.querySelector<HTMLInputElement>('input[aria-label="Mettre Projet à la corbeille"]')?.checked).toBe(false);
    expect(view.querySelector<HTMLInputElement>('input[aria-label="Mettre IMG_1.jpg à la corbeille"]')?.disabled).toBe(true);
    expect(view.textContent).toContain("gardé : photos ou vidéos personnelles");
    click(view, "Mettre à la corbeille (2)");
    await settle();
    expect(invoke).not.toHaveBeenCalledWith("act", expect.anything());
    click(view, "Oui, à la corbeille");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", {
      root: "/Users/k/Downloads",
      actions: [
        { kind: "trash", path: "film.mp4.crdownload" },
        { kind: "trash", path: "installeur.dmg" },
      ],
      twice: false,
    });
    const select = view.querySelector<HTMLSelectElement>("select");
    if (!select) throw new Error("seuil introuvable");
    select.value = "12";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("old_downloads", { months: 12 });
  });

  it("reprendre mon travail : séances par jour ; « Tout rouvrir » ouvre chaque document, avec confirmation au-delà de 8", async () => {
    const now = Math.floor(Date.now() / 1000);
    const file = (name: string, at: number) => ({ path: `/Users/k/Documents/Stage/${name}`, shown: `Documents/Stage/${name}`, modified: at });
    const big = Array.from({ length: 9 }, (_, i) => file(`note-${i}.md`, now - 3 * 86_400 + i * 60));
    invoke.mockImplementation(async (command: string) =>
      command === "work_sessions"
        ? {
            root: "/Users/k",
            scope: ["Documents"],
            complete: true,
            rows: [
              { start: now - 3600, end: now - 1800, files: [file("rapport.docx", now - 1800), file("annexes.pdf", now - 3600)] },
              { start: now - 3 * 86_400, end: now - 3 * 86_400 + 480, files: big },
            ],
          }
        : null,
    );
    const view = await render(WorkSessions as never);
    expect(invoke).toHaveBeenCalledWith("work_sessions", { days: 14 });
    expect(view.textContent).toContain("Aujourd'hui");
    expect(view.textContent).toContain("2 fichiers · Documents/Stage");
    expect(view.textContent).toContain("3 autres fichiers");
    click(view, "Tout rouvrir (2)");
    await settle();
    expect(invoke).toHaveBeenCalledWith("open_path", { path: "/Users/k/Documents/Stage/rapport.docx" });
    expect(invoke).toHaveBeenCalledWith("open_path", { path: "/Users/k/Documents/Stage/annexes.pdf" });
    click(view, "Tout rouvrir (9)");
    await settle();
    expect(invoke.mock.calls.filter(([c]) => c === "open_path")).toHaveLength(2);
    click(view, "Oui, tout rouvrir");
    for (let i = 0; i < 4; i += 1) await settle();
    expect(invoke.mock.calls.filter(([c]) => c === "open_path")).toHaveLength(11);
    expect(view.textContent).toContain("Séance rouverte");
  });

  it("constituer un dossier : les plus récents cochés d'office, pièce manquante signalée, copies sur le Bureau, annulables", async () => {
    const found = {
      root: "/Users/k",
      kits: [
        { id: "location", title: "Dossier de location" },
        { id: "sur-mesure", title: "Dossier sur mesure" },
      ],
      id: "location",
      title: "Dossier de location",
      source: "Pièces qu'un bailleur peut demander (décret n° 2015-1437 du 5 novembre 2015).",
      pieces: [
        { id: "identite", label: "Pièce d'identité", hint: "carte d'identité, passeport, permis de conduire ou titre de séjour", wanted: 1, candidates: [{ path: "Documents/Passeport.pdf", modified: "2026-01-10", size: 2048 }] },
        {
          id: "salaires",
          label: "Bulletins de salaire",
          hint: "les 3 derniers",
          wanted: 3,
          candidates: [
            { path: "Downloads/Fiche de paie septembre.pdf", modified: "2026-10-01", size: 1000 },
            { path: "Downloads/Fiche de paie août.pdf", modified: "2026-09-01", size: 1000 },
          ],
        },
        { id: "impots", label: "Avis d'imposition", hint: "le dernier", wanted: 1, candidates: [] },
      ],
    };
    invoke.mockImplementation(async (command: string) => {
      if (command === "kit_find") return found;
      if (command === "kit_build") return { folder: "/Users/k/Desktop/Dossier de location - 2026-10-26", result: { done: [{ path: "Documents/Passeport.pdf", detail: "copié dans Desktop/Dossier de location - 2026-10-26/01 - Pièce d'identité.pdf" }], failed: [], refused: [], needs_second_confirmation: false } };
      return null;
    });
    const view = await render(BuildKit as never);
    expect(invoke).toHaveBeenCalledWith("kit_find", { kit: "location" });
    expect(view.textContent).toContain("décret n° 2015-1437");
    expect(view.textContent).toContain("1 pièce sur 3 complètes · 1 à compléter · 1 introuvable");
    expect(view.textContent).toContain("Introuvable sur ce Mac");
    // Les deux bulletins trouvés sont joints d'office (il en faut 3, on prend tout ce qu'il y a).
    view.querySelector<HTMLInputElement>('input[aria-label="Joindre Downloads/Fiche de paie août.pdf"]')?.click();
    await settle();
    expect(view.textContent).toContain("1 pièce sur 3 complètes · 1 à compléter");
    // Filigrane proposé d'office, avec la démarche et la date ; le texte se complète.
    const text = view.querySelector<HTMLInputElement>('input[aria-label="Texte du filigrane"]');
    if (!text) throw new Error("texte du filigrane introuvable");
    expect(text.value).toMatch(/^Dossier de location - \d{2}\/\d{2}\/\d{4}$/);
    text.value = "Pour l'agence Martin";
    text.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    click(view, "Créer le dossier sur le Bureau (2)");
    await settle();
    expect(invoke).toHaveBeenCalledWith("kit_build", {
      kit: "location",
      picks: [
        ["identite", ["Documents/Passeport.pdf"]],
        ["salaires", ["Downloads/Fiche de paie septembre.pdf"]],
        ["impots", []],
      ],
      watermark: "Pour l'agence Martin",
    });
    expect(view.textContent).toContain("Dossier créé :");
    expect(view.textContent).toContain("Annuler");
    click(view, "Dossier sur mesure");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("kit_find", { kit: "sur-mesure" });
  });

  it("documents sensibles : RIB et autres trouvés seuls, mis à l'abri dans Documents", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "sensitive"
        ? { root: "/Users/k", scope: ["Downloads"], complete: true, rows: [{ path: "Downloads/RIB.pdf", detail: "RIB, d'après le nom du fichier" }] }
        : DONE,
    );
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Sensitive, { target });
    await settle();
    expect(target.textContent).toContain("RIB, d'après le nom du fichier");
    click(target, "Ranger dans");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", {
      root: "/Users/k",
      actions: [{ kind: "move", path: "Downloads/RIB.pdf", to: "Documents/Documents sensibles/RIB.pdf" }],
      twice: false,
    });
  });

  it("espace disque : mesuré tout seul dans le dossier personnel ; un clic descend dans un dossier", async () => {
    invoke.mockImplementation(async (command: string, args: { path?: string | null }) => {
      if (command === "space")
        return args.path === "/Users/k/Movies"
          ? { path: "/Users/k/Movies", parent: "/Users/k", home: "/Users/k", total: 2048, complete: true, entries: [{ name: "film.mov", path: "/Users/k/Movies/film.mov", bytes: 2048, files: 1, is_dir: false, hidden: false, complete: true, protected: false }] }
          : {
              path: "/Users/k",
              parent: "/Users",
              home: "/Users/k",
              total: 4096,
              complete: true,
              entries: [
                { name: "Movies", path: "/Users/k/Movies", bytes: 2048, files: 1, is_dir: true, hidden: false, complete: true, protected: false },
                { name: ".cache", path: "/Users/k/.cache", bytes: 1024, files: 3, is_dir: true, hidden: true, complete: true, protected: false },
                { name: "Library", path: "/Users/k/Library", bytes: 0, files: 0, is_dir: true, hidden: false, complete: true, protected: true },
              ],
            };
      return { total: 2048, files: 1, largest_files: [["film.mov", 2048]], largest_folders: [], by_type: [["Vidéos", 2048]] };
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(DiskUsage, { target });
    await settle();
    expect(invoke).toHaveBeenCalledWith("space", { path: null });
    expect(target.textContent).toContain("4,0 Ko");
    expect(target.textContent).toContain("caché");
    expect(target.textContent).toContain("non mesuré");
    click(target, "Movies/");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("space", { path: "/Users/k/Movies" });
    expect(target.textContent).toContain("film.mov");
    click(target, "Détail par type et plus gros fichiers");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("disk", { root: "/Users/k/Movies" });
    expect(target.textContent).toContain("2,0 Ko mesurés");
  });

  it("espace disque : la carte donne à chaque élément une case proportionnelle ; un dossier s'ouvre, un fichier se montre", async () => {
    const home = {
      path: "/Users/k",
      parent: "/Users",
      home: "/Users/k",
      total: 4000,
      complete: true,
      entries: [
        { name: "Movies", path: "/Users/k/Movies", bytes: 3000, files: 2, is_dir: true, hidden: false, complete: true, protected: false },
        { name: "photo.jpg", path: "/Users/k/photo.jpg", bytes: 1000, files: 1, is_dir: false, hidden: false, complete: true, protected: false },
        { name: "Library", path: "/Users/k/Library", bytes: 0, files: 0, is_dir: true, hidden: false, complete: true, protected: true },
      ],
    };
    invoke.mockImplementation(async (command: string) => (command === "space" ? home : null));
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(DiskUsage, { target });
    await settle();
    const tiles = [...target.querySelectorAll<HTMLButtonElement>(".map .tile")];
    // Une case par élément mesuré : la Bibliothèque protégée n'est pas mesurée, donc pas dessinée.
    expect(tiles.map((b) => b.getAttribute("aria-label"))).toEqual(["Movies/ · 2,9 Ko", "photo.jpg · 1000 o"]);
    const area = (b: HTMLButtonElement) => parseFloat(b.style.width) * parseFloat(b.style.height);
    expect(area(tiles[0] as HTMLButtonElement) / area(tiles[1] as HTMLButtonElement)).toBeCloseTo(3, 5);
    tiles[1]?.click();
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("reveal", { path: "/Users/k/photo.jpg" });
    tiles[0]?.click();
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("space", { path: "/Users/k/Movies" });
  });

  it("espace disque : « Données système » mesurées à la demande, avec ce que macOS refuse et comment réduire", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "space") return { path: "/Users/k", parent: "/Users", home: "/Users/k", total: 0, complete: true, entries: [] };
      if (command === "system_data")
        return {
          places: [
            { id: "caches", label: "Caches des applications", path: "~/Library/Caches", bytes: 5 * 1024 * 1024, files: 300, complete: true, advice: "Les applications et macOS les recréent et les vident d'eux-mêmes quand la place manque." },
            { id: "ios", label: "Sauvegardes d'iPhone et d'iPad", path: "~/Library/Application Support/MobileSync/Backup", bytes: null, files: null, complete: true, advice: "Finder › ton appareil › Gérer les sauvegardes : celles des anciens appareils peuvent partir." },
          ],
          snapshots: 2,
        };
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(DiskUsage, { target });
    await settle();
    expect(invoke).not.toHaveBeenCalledWith("system_data", undefined);
    click(target, "Mesurer");
    await settle();
    expect(target.textContent).toContain("Caches des applications");
    expect(target.textContent).toContain("5,0 Mo");
    expect(target.textContent).toContain("accès refusé par macOS");
    expect(target.textContent).toContain("Accès complet au disque");
    expect(target.textContent).toContain("2 instantanés");
  });

  it("recherche : dans les dossiers habituels par défaut ; erreur affichée si le cœur refuse", async () => {
    invoke.mockResolvedValueOnce({ root: "/Users/k", scope: ["Documents"], complete: true, rows: [{ path: "Documents/Facture EDF.pdf", detail: "pertinence 5" }] });
    const view = document.createElement("div");
    document.body.append(view);
    app = mount(Search, { target: view });
    await settle();
    const input = view.querySelector<HTMLInputElement>('input[type="search"]');
    if (!input) throw new Error("champ absent");
    input.value = "facture";
    input.dispatchEvent(new Event("input"));
    await settle();
    click(view, "Chercher");
    await settle();
    expect(invoke).toHaveBeenCalledWith("search", { root: null, query: "facture" });
    expect(view.textContent).toContain("Documents/Facture EDF.pdf");
    invoke.mockRejectedValue("Dossier introuvable : No such file");
    click(view, "Chercher");
    await settle();
    expect(view.querySelector('[role="alert"]')?.textContent).toContain("introuvable");
  });

  it("recherche par site d'origine : le fichier téléchargé sur le site de la CAF", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "search_origin"
        ? { root: "/Users/k", scope: [], complete: true, rows: [{ path: "/Users/k/Downloads/attestation.pdf", detail: "téléchargé depuis https://wwwd.caf.fr/attestation" }] }
        : null,
    );
    const view = document.createElement("div");
    document.body.append(view);
    app = mount(Search, { target: view });
    await settle();
    click(view, "Par site d'origine");
    await settle();
    const input = view.querySelector<HTMLInputElement>('input[aria-label="Site d\'origine"]');
    if (!input) throw new Error("champ absent");
    input.value = "caf";
    input.dispatchEvent(new Event("input"));
    await settle();
    click(view, "Chercher");
    await settle();
    expect(invoke).toHaveBeenCalledWith("search_origin", { site: "caf" });
    expect(view.textContent).toContain("téléchargé depuis https://wwwd.caf.fr/attestation");
  });

  it("ce que tu perdrais demain : sans Time Machine, les fichiers hors iCloud ; la liste avant de vendre le Mac", async () => {
    const now = Math.floor(Date.now() / 1000);
    invoke.mockImplementation(async (command: string) =>
      command === "backup_status"
        ? {
            destinations: [],
            last_backup: null,
            in_icloud: ["Desktop", "Documents"],
            count: 2,
            bytes: 3072,
            folders: [{ name: "Downloads", count: 2, bytes: 3072 }],
            recent: [{ path: "/Users/k/Downloads/rapport-stage.pdf", shown: "Downloads/rapport-stage.pdf", modified: now, size: 2048 }],
            complete: true,
          }
        : null,
    );
    let went = "";
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Backup, { target, props: { ongo: (page: string) => (went = page) } });
    await settle();
    expect(target.textContent).toContain("Pas configuré");
    expect(target.textContent).toContain("Synchronisés avec iCloud : Bureau, Documents.");
    expect(target.textContent).toContain("tu perdrais 2 fichiers (3,0 Ko)");
    expect(target.textContent).toContain("Downloads/rapport-stage.pdf");
    expect(target.textContent).toContain("Effacer contenu et réglages");
    click(target, "Les voir");
    expect(went).toBe("sensibles");
  });

  it("icloud sur ce Mac : ce qui n'est que dans le cloud, rien de coché d'office ; téléchargement des fichiers choisis", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "icloud_status"
        ? {
            places: ["iCloud Drive", "Documents"],
            files: [
              { path: "/k/L/iCloud/Cours/chapitre1.pdf", shown: "iCloud Drive/Cours/chapitre1.pdf", size: 2048 },
              { path: "/k/Documents/these.pdf", shown: "Documents/these.pdf", size: 1024 },
            ],
            bytes: 3072,
            complete: true,
          }
        : command === "icloud_download"
          ? { started: [{ path: "Documents/these.pdf", detail: "téléchargement demandé" }], failed: [] }
          : null,
    );
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(CloudOffline, { target });
    await settle();
    expect(target.textContent).toContain("2 fichiers (3,0 Ko) ne sont que dans iCloud");
    expect(target.textContent).toContain("0 sélectionné(s) sur 2");
    target.querySelector<HTMLInputElement>('input[aria-label="Télécharger Documents/these.pdf"]')?.click();
    await settle();
    click(target, "Télécharger sur ce Mac (1");
    await settle();
    expect(invoke).toHaveBeenCalledWith("icloud_download", { paths: ["/k/Documents/these.pdf"] });
    expect(target.textContent).toContain("Téléchargement demandé pour 1 fichier");
  });

  it("mes disques : cataloguer un disque branché, retrouver un fichier sur un disque débranché, oublier", async () => {
    const usb = { mount: "/Volumes/Photos", name: "Photos", uuid: "U-PHOTOS", protocol: "USB", total: 1e12, catalogued: null };
    const archives = { uuid: "U-ARCH", name: "Archives", at_unix: 1_790_000_000, count: 3, bytes: 4096, complete: true, plugged: false };
    const photos = { uuid: "U-PHOTOS", name: "Photos", at_unix: 1_792_000_000, count: 1, bytes: 10, complete: false, plugged: true };
    invoke.mockImplementation(async (command: string, args?: { uuid?: string; query?: string }) => {
      if (command === "disks_status") return { plugged: [usb], catalogs: [archives] };
      if (command === "disk_catalog") return { plugged: [{ ...usb, catalogued: 1_792_000_000 }], catalogs: [archives, photos] };
      if (command === "disk_forget") return { plugged: [usb], catalogs: [photos].filter((c) => c.uuid !== args?.uuid) };
      if (command === "disk_search")
        return [{ disk: "Archives", uuid: "U-ARCH", path: "Projets/Projet 2023/rapport.pdf", size: 2048, modified: 1_700_000_000, full: null }];
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Disks, { target });
    await settle();
    expect(target.textContent).toContain("Photos");
    expect(target.textContent).toContain("jamais catalogué");
    expect(target.textContent).toContain("débranché");

    click(target, "Cataloguer");
    await settle();
    expect(invoke).toHaveBeenCalledWith("disk_catalog", { uuid: "U-PHOTOS" });
    expect(target.textContent).toContain("Mettre à jour");
    expect(target.textContent).toContain("Catalogue partiel");

    const input = target.querySelector<HTMLInputElement>('input[type="search"]');
    if (!input) throw new Error("champ de recherche introuvable");
    input.value = "projet 2023";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    click(target, "Chercher");
    await settle();
    expect(invoke).toHaveBeenCalledWith("disk_search", { query: "projet 2023" });
    expect(target.textContent).toContain("rapport.pdf");
    expect(target.textContent).toContain("Archives › Projets/Projet 2023");
    expect(target.textContent).toContain("disque débranché");
    expect([...target.querySelectorAll("button")].some((b) => b.textContent === "Montrer")).toBe(false);

    target.querySelector<HTMLButtonElement>('button[aria-label="Oublier le catalogue de Archives"]')?.click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("disk_forget", { uuid: "U-ARCH" });
    expect(target.textContent).not.toContain("rapport.pdf");
  });

  it("mes papiers : première recherche faite d'office, expirée en tête, date corrigée à la main, rappel", async () => {
    const passport = { path: "/k/Documents/passeport.jpg", shown: "Documents/passeport.jpg", kind: "Passeport", expires: "2020-01-10", found: "mrz", read: true };
    const card = { path: "/k/Documents/CNI.pdf", shown: "Documents/CNI.pdf", kind: "Carte d'identité", expires: null, found: null, read: true };
    let due = -1;
    invoke.mockImplementation(async (command: string, args?: { path?: string; date?: string | null }) => {
      if (command === "papers_status") return { at_unix: null, complete: true, papers: [] };
      if (command === "papers_scan") return { at_unix: 1_792_972_800, complete: false, papers: [passport, card] };
      if (command === "paper_set_date") return { at_unix: 1_792_972_800, complete: false, papers: [passport, { ...card, expires: args?.date, found: "typed" }] };
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Papers, { target, props: { onupdate: (n: number) => (due = n) } });
    await settle();
    await settle();
    expect(invoke).toHaveBeenCalledWith("papers_scan", undefined);
    expect(target.textContent).toContain("Expirée depuis le 10 janvier 2020");
    expect(target.textContent).toContain("chiffres de contrôle vérifiés");
    expect(target.textContent).toContain("Date d'expiration non lue");
    expect(target.textContent).toContain("30 par recherche");
    expect(due).toBe(1);

    click(target, "Indiquer la date");
    await settle();
    const input = target.querySelector<HTMLInputElement>('input[type="date"]');
    if (!input) throw new Error("champ de date introuvable");
    input.value = "2099-05-04";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await settle();
    click(target, "Enregistrer");
    await settle();
    expect(invoke).toHaveBeenCalledWith("paper_set_date", { path: "/k/Documents/CNI.pdf", date: "2099-05-04" });
    expect(target.textContent).toContain("Expire le 4 mai 2099");
    expect(target.textContent).toContain("saisie par toi");

    const reminders = [...target.querySelectorAll("button")].filter((b) => b.textContent === "Rappel dans Calendrier");
    expect(reminders).toHaveLength(2);
    reminders[1]?.click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("paper_reminder", { path: "/k/Documents/CNI.pdf" });
    expect(target.textContent).toContain("Rappel ouvert dans Calendrier");
  });

  it("envoyer sans traces : la position GPS est montrée, seuls les fichiers pris en charge sont copiés", async () => {
    vi.mocked(pickDialog).mockResolvedValueOnce(["/k/Pictures/plage.jpg", "/k/Documents/cv.docx", "/k/Documents/notes.txt"]);
    invoke.mockImplementation(async (command: string) => {
      if (command === "traces_inspect")
        return [
          { path: "/k/Pictures/plage.jpg", shown: "Pictures/plage.jpg", found: ["position GPS où la photo a été prise (48.85660, 2.35220)", "appareil : Apple iPhone 15"], error: null },
          { path: "/k/Documents/cv.docx", shown: "Documents/cv.docx", found: ["auteur : Kishan Patel", "société : IUT"], error: null },
          { path: "/k/Documents/notes.txt", shown: "Documents/notes.txt", found: [], error: "format non pris en charge : photos JPEG, PNG et HEIC, PDF, Word, Excel et PowerPoint" },
        ];
      if (command === "traces_clean")
        return { folder: "/k/Desktop/Sans traces - 2026-10-26", result: { done: [{ path: "Pictures/plage.jpg", detail: "copie sans traces : Desktop/Sans traces - 2026-10-26/plage.jpg" }], failed: [], refused: [], needs_second_confirmation: false } };
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Traces, { target });
    await settle();
    click(target, "Choisir des fichiers");
    await settle();
    await settle();
    expect(invoke).toHaveBeenCalledWith("traces_inspect", { paths: ["/k/Pictures/plage.jpg", "/k/Documents/cv.docx", "/k/Documents/notes.txt"] });
    expect(target.querySelector(".gps")?.textContent).toContain("48.85660, 2.35220");
    expect(target.textContent).toContain("société : IUT");
    expect(target.textContent).toContain("1 fichier non pris en charge");
    click(target, "Créer les copies sans traces sur le Bureau (2)");
    await settle();
    expect(invoke).toHaveBeenCalledWith("traces_clean", { paths: ["/k/Pictures/plage.jpg", "/k/Documents/cv.docx"] });
    expect(target.textContent).toContain("copie sans traces");
    expect(target.textContent).toContain("Montrer le dossier");
  });

  it("santé : alerte quand un capteur dépasse le seuil, avec les applications gourmandes", async () => {
    invoke.mockResolvedValue({
      sensors: [["CPU die", 95.2], ["CPU die", 94], ["SSD", 40]],
      cpu_percent: 80,
      memory_used: 8,
      memory_total: 16,
      top_processes: [["rustc", 310]],
      batteries: [[82, 82, 412]],
      disks: [["Macintosh HD", 10, 100], ["Macintosh HD", 10, 100]],
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(HealthTab, { target });
    await settle();
    click(target, "Mesurer maintenant");
    await settle();
    expect(target.querySelector('[role="alert"]')?.textContent).toContain("rustc");
    expect(target.textContent).toContain("santé 82 %");
    expect(target.textContent).toContain("412 cycles");
  });

  it("nouveaux fichiers : un lot arrivé est proposé, rangé seulement sur demande", async () => {
    invoke.mockImplementation(async (command: string) => (command === "act" ? DONE : null));
    const view = await render(NewFiles);
    click(view, "Surveiller ce dossier");
    await settle();
    expect(invoke).toHaveBeenCalledWith("watch_start", { root: "/tmp/demo" });

    listeners.get("nouveaux-fichiers")?.({ payload: [{ path: "facture.pdf", to: "Factures/facture.pdf" }] });
    await settle();
    expect(view.textContent).toContain("1 nouveau fichier");
    expect(invoke).not.toHaveBeenCalledWith("act", expect.anything());

    click(view, "Ranger");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("act", {
      root: "/tmp/demo",
      actions: [{ kind: "move", path: "facture.pdf", to: "Factures/facture.pdf" }],
      twice: false,
    });
    click(view, "Arrêter la surveillance");
    await settle();
  });

  // Bug : en quittant la page, la liste des fichiers arrivés était perdue et la page
  // affichait « Surveiller ce dossier » alors que la surveillance continuait.
  it("nouveaux fichiers : changer de page ne perd ni la surveillance ni les fichiers arrivés", async () => {
    invoke.mockResolvedValue(null);
    const first = await render(NewFiles);
    click(first, "Surveiller ce dossier");
    await settle();
    unmount(app as ReturnType<typeof mount>);
    app = undefined;
    // Un fichier arrive pendant qu'une autre page est affichée.
    listeners.get("nouveaux-fichiers")?.({ payload: [{ path: "photo.jpg", to: "Images/photo.jpg" }] });
    const back = await render(NewFiles);
    expect(back.textContent).toContain("Arrêter la surveillance");
    expect(back.textContent).toContain("Surveillance active : /tmp/demo");
    expect(back.textContent).toContain("1 nouveau fichier");
    click(back, "Arrêter la surveillance");
    await settle();
    expect(invoke).toHaveBeenCalledWith("watch_stop", undefined);
  });

  it("règles : ajout d'une règle et affichage des exemples appris", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "rule_add"
        ? { rules: [["cours", "pdf", "Cours IUT"]], examples: [["releve-banque-mars.pdf", "Banque"]] }
        : { rules: [], examples: [["releve-banque-mars.pdf", "Banque"]] },
    );
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Rules, { target });
    await settle();
    expect(target.textContent).toContain("releve-banque-mars.pdf");
    const inputs = target.querySelectorAll<HTMLInputElement>("input");
    const values = ["cours", "pdf", "Cours IUT"];
    inputs.forEach((input, i) => {
      input.value = values[i] ?? "";
      input.dispatchEvent(new Event("input"));
    });
    await settle();
    click(target, "Ajouter la règle");
    await settle();
    expect(invoke).toHaveBeenCalledWith("rule_add", { nameContains: "cours", extension: "pdf", folder: "Cours IUT" });
    expect(target.textContent).toContain("Cours IUT/");
  });

  it("assistant : une question d'exemple donne une réponse avec les chemins, moteur local par défaut", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "assistant_settings")
        return { model: "claude-sonnet-5-5", models: ["claude-sonnet-5-5"], consent: false, key_hint: null, key_from_env: false, key_location: "Trousseau macOS" };
      if (command === "ask")
        return {
          text: "1 fichier contient « code wifi » :",
          engine: "local",
          note: null,
          findings: [{ path: "/tmp/demo/Notes/maison.txt", name: "maison.txt", detail: "contient : « code wifi : chaton42 »", source: "content" }],
        };
      return null;
    });
    const view = await render(Assistant);
    expect(view.textContent).toContain("rien ne sort de ton ordinateur");
    click(view, "Quel fichier contient « code wifi » ?");
    await settle();
    expect(invoke).toHaveBeenCalledWith("ask", { root: "/tmp/demo", question: "Quel fichier contient « code wifi » ?" });
    expect(view.textContent).toContain("/tmp/demo/Notes/maison.txt");
    expect(view.textContent).toContain("chaton42");
    click(view, "Montrer");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("reveal", { path: "/tmp/demo/Notes/maison.txt" });
  });

  // Bug : l'accord annonçait l'envoi de « courts extraits » à Anthropic ; aucun extrait
  // ne part (la page Confidentialité dit « jamais le contenu d'un fichier »).
  it("assistant : l'accord d'envoi dit exactement ce qui part chez Claude", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "assistant_settings"
        ? { model: "claude-sonnet-5-5", models: ["claude-sonnet-5-5"], consent: false, key_hint: null, key_from_env: false, key_location: "Trousseau macOS" }
        : null,
    );
    const view = await render(Assistant);
    click(view, "Réglages de l'IA");
    await settle();
    expect(view.textContent).toContain("ma question et les chemins des fichiers trouvés");
    expect(view.textContent).toContain("jamais leur contenu");
    expect(view.textContent).not.toContain("extraits");
  });

  it("assistant : sans accord coché, la clé enregistrée n'active pas Claude", async () => {
    invoke.mockImplementation(async (command: string, args: { consent?: boolean; key?: string | null }) => {
      if (command === "assistant_configure")
        return { model: "claude-sonnet-5-5", models: ["claude-sonnet-5-5"], consent: args.consent, key_hint: "…abcd", key_from_env: false, key_location: "Trousseau macOS" };
      return { model: "claude-sonnet-5-5", models: ["claude-sonnet-5-5"], consent: false, key_hint: null, key_from_env: false, key_location: "Trousseau macOS" };
    });
    const view = await render(Assistant);
    click(view, "Réglages de l'IA");
    await settle();
    const key = view.querySelector<HTMLInputElement>('input[type="password"]');
    if (!key) throw new Error("champ de clé absent");
    key.value = "sk-ant-test-0000000000000000abcd";
    key.dispatchEvent(new Event("input"));
    await settle();
    click(view, "Enregistrer");
    await settle();
    expect(invoke).toHaveBeenCalledWith("assistant_configure", {
      model: "claude-sonnet-5-5",
      consent: false,
      key: "sk-ant-test-0000000000000000abcd",
    });
    expect(view.textContent).toContain("Moteur : local");
  });

  it("où sont mes fichiers : applications à part, place actuelle de chaque fichier", async () => {
    invoke.mockResolvedValue({
      moved: [{ name: "facture.pdf", original: "/d/facture.pdf", now: "/d/Factures/facture.pdf", status: "rangé", detail: "rangé le 2026-10-09", date: "2026-10-09", still_there: true }],
      left: [{ name: "Calculette.app", original: "/d/Calculette.app", now: "/d/Calculette.app", status: "laissé en place", detail: "application", date: "2026-10-09", still_there: true }],
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(HistoryTab, { target });
    await settle();
    expect(target.textContent).toContain("Applications (1)");
    expect(target.textContent).toContain("/d/Calculette.app");
    expect(target.textContent).toContain("/d/Factures/facture.pdf");
  });

  it("ventilateur : machine sans ventilateur, message clair et rien à régler", async () => {
    invoke.mockResolvedValue({ fans: [], controllable: false, reason: "Ce Mac n'a pas de ventilateur.", session: false, conflicts: [] });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(FansTab, { target });
    await settle();
    expect(target.textContent).toContain("Ce Mac n'a pas de ventilateur.");
    expect(target.querySelector('input[type="range"]')).toBeNull();
  });

  it("ventilateur : en manuel, un curseur par ventilateur borné au min et au max ; refus si un autre pilote tourne", async () => {
    invoke.mockResolvedValue({
      fans: [
        { id: 0, actual: 2400, min: 1200, max: 6000, target: null, manual: false },
        { id: 1, actual: 2300, min: 1200, max: 5800, target: null, manual: false },
      ],
      controllable: true,
      reason: "Macs Fan Control pilote déjà le ventilateur",
      session: false,
      conflicts: ["Macs Fan Control"],
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(FansTab, { target });
    await settle();
    const manual = target.querySelectorAll<HTMLInputElement>('input[type="radio"]')[1];
    manual?.click();
    await settle();
    const sliders = [...target.querySelectorAll<HTMLInputElement>('input[type="range"]')];
    expect(sliders.map((s) => [s.min, s.max])).toEqual([["1200", "6000"], ["1200", "5800"]]);
    const applyButton = [...target.querySelectorAll("button")].find((b) => b.textContent?.includes("Appliquer cette vitesse"));
    expect(applyButton?.disabled).toBe(true);
  });

  it("dossiers vides : l'app les cherche seule dans le dossier personnel ; décochables, corbeille ; chaque chemin s'ouvre d'un clic", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "empty_folders"
        ? {
            root: "/Users/k",
            complete: true,
            folders: [
              { path: "Bureau/Vide", modified: "2026-10-09" },
              { path: "Documents/Ancien projet/maquettes", modified: "2025-01-02" },
            ],
          }
        : command === "act"
          ? DONE
          : null,
    );
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(EmptyFolders, { target });
    await settle();
    // Aucune recherche à lancer : la page a déjà demandé la liste, sans dossier à choisir.
    expect(invoke).toHaveBeenCalledWith("empty_folders", undefined);
    expect(target.textContent).toContain("Documents/Ancien projet/maquettes/");
    click(target, "Bureau/Vide/");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("open_path", { path: "/Users/k/Bureau/Vide" });
    target.querySelector<HTMLInputElement>('input[aria-label="Mettre Bureau/Vide à la corbeille"]')?.click();
    await settle();
    click(target, "Mettre à la corbeille (1)");
    await settle();
    click(target, "Oui, à la corbeille");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", {
      root: "/Users/k",
      actions: [{ kind: "trash", path: "Documents/Ancien projet/maquettes" }],
      twice: false,
    });
  });

  it("dossiers vides : tout désélectionner, puis choisir soi-même ; rien ne part sans sélection", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "empty_folders"
        ? { root: "/Users/k", complete: true, folders: [{ path: "Desktop/vide", modified: "2024-01" }, { path: "Documents/rien", modified: "2023-05" }] }
        : DONE,
    );
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(EmptyFolders, { target });
    await settle();
    click(target, "Tout désélectionner");
    await settle();
    expect(target.textContent).toContain("0 sélectionné(s) sur 2");
    const trash = [...target.querySelectorAll("button")].find((b) => b.textContent?.includes("Mettre à la corbeille ("));
    expect(trash?.disabled).toBe(true);
    target.querySelector<HTMLInputElement>('input[aria-label="Mettre Documents/rien à la corbeille"]')?.click();
    await settle();
    click(target, "Mettre à la corbeille (1)");
    await settle();
    click(target, "Oui, à la corbeille");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", { root: "/Users/k", actions: [{ kind: "trash", path: "Documents/rien" }], twice: false });
  });

  it("dossiers oubliés : le seuil se règle aussi en mois", async () => {
    invoke.mockResolvedValue({ root: "/Users/k", scope: [], complete: true, rows: [] });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(Forgotten, { target });
    await settle();
    const select = target.querySelector("select");
    if (!select) throw new Error("sélecteur absent");
    expect([...select.options].map((o) => o.textContent)).toEqual(["1 mois", "3 mois", "6 mois", "1 an", "2 ans", "3 ans", "5 ans", "10 ans"]);
    select.value = "3";
    // Un vrai « change » remonte jusqu'à la racine (délégation d'événements de Svelte).
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("forgotten", { root: null, months: 3 });
  });

  it("apparence : thème, couleur, police et taille s'appliquent tout de suite à toute l'app", async () => {
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(AppearanceTab, { target });
    await settle();
    const root = document.documentElement;
    click(target, "Sombre");
    click(target, "Violet");
    click(target, "Très lisible (Verdana)");
    click(target, "Très grand");
    await settle();
    expect([root.dataset.theme, root.dataset.accent, root.dataset.font, root.dataset.size]).toEqual(["sombre", "violet", "lisible", "tres-grand"]);
    expect(target.querySelector('[aria-checked="true"]')?.textContent).toContain("Sombre");
    click(target, "Revenir aux réglages d'origine");
    await settle();
    expect([root.dataset.theme, root.dataset.accent, root.dataset.font, root.dataset.size]).toEqual([undefined, undefined, undefined, undefined]);
  });

  it("après une action de ménage, « Annuler » est sur place : pas besoin de changer de page", async () => {
    invoke.mockResolvedValue({ root: "", moved: [{ path: "/Users/k/Vide", detail: "" }], failed: [], refused: [], left: [], kept_dirs: [] });
    const target = document.createElement("div");
    document.body.append(target);
    let undone = false;
    app = mount(ActOutcome, { target, props: { result: DONE, onundone: () => (undone = true) } });
    await settle();
    click(target, "Annuler");
    await settle();
    expect(invoke).toHaveBeenCalledWith("undo", undefined);
    expect(target.textContent).toContain("1 élément revenu");
    expect(undone).toBe(true);
  });

  // Bug : après « Annuler », l'action suivante affichait « Annulé » et perdait son bouton
  // « Annuler » (l'état restait attaché au composant, pas au résultat).
  it("après une annulation, l'action suivante garde son propre « Annuler »", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "empty_folders"
        ? { root: "/Users/k", complete: true, folders: [{ path: "Desktop/vide", modified: "2024-01" }] }
        : command === "undo"
          ? { root: "", moved: [{ path: "/Users/k/Desktop/vide", detail: "" }], failed: [], refused: [], left: [], kept_dirs: [] }
          : DONE,
    );
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(EmptyFolders, { target });
    await settle();
    const trashAll = async () => {
      click(target, "Mettre à la corbeille (1)");
      await settle();
      click(target, "Oui, à la corbeille");
      await settle();
    };
    await trashAll();
    click(target, "Annuler");
    await settle();
    expect(target.textContent).toContain("Annulé : 1 élément revenu à sa place.");
    await trashAll();
    expect(target.textContent).not.toContain("Annulé");
    expect([...target.querySelectorAll("button")].some((b) => b.textContent === "Annuler")).toBe(true);
  });

  it("annuler un dossier constitué dit combien de copies sont parties à la corbeille", async () => {
    invoke.mockResolvedValue({ root: "", moved: [], failed: [], refused: [], left: [], kept_dirs: [], removed: ["/k/Desktop/D/01 - RIB.pdf", "/k/Desktop/D/02 - Avis.pdf"] });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(ActOutcome, { target, props: { result: DONE } });
    await settle();
    click(target, "Annuler");
    await settle();
    expect(target.textContent).toContain("Annulé : 2 fichiers créés mis à la corbeille.");
  });

  it("corbeille à la main : un dossier choisi, une confirmation, puis la corbeille (annulable)", async () => {
    vi.mocked(pickDialog).mockResolvedValue("/Users/k/Desktop/Vieux projet");
    invoke.mockResolvedValue(DONE);
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(ManualTrash, { target });
    await settle();
    click(target, "Mettre un dossier de mon choix à la corbeille");
    await settle();
    expect(invoke).not.toHaveBeenCalled();
    expect(target.textContent).toContain("Vieux projet");
    click(target, "Oui, à la corbeille");
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", { root: "/Users/k/Desktop", actions: [{ kind: "trash", path: "Vieux projet" }], twice: false });
    expect(target.textContent).toContain("Annuler");
  });

  it("confidentialité : on voit ce qui est gardé ; « Effacer mes données » demande confirmation puis efface", async () => {
    const full = {
      folder: "/Users/k/Library/Application Support/fr.kishanpatel.organizer",
      items: [
        { name: "journal.jsonl", what: "chemins, tailles et dates…", bytes: 2048, present: true },
        { name: "clé Claude (Trousseau macOS)", what: "ta clé d'API, si tu l'as enregistrée", bytes: 0, present: true },
      ],
    };
    const empty = { ...full, items: full.items.map((i) => ({ ...i, bytes: 0, present: false })) };
    invoke.mockImplementation(async (command: string) => (command === "erase_my_data" ? empty : full));
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PrivacyTab, { target });
    await settle();
    expect(target.textContent).toContain("journal.jsonl");
    expect(target.textContent).toContain("2,0 Ko");
    click(target, "Effacer mes données");
    await settle();
    expect(invoke).not.toHaveBeenCalledWith("erase_my_data", undefined);
    click(target, "Oui, tout effacer");
    await settle();
    expect(invoke).toHaveBeenCalledWith("erase_my_data", undefined);
    expect(target.textContent).toContain("Tout est effacé");
  });

  it("confidentialité : si le trousseau refuse, le reste est effacé et on dit quoi faire pour la clé", async () => {
    const full = { folder: "/Users/k/Library/Application Support/fr.kishanpatel.organizer", items: [] };
    const warning =
      "Tout est effacé sauf la clé Claude, que le trousseau n'a pas laissé retirer (trousseau : accès refusé). Plus rien ne part chez Claude (accord retiré). Pour retirer la clé : Trousseaux d'accès, élément « fr.kishanpatel.organizer ».";
    invoke.mockImplementation(async (command: string) => (command === "erase_my_data" ? { ...full, warning } : full));
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PrivacyTab, { target });
    await settle();
    click(target, "Effacer mes données");
    await settle();
    click(target, "Oui, tout effacer");
    await settle();
    expect(target.querySelector('[role="alert"]')?.textContent).toContain("Trousseaux d'accès");
  });
});
