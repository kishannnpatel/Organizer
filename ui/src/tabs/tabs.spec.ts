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

import Duplicates from "./Duplicates.svelte";
import DiskUsage from "./DiskUsage.svelte";
import Forgotten from "./Forgotten.svelte";
import HealthTab from "./HealthTab.svelte";
import NewFiles from "./NewFiles.svelte";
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

const DONE = { done: [{ path: "x", detail: "mis à la corbeille" }], failed: [], refused: [], needs_second_confirmation: false };

afterEach(() => {
  if (app) unmount(app);
  document.body.innerHTML = "";
  invoke.mockReset();
});

describe("onglets", () => {
  it("dossiers oubliés : un dossier protégé ne peut pas être mis à la corbeille", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "forgotten"
        ? [
            { path: "Vacances 2015", last_used: "2016-08-01", source: "dernière ouverture", files: 120, bytes: 9e8, protected: true },
            { path: "Vieux projet", last_used: "2019-01-01", source: "date de modification", files: 3, bytes: 900, protected: false },
          ]
        : DONE,
    );
    const view = await render(Forgotten);
    click(view, "Chercher les dossiers oubliés");
    await settle();

    const radios = [...view.querySelectorAll<HTMLInputElement>('input[type="radio"][value="trash"]')];
    expect(radios[0]?.disabled).toBe(true);
    radios[1]?.click();
    await settle();
    click(view, "Appliquer mes choix");
    await settle();

    expect(invoke).toHaveBeenCalledWith("act", {
      root: "/tmp/demo",
      actions: [
        { kind: "archive", path: "Vacances 2015" },
        { kind: "trash", path: "Vieux projet" },
      ],
      twice: false,
    });
    expect(view.textContent).toContain("mis à la corbeille");
  });

  it("doublons : seules les copies partent, l'original est gardé ; seconde confirmation proposée", async () => {
    invoke.mockImplementation(async (command: string, args: { twice?: boolean }) => {
      if (command === "duplicates") return [{ keep: "a.pdf", copies: ["a (copie).pdf"], size: 10 }];
      return args.twice ? DONE : { ...DONE, done: [], needs_second_confirmation: true };
    });
    const view = await render(Duplicates);
    click(view, "Chercher les doublons");
    await settle();
    click(view, "Mettre les copies à la corbeille");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("act", { root: "/tmp/demo", actions: [{ kind: "trash", path: "a (copie).pdf" }], twice: false });

    click(view, "Je confirme une seconde fois");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("act", { root: "/tmp/demo", actions: [{ kind: "trash", path: "a (copie).pdf" }], twice: true });
  });

  it("documents sensibles : rangés dans « Documents sensibles »", async () => {
    invoke.mockImplementation(async (command: string) =>
      command === "sensitive" ? [{ path: "rib.txt", detail: "IBAN valide" }] : DONE,
    );
    const view = await render(Sensitive);
    click(view, "Chercher les documents sensibles");
    await settle();
    expect(view.textContent).toContain("IBAN valide");
    click(view, "Ranger dans");
    await settle();
    expect(invoke).toHaveBeenLastCalledWith("act", {
      root: "/tmp/demo",
      actions: [{ kind: "move", path: "rib.txt", to: "Documents sensibles/rib.txt" }],
      twice: false,
    });
  });

  it("espace disque : affiche les tailles mesurées", async () => {
    invoke.mockResolvedValue({ total: 2048, files: 2, largest_files: [["a.mov", 2048]], largest_folders: [], by_type: [["Vidéos", 2048]] });
    const view = await render(DiskUsage);
    click(view, "Mesurer l'espace");
    await settle();
    expect(view.textContent).toContain("2,0 Ko mesurés");
  });

  it("recherche : erreur affichée si le cœur refuse", async () => {
    invoke.mockRejectedValue("Dossier introuvable : No such file");
    const view = await render(Search);
    const input = view.querySelector<HTMLInputElement>('input[type="search"]');
    if (!input) throw new Error("champ absent");
    input.value = "facture";
    input.dispatchEvent(new Event("input"));
    await settle();
    click(view, "Chercher");
    await settle();
    expect(view.querySelector('[role="alert"]')?.textContent).toContain("introuvable");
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
});
