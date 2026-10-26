import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
const open = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => undefined) }));

import App from "./App.svelte";

let app: ReturnType<typeof mount> | undefined;

async function settle() {
  for (let i = 0; i < 5; i += 1) {
    await tick();
    await Promise.resolve();
  }
  flushSync();
}

async function render(): Promise<HTMLElement> {
  const target = document.createElement("div");
  document.body.append(target);
  app = mount(App, { target });
  await settle();
  return target;
}

function button(view: HTMLElement, text: string): HTMLButtonElement {
  const found = [...view.querySelectorAll("button")].find((b) => b.textContent?.includes(text));
  if (!found) throw new Error(`bouton « ${text} » introuvable`);
  return found;
}

const PREVIEW = {
  id: 7,
  root: "/tmp/desordre",
  moves: [
    { index: 0, stage: "règle", from: "facture.pdf", to: "Factures/facture.pdf", folder: "Factures", why: "règle", size: 1200 },
    { index: 1, stage: "règle", from: "photo.jpg", to: "Images/photo.jpg", folder: "Images", why: "règle", size: 3000 },
  ],
  blocked: [],
  skipped: [{ path: "mon-site", detail: "dépôt git" }],
};

const NO_RECOVERY = { journal_error: null, recovered: [], attention: [] };

function backend(overrides: Record<string, unknown> = {}) {
  invoke.mockImplementation(async (command: string) => {
    if (command in overrides) {
      const value = overrides[command];
      if (value instanceof Error) throw value.message;
      return value;
    }
    switch (command) {
      case "startup":
        return NO_RECOVERY;
      case "preview":
        return PREVIEW;
      case "apply":
        return {
          root: "/tmp/demo",
          moved: [{ path: "facture.pdf", detail: "Factures/facture.pdf" }],
          failed: [],
          refused: [],
          left: [{ path: "Calculette.app", detail: "application : Organizer ne déplace jamais une application, elle reste ici" }],
          kept_dirs: [],
        };
      case "undo":
        return { root: "", moved: [{ path: "a", detail: "b" }], failed: [], refused: [], left: [], kept_dirs: [] };
      default:
        throw `commande inattendue : ${command}`;
    }
  });
}

afterEach(() => {
  if (app) unmount(app);
  document.body.innerHTML = "";
  invoke.mockReset();
  open.mockReset();
});

describe("App", () => {
  it("analyse le dossier choisi et montre l'aperçu avant → après, sans rien appliquer", async () => {
    backend();
    open.mockResolvedValue("/tmp/desordre");
    const view = await render();

    button(view, "Choisir").click();
    await settle();

    expect(invoke).toHaveBeenCalledWith("preview", { root: "/tmp/desordre", recursive: false });
    expect(invoke).not.toHaveBeenCalledWith("apply", expect.anything());
    expect(view.textContent).toContain("Factures/facture.pdf");
    expect(view.textContent).toContain("dépôt git");
  });

  it("n'applique que les lignes laissées cochées", async () => {
    backend();
    const view = await render();
    const input = view.querySelector<HTMLInputElement>("input.path");
    if (!input) throw new Error("champ chemin absent");
    input.value = "/tmp/desordre";
    input.dispatchEvent(new Event("input"));
    await settle();
    button(view, "Aperçu du rangement").click();
    await settle();

    view.querySelector<HTMLInputElement>('input[aria-label="Ranger photo.jpg"]')?.click();
    await settle();
    button(view, "Appliquer (1)").click();
    await settle();

    expect(invoke).toHaveBeenCalledWith("apply", { id: 7, keep: [0], overrides: [] });
    expect(view.textContent).toContain("1 fichier rangé");
    // Le rapport dit où sont les fichiers et où sont restées les applications.
    expect(view.textContent).toContain("Où sont tes fichiers maintenant");
    expect(view.textContent).toContain("Factures/");
    expect(view.textContent).toContain("/tmp/demo/Calculette.app");
    expect(button(view, "Annuler ce rangement")).toBeTruthy();
  });

  it("affiche l'erreur du cœur au lieu de planter (dossier interdit, absent…)", async () => {
    backend({ preview: new Error("/System ne peut pas être organisé : dossier système") });
    const view = await render();
    const input = view.querySelector<HTMLInputElement>("input.path");
    if (!input) throw new Error("champ chemin absent");
    input.value = "/System";
    input.dispatchEvent(new Event("input"));
    await settle();
    button(view, "Aperçu du rangement").click();
    await settle();

    expect(view.querySelector('[role="alert"]')?.textContent).toContain("dossier système");
  });

  it("signale au démarrage un rangement interrompu et terminé proprement", async () => {
    backend({ startup: { journal_error: null, recovered: [{ path: "/a", detail: "/b" }], attention: [] } });
    const view = await render();
    expect(view.textContent).toContain("Un rangement avait été interrompu");
    expect(view.textContent).toContain("1 déplacement terminé");
  });

  it("le bouton Analyser reste inactif tant qu'aucun dossier n'est saisi", async () => {
    backend();
    const view = await render();
    expect(button(view, "Aperçu du rangement").disabled).toBe(true);
  });

  it("le coin « Mon Mac » est toujours visible et ouvre le contrôle du Mac, séparé du rangement", async () => {
    backend({
      mac_glance: {
        celsius: 54.2,
        battery: 81,
        fans: [{ id: 0, actual: 2317, min: 2317, max: 6550, target: null, manual: false }],
        manual: false,
      },
    });
    const view = await render();
    const corner = button(view, "Mon Mac");
    expect(corner.textContent).toContain("54 °C");
    expect(corner.textContent).toMatch(/2\s?317 tr\/min/);
    expect(corner.textContent).toContain("81 %");
    // Le menu de gauche ne parle que des fichiers.
    const menu = view.querySelector('nav[aria-label="Fichiers"]');
    expect(menu?.textContent).not.toContain("Ventilateur");
    corner.click();
    await settle();
    expect(view.querySelector("h1")?.textContent).toBe("Contrôle du Mac");
    expect(view.textContent).toContain("Santé de la machine");
    expect(view.querySelector('input[aria-label="Chemin du dossier"]')).toBeNull();
  });

  it("tout passe en anglais d'un clic, y compris les raisons venues du cœur, et revient en français", async () => {
    backend();
    const view = await render();
    button(view, "EN").click();
    await settle();
    expect(view.querySelector("h1")?.textContent).toBe("Organize a folder");
    expect(view.querySelector('nav[aria-label="Files"]')?.textContent).toContain("Where are my files");
    expect(view.querySelector(".ask-bubble")?.textContent).toContain("Ask the AI");
    const input = view.querySelector<HTMLInputElement>("input.path");
    if (!input) throw new Error("champ absent");
    input.value = "/tmp/desordre";
    input.dispatchEvent(new Event("input"));
    await settle();
    button(view, "Preview").click();
    await settle();
    // « dépôt git », raison renvoyée par le cœur, est traduite.
    expect(view.textContent).toContain("git repository");
    expect(view.textContent).toContain("2 files to organize");
    button(view, "FR").click();
    await settle();
    expect(view.querySelector("h1")?.textContent).toBe("Ranger un dossier");
    expect(view.textContent).toContain("dépôt git");
  });

  it("« Demander à l'IA » est une bulle sur toutes les pages : elle ouvre un panneau latéral (⌘K), la conversation reste", async () => {
    backend({
      assistant_settings: { model: "claude-sonnet-5-5", models: ["claude-sonnet-5-5"], consent: false, key_hint: null, key_from_env: false, key_location: "Trousseau macOS" },
      ask: { text: "Rien trouvé.", engine: "local", note: null, findings: [] },
    });
    const view = await render();
    const panel = view.querySelector<HTMLElement>("#assistant-panel");
    expect(panel?.classList.contains("open")).toBe(false);
    expect(view.querySelector('nav[aria-label="Fichiers"]')?.textContent).not.toContain("Demander à l'IA");
    button(view, "Demander à l'IA").click();
    await settle();
    expect(panel?.classList.contains("open")).toBe(true);
    expect(view.querySelector(".ask-bubble")).toBeNull();
    const input = panel?.querySelector<HTMLInputElement>('input[type="search"]');
    if (!input) throw new Error("champ de question absent");
    input.value = "où est mon devis ?";
    input.dispatchEvent(new Event("input"));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    await settle();
    expect(invoke).toHaveBeenCalledWith("ask", { root: null, question: "où est mon devis ?" });
    // Échap ferme, ⌘K rouvre : la conversation est toujours là.
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await settle();
    expect(panel?.classList.contains("open")).toBe(false);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "k", metaKey: true }));
    await settle();
    expect(panel?.classList.contains("open")).toBe(true);
    expect(panel?.textContent).toContain("où est mon devis ?");
    expect(panel?.textContent).toContain("Rien trouvé.");
  });

  it("ranger : les dossiers habituels encombrés sont suggérés, un clic lance l'aperçu", async () => {
    backend({ tidy_suggestions: [{ path: "/Users/k/Downloads", name: "Downloads", files: 12 }] });
    const view = await render();
    // « Downloads » s'appelle « Téléchargements » dans le Finder en français.
    const chip = button(view, "Ranger Téléchargements");
    expect(chip.textContent).toContain("12 fichiers en vrac");
    chip.click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("preview", { root: "/Users/k/Downloads", recursive: false });
  });

  // Bug : l'interface française affichait « Ranger Desktop », « Desktop, Downloads… ».
  it("les dossiers principaux portent leur nom du Finder, en français comme en anglais", async () => {
    backend({ tidy_suggestions: [{ path: "/Users/k/Desktop", name: "Desktop", files: 3 }] });
    const view = await render();
    expect(view.textContent).toContain("Ranger Bureau");
    button(view, "EN").click();
    await settle();
    expect(view.textContent).toContain("Organize Desktop");
    button(view, "FR").click();
    await settle();
  });
});
