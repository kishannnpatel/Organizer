// Espace Photographe : P1 règles d'utilisation, P2 mot de passe et verrou (features/photo.feature).
import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import spec from "../../../docs/SPEC-photo.md?raw";
import rulesRs from "../../../crates/core/src/photo/rules.rs?raw";
import { setLang } from "../lib/i18n.svelte";
import { RULES, RULES_VERSION } from "../lib/photoRules";
import PhotoSpace from "./PhotoSpace.svelte";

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

let app: ReturnType<typeof mount> | undefined;

afterEach(() => {
  if (app) unmount(app);
  app = undefined;
  document.body.innerHTML = "";
  invoke.mockReset();
  listeners.clear();
  setLang("fr");
});

async function settle() {
  for (let i = 0; i < 6; i += 1) {
    await tick();
    await Promise.resolve();
  }
  flushSync();
}

const RULES_NEVER = { version: 1, accepted: null, needs: true };
const RULES_OK = { version: 1, accepted: { version: 1, date: "2026-10-11T14:05:09Z" }, needs: false };
const BASE = { has_password: false, unlocked: false, wait_secs: 0, failures: 0, min_chars: 12, auto_lock_minutes: null };
const NEVER = { ...BASE, rules: RULES_NEVER };
const NO_PASSWORD = { ...BASE, rules: RULES_OK };
const LOCKED = { ...BASE, rules: RULES_OK, has_password: true };
const OPEN = { ...LOCKED, unlocked: true, auto_lock_minutes: 10 };

/** Monte la page ; `answers` donne la réponse de chaque commande (l'état suit les actions). */
async function open(first: object, answers: Record<string, object | Error> = {}, onleave = vi.fn()) {
  let current = first;
  invoke.mockImplementation(async (command: string) => {
    if (command === "photo_status") return current;
    if (command === "photo_rules_accept") {
      current = NO_PASSWORD;
      return RULES_OK;
    }
    const answer = answers[command];
    if (answer instanceof Error) throw answer.message;
    if (answer) current = answer;
    return answer ?? null;
  });
  const target = document.createElement("div");
  document.body.append(target);
  app = mount(PhotoSpace, { target, props: { onleave } });
  await settle();
  return { target, onleave };
}

function button(view: HTMLElement, text: string): HTMLButtonElement {
  const found = [...view.querySelectorAll("button")].find((b) => b.textContent?.trim() === text);
  if (!found) throw new Error(`bouton « ${text} » introuvable`);
  return found;
}

function type(input: HTMLInputElement | undefined, value: string) {
  if (!input) throw new Error("champ introuvable");
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}

/** Simule une vraie mise en page qui défile, puis un défilement jusqu'à `top`. */
function scrollTo(view: HTMLElement, top: number) {
  const box = view.querySelector<HTMLElement>(".text");
  if (!box) throw new Error("texte des règles introuvable");
  Object.defineProperty(box, "scrollHeight", { configurable: true, value: 1200 });
  Object.defineProperty(box, "clientHeight", { configurable: true, value: 400 });
  box.scrollTop = top;
  box.dispatchEvent(new Event("scroll"));
  flushSync();
}

describe("Espace Photographe : règles d'utilisation (P1)", () => {
  it("les règles s'affichent avant le mot de passe, au premier plan", async () => {
    const { target } = await open(NEVER);
    const dialog = target.querySelector('[role="dialog"]');
    expect(dialog?.getAttribute("aria-modal")).toBe("true");
    expect(dialog?.textContent).toContain("Règles d'utilisation de l'Espace Photographe");
    expect(dialog?.querySelectorAll("h3")).toHaveLength(10);
    expect(target.querySelector('input[type="password"]')).toBeNull();
    // Lisible au clavier : le texte prend le focus et peut défiler avec les touches.
    expect(document.activeElement?.classList.contains("text")).toBe(true);
  });

  it("impossible d'accepter sans avoir tout lu", async () => {
    const { target } = await open(NEVER);
    target.querySelector<HTMLInputElement>('input[type="checkbox"]')?.click();
    flushSync();
    expect(button(target, "J'ai lu et j'accepte").disabled).toBe(true);
    scrollTo(target, 300); // à mi-chemin
    expect(button(target, "J'ai lu et j'accepte").disabled).toBe(true);
  });

  it("défiler jusqu'en bas sans cocher ne suffit pas non plus", async () => {
    const { target } = await open(NEVER);
    scrollTo(target, 800);
    expect(button(target, "J'ai lu et j'accepte").disabled).toBe(true);
  });

  it("accepter après lecture complète ouvre l'écran de création du mot de passe", async () => {
    const { target } = await open(NEVER);
    scrollTo(target, 800);
    target.querySelector<HTMLInputElement>('input[type="checkbox"]')?.click();
    flushSync();
    button(target, "J'ai lu et j'accepte").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_rules_accept", { version: RULES_VERSION });
    expect(target.querySelector('[role="dialog"]')).toBeNull();
    expect(target.textContent).toContain("Créer le mot de passe de l'espace");
    expect(target.querySelectorAll('input[type="password"]')).toHaveLength(2);
  });

  it("refuser ramène à Organizer sans rien enregistrer", async () => {
    const { target, onleave } = await open(NEVER);
    button(target, "Refuser").click();
    await settle();
    expect(onleave).toHaveBeenCalledTimes(1);
    expect(invoke).not.toHaveBeenCalledWith("photo_rules_accept", expect.anything());
  });

  it("une nouvelle version des règles est redemandée, même avec un mot de passe", async () => {
    const { target } = await open({ ...LOCKED, rules: { version: 2, accepted: { version: 1, date: "x" }, needs: true } });
    expect(target.querySelector('[role="dialog"]')).not.toBeNull();
    expect(target.querySelector('input[type="password"]')).toBeNull();
  });

  it("les règles restent consultables depuis l'écran du mot de passe", async () => {
    const { target } = await open(LOCKED);
    expect(target.querySelector('[role="dialog"]')).toBeNull();
    button(target, "Règles d'utilisation").click();
    flushSync();
    expect(target.querySelector('[role="dialog"]')?.textContent).toContain("1. À quoi sert cet espace");
    button(target, "Fermer").click();
    flushSync();
    expect(target.querySelector('[role="dialog"]')).toBeNull();
  });

  it("en anglais aussi", async () => {
    setLang("en");
    const { target } = await open(NEVER);
    expect(target.textContent).toContain("Terms of use of the Photographer Space");
    expect(button(target, "I have read and I accept").disabled).toBe(true);
  });
});

describe("Espace Photographe : mot de passe et verrou (P2)", () => {
  it("création : 12 caractères minimum, confirmation identique, et ce que le mot de passe ne protège pas", async () => {
    const { target } = await open(NO_PASSWORD, { photo_create: OPEN });
    expect(target.textContent).toContain("Ce que le mot de passe ne protège pas");
    expect(target.textContent).toContain("FileVault");
    const [first, second] = [...target.querySelectorAll<HTMLInputElement>('input[type="password"]')];
    const create = () => button(target, "Créer le mot de passe");
    type(first, "court");
    type(second, "court");
    expect(create().disabled).toBe(true);
    type(first, "séance-mariage-2026");
    type(second, "séance-mariage-2025");
    expect(create().disabled).toBe(true);
    expect(target.textContent).toContain("Les deux mots de passe ne sont pas identiques.");
    type(second, "séance-mariage-2026");
    expect(create().disabled).toBe(false);
    create().click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_create", { password: "séance-mariage-2026", confirm: "séance-mariage-2026" });
    expect(target.textContent).toContain("Espace déverrouillé");
    // Le mot de passe ne reste pas dans les champs.
    expect([...target.querySelectorAll<HTMLInputElement>("input")].every((i) => i.value !== "séance-mariage-2026")).toBe(true);
  });

  it("verrouillé : mot de passe demandé, aucune miniature, erreur affichée si faux", async () => {
    const { target } = await open(LOCKED, { photo_unlock: new Error("Mot de passe incorrect.") });
    expect(target.textContent).toContain("Espace verrouillé");
    expect(target.querySelector("img")).toBeNull();
    type(target.querySelector<HTMLInputElement>('input[type="password"]') ?? undefined, "pas le bon mot");
    button(target, "Déverrouiller").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_unlock", { password: "pas le bon mot" });
    expect(target.querySelector('[role="alert"]')?.textContent).toContain("Mot de passe incorrect.");
    expect(target.querySelector<HTMLInputElement>('input[type="password"]')?.value).toBe("");
  });

  it("après plusieurs échecs, le bouton attend la fin du délai", async () => {
    const { target } = await open({ ...LOCKED, wait_secs: 8, failures: 5 });
    type(target.querySelector<HTMLInputElement>('input[type="password"]') ?? undefined, "un essai de plus");
    expect(button(target, "Déverrouiller").disabled).toBe(true);
    expect(target.textContent).toContain("réessaie dans 8 s");
  });

  it("déverrouillé : verrouiller maintenant et régler le verrouillage automatique", async () => {
    const { target } = await open(OPEN, { photo_lock: LOCKED, photo_set_auto_lock: { ...OPEN, auto_lock_minutes: 15 } });
    const select = target.querySelector<HTMLSelectElement>("select");
    if (!select) throw new Error("réglage introuvable");
    select.value = "15";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_set_auto_lock", { minutes: 15 });
    button(target, "Verrouiller maintenant").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_lock", undefined);
    expect(target.textContent).toContain("Espace verrouillé");
  });

  it("un verrouillage décidé par Rust (veille, inactivité) referme la page", async () => {
    const { target } = await open(OPEN);
    invoke.mockImplementation(async (command: string) => (command === "photo_status" ? LOCKED : null));
    listeners.get("photo-verrou")?.({ payload: "Espace verrouillé : le Mac s'est mis en veille." });
    await settle();
    expect(target.textContent).toContain("le Mac s'est mis en veille");
    expect(target.querySelector('input[type="password"]')).not.toBeNull();
  });

  it("mot de passe oublié : réinitialiser après confirmation, sans toucher aux photos", async () => {
    const { target } = await open(LOCKED, { photo_reset: NO_PASSWORD });
    button(target, "Mot de passe oublié ?").click();
    flushSync();
    expect(target.textContent).toContain("Tes photos ne sont jamais touchées");
    button(target, "Oui, réinitialiser l'espace").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_reset", undefined);
    expect(target.textContent).toContain("Créer le mot de passe de l'espace");
  });
});

describe("Espace Photographe : texte des règles", () => {
  it("le texte français est celui de la spécification, mot pour mot", () => {
    const fromSpec = [...spec.matchAll(/^\*\*(\d+\. [^*]+)\*\*\n(.+)$/gm)].map(([, title, text]) => ({ title, text }));
    expect(fromSpec).toHaveLength(10);
    expect(RULES.fr.rules).toEqual(fromSpec);
    expect(spec).toContain(`**${RULES.fr.title}**`);
  });

  it("la version affichée est celle que le cœur Rust exige", () => {
    expect(rulesRs).toContain(`pub const CURRENT_VERSION: u32 = ${RULES_VERSION};`);
  });

  it("l'anglais a les mêmes 10 règles", () => {
    expect(RULES.en.rules).toHaveLength(RULES.fr.rules.length);
  });
});

import PhotoImport from "./PhotoImport.svelte";

describe("Espace Photographe : import depuis une carte (P3)", () => {
  const PLAN = {
    source: "/Volumes/SONY",
    dest: "/Users/k/Pictures/Photos",
    to_copy: 210,
    already: 4,
    bytes: 5e9,
    raws: 200,
    images: 0,
    videos: 10,
    folders: ["/Users/k/Pictures/Photos/2026/2026-10-11 Mariage"],
  };
  const REPORT = { copied: 210, bytes: 5e9, already: 4, errors: [], folders: PLAN.folders };

  async function openImport() {
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_cards") return [{ root: "/Volumes/SONY", name: "SONY" }];
      if (command === "photo_import_dest") return PLAN.dest;
      if (command === "photo_import_plan") return PLAN;
      if (command === "photo_import_run") return REPORT;
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PhotoImport, { target });
    await settle();
    return target;
  }

  it("une carte branchée est proposée ; l'aperçu passe avant toute copie", async () => {
    const target = await openImport();
    expect(target.textContent).toContain("SONY");
    type(target.querySelector<HTMLInputElement>('input[type="text"]') ?? undefined, "Mariage");
    button(target, "Préparer l'import").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_import_plan", expect.objectContaining({ source: "/Volumes/SONY", session: "Mariage" }));
    expect(invoke).not.toHaveBeenCalledWith("photo_import_run", expect.anything());
    expect(target.textContent).toContain("210 à copier");
    expect(target.textContent).toContain("200 RAW");
    expect(target.textContent).toContain("4 déjà importés, ignorés.");
  });

  it("importer copie et affiche le bilan ; la carte n'est pas modifiée", async () => {
    const target = await openImport();
    button(target, "Préparer l'import").click();
    await settle();
    button(target, "Importer 210 fichiers").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_import_run", expect.objectContaining({ source: "/Volumes/SONY" }));
    expect(target.textContent).toContain("210 copiés et vérifiés");
    expect(target.textContent).toContain("La carte n'a pas été modifiée");
  });

  it("la progression de la copie s'affiche", async () => {
    const target = await openImport();
    button(target, "Préparer l'import").click();
    await settle();
    invoke.mockImplementation(() => new Promise(() => undefined)); // import en cours
    button(target, "Importer 210 fichiers").click();
    listeners.get("photo-import")?.({ payload: { done: 42, total: 210 } });
    await settle();
    expect(target.textContent).toContain("Copie et vérification : 42 / 210");
  });
});

import PhotoLibrary from "./PhotoLibrary.svelte";

describe("Espace Photographe : lecture rapide d'une séance (P4)", () => {
  const FOLDER = "/Users/k/Pictures/Photos/2026/2026-10-11 Mariage";
  const NONE = { choice: "Undecided", stars: 0, label: null };
  const ITEMS = [
    { path: `${FOLDER}/RAW/DSC00001.ARW`, name: "DSC00001.ARW", kind: "Raw", size: 24e6, modified: 1, members: [`${FOLDER}/RAW/DSC00001.ARW`, `${FOLDER}/JPEG/DSC00001.JPG`], mark: NONE },
    { path: `${FOLDER}/RAW/DSC00002.ARW`, name: "DSC00002.ARW", kind: "Raw", size: 24e6, modified: 2, members: [`${FOLDER}/RAW/DSC00002.ARW`], mark: NONE },
    { path: `${FOLDER}/Vidéos/C0001.MP4`, name: "C0001.MP4", kind: "Video", size: 9e8, modified: 3, members: [`${FOLDER}/Vidéos/C0001.MP4`], mark: NONE },
  ];
  const INFO = { width: 6000, height: 4000, taken: "2026:10:11 15:02:11", camera: "SONY ILCE-7M4", lens: "FE 85mm F1.8", iso: 400, exposure: "1/250 s", f_number: 1.8, focal_mm: 85 };

  async function openLibrary() {
    invoke.mockImplementation(async (command: string, args?: { path?: string }) => {
      if (command === "photo_recent") return [FOLDER];
      if (command === "photo_library") return { folder: FOLDER, items: ITEMS, sessions: [ITEMS.map((i) => i.path)] };
      if (command === "photo_preview") return `data:image/jpeg;base64,${btoa(args?.path ?? "")}`;
      if (command === "photo_info") return INFO;
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PhotoLibrary, { target });
    await settle();
    return target;
  }

  it("une séance récente s'ouvre avec les aperçus intégrés, chargés depuis le cache chiffré", async () => {
    const target = await openLibrary();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_library", { folder: FOLDER });
    const images = [...target.querySelectorAll("img")];
    expect(images).toHaveLength(3);
    expect(images[0]?.getAttribute("src")).toMatch(/^data:image\/jpeg;base64,/);
    // Une vidéo a aussi son image (P12), extraite par le système.
    expect(invoke).toHaveBeenCalledWith("photo_preview", { path: ITEMS[2]?.path, size: "mini" });
    expect(target.textContent).toContain("3 photos");
  });

  function press(target: HTMLElement, key: string, options: KeyboardEventInit = {}) {
    const grid = target.querySelector<HTMLElement>(".grid");
    if (!grid) throw new Error("grille introuvable");
    grid.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, ...options }));
  }

  it("P5 : au clavier, X rejette toute la paire RAW + JPEG puis avance ; rien ne bouge sur le disque", async () => {
    const target = await openLibrary();
    // La paire est une seule photo, signalée « +JPEG ».
    button(target, "2026-10-11 Mariage").click();
    await settle();
    expect(target.textContent).toContain("+JPEG");
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_mark") return { choice: "Reject", stars: 0, label: null };
      if (command === "photo_info") return INFO;
      return null;
    });
    press(target, "x");
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_mark", { folder: FOLDER, members: ITEMS[0]?.members, key: "x" });
    expect(target.querySelector(".tile.rejected")).not.toBeNull();
    // Avance automatique : la photo suivante est maintenant la courante.
    expect(target.querySelectorAll(".tile")[1]?.classList.contains("selected")).toBe(true);
    expect(invoke).not.toHaveBeenCalledWith(expect.stringMatching(/act|trash|move/), expect.anything());
  });

  it("P5 : 4 étoiles et une étiquette de couleur ; le filtre « Rejetées » ne montre que les rejetées", async () => {
    const target = await openLibrary();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    invoke.mockImplementation(async (command: string, args?: { key?: string }) => {
      if (command === "photo_mark") return args?.key === "4" ? { choice: "Undecided", stars: 4, label: null } : { choice: "Undecided", stars: 4, label: "Green" };
      return INFO;
    });
    press(target, "4");
    await settle();
    expect(target.textContent).toContain("★★★★");
    press(target, "8");
    await settle();
    expect(target.querySelector(".dot.label-green")).not.toBeNull();
    button(target, "Rejetées").click();
    await settle();
    expect(target.textContent).toContain("Aucune photo pour ce filtre.");
  });

  it("P5 : Z ouvre la loupe à 100 %, C compare deux photos, Échap referme", async () => {
    const target = await openLibrary();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    press(target, "z");
    await settle();
    expect(target.querySelector('[role="dialog"][aria-label="Loupe"]')).not.toBeNull();
    expect(target.querySelector(".view.actual")).not.toBeNull();
    expect(invoke).toHaveBeenCalledWith("photo_preview", { path: ITEMS[0]?.path, size: "grand" });
    target.querySelector<HTMLElement>('[aria-label="Loupe"]')?.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await settle();
    expect(target.querySelector('[aria-label="Loupe"]')).toBeNull();
    press(target, "c");
    await settle();
    expect(target.querySelectorAll(".compare .view")).toHaveLength(2);
  });

  const ANALYSIS = (score: number, zone = "Face", extra: object = {}) => ({
    width: 1024,
    height: 683,
    sharpness: { score, zone, rect: { x: 400, y: 200, w: 200, h: 200 } },
    faces: zone === "Detailed" ? 0 : 1,
    dhash: 0,
    taken: null,
    exposure: { clipped_high: 0, clipped_low: 0, histogram: Array(64).fill(1 / 64) },
    eyes_closed: false,
    ...extra,
  });

  // Scenarios: Photo vraiment floue ; Jamais de rejet automatique
  it("P7 : l'analyse signale une photo possiblement floue, avec sa raison, sans rien rejeter", async () => {
    const target = await openLibrary();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_analyze")
        return {
          blur_threshold: 15,
          highlight_limit: 0.02,
          shadow_limit: 0.05,
          bursts: [],
          items: [
            { path: ITEMS[0]?.path, analysis: ANALYSIS(12, "Face") },
            { path: ITEMS[1]?.path, analysis: ANALYSIS(74, "Eyes") },
          ],
        };
      if (command === "photo_info") return INFO;
      return null;
    });
    button(target, "Analyser la séance").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_analyze", { folder: FOLDER });
    const badges = [...target.querySelectorAll(".blur")];
    expect(badges).toHaveLength(1);
    expect(badges[0]?.getAttribute("title")).toBe("score de netteté 12, seuil 15, zone : visage");
    // Une suggestion n'est jamais un rejet : aucune marque, aucun déplacement.
    expect(target.querySelector(".tile.rejected")).toBeNull();
    expect(invoke).not.toHaveBeenCalledWith("photo_mark", expect.anything());
    // Le filtre « Possiblement floues » ne garde que la photo floue.
    button(target, "Possiblement floues").click();
    await settle();
    expect(target.querySelectorAll(".tile")).toHaveLength(1);
  });

  // Scenario: Arrière-plan flou volontaire
  it("P7 : un portrait net (score au-dessus du seuil) n'est pas signalé ; le seuil se règle", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_recent") return [FOLDER];
      if (command === "photo_library") return { folder: FOLDER, items: ITEMS, sessions: [ITEMS.map((i) => i.path)] };
      if (command === "photo_analysis") return { blur_threshold: 15, highlight_limit: 0.02, shadow_limit: 0.05, bursts: [], items: [{ path: ITEMS[0]?.path, analysis: ANALYSIS(22, "Face") }] };
      if (command === "photo_set_blur_threshold") return 30;
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PhotoLibrary, { target });
    await settle();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    expect(target.querySelectorAll(".blur")).toHaveLength(0);
    const input = target.querySelector<HTMLInputElement>(".threshold");
    if (!input) throw new Error("seuil introuvable");
    input.value = "30";
    input.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_set_blur_threshold", { threshold: 30 });
    expect(target.querySelectorAll(".blur")).toHaveLength(1);
  });

  it("P8 à P10 : rafale avec la meilleure suggérée, yeux fermés, exposition et histogramme", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_recent") return [FOLDER];
      if (command === "photo_library") return { folder: FOLDER, items: ITEMS, sessions: [ITEMS.map((i) => i.path)] };
      if (command === "photo_analysis")
        return {
          blur_threshold: 15,
          highlight_limit: 0.02,
          shadow_limit: 0.05,
          bursts: [{ members: [ITEMS[0]?.path, ITEMS[1]?.path], best: ITEMS[1]?.path }],
          items: [
            { path: ITEMS[0]?.path, analysis: ANALYSIS(60, "Eyes", { eyes_closed: true, exposure: { clipped_high: 0.031, clipped_low: 0, histogram: Array(64).fill(1 / 64) } }) },
            { path: ITEMS[1]?.path, analysis: ANALYSIS(90, "Eyes") },
          ],
        };
      if (command === "photo_info") return INFO;
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PhotoLibrary, { target });
    await settle();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    expect(target.querySelector(".best")?.textContent).toBe("meilleure");
    expect(target.textContent).toContain("yeux fermés ?");
    expect(target.textContent).toContain("exposition ?");
    target.querySelector<HTMLButtonElement>(".tile")?.click();
    await settle();
    expect(target.textContent).toContain("Rafale de 2 photos ; la meilleure : DSC00002.ARW");
    expect(target.textContent).toMatch(/Possiblement cramée : 3,1 % de pixels à 250 ou plus \(seuil 2 %\)/);
    expect(target.querySelector("svg.histogram")?.querySelectorAll("rect")).toHaveLength(64);
    // Les suggestions ne touchent à aucune marque.
    expect(invoke).not.toHaveBeenCalledWith("photo_mark", expect.anything());
    button(target, "Rafales").click();
    await settle();
    expect(target.querySelectorAll(".tile")).toHaveLength(2);
    button(target, "Yeux fermés").click();
    await settle();
    expect(target.querySelectorAll(".tile")).toHaveLength(1);
  });

  // Scenario: Les RAW ne sont jamais modifiés
  it("P11 : les notes vont dans des XMP après un aperçu, et l'écriture s'annule", async () => {
    const target = await openLibrary();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_xmp_plan") return { creates: 1, updates: 1, files: [] };
      if (command === "photo_xmp_write") return { created: 1, updated: 1, skipped: 0 };
      if (command === "photo_xmp_undo") return 2;
      return null;
    });
    button(target, "Écrire les notes en XMP…").click();
    await settle();
    expect(invoke).not.toHaveBeenCalledWith("photo_xmp_write", expect.anything());
    expect(target.textContent).toContain("1 fichiers XMP à créer, 1 à mettre à jour");
    expect(target.textContent).toContain("les photos ne sont pas modifiées");
    button(target, "Écrire").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_xmp_write", { folder: FOLDER });
    expect(target.textContent).toContain("XMP écrits : 1 créés, 1 mis à jour.");
    button(target, "Annuler l'écriture").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_xmp_undo", undefined);
  });

  it("P12 : vidéos avec durée, aperçu au survol, clip court et doublon signalés", async () => {
    const clip = `${FOLDER}/Vidéos/C0002.MP4`;
    const items = [...ITEMS, { path: clip, name: "C0002.MP4", kind: "Video", size: 9e8, modified: 4, members: [clip], mark: NONE }];
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_recent") return [FOLDER];
      if (command === "photo_library") return { folder: FOLDER, items, sessions: [items.map((i) => i.path)] };
      if (command === "photo_analysis")
        return {
          blur_threshold: 15,
          highlight_limit: 0.02,
          shadow_limit: 0.05,
          bursts: [],
          items: [],
          short_clip_secs: 2,
          videos: {
            [ITEMS[2]?.path ?? ""]: { duration_secs: 26.7, width: 1920, height: 1080, fps: 30, codec: "avc1" },
            [clip]: { duration_secs: 0.8, width: 3840, height: 2160, fps: 50, codec: "hvc1" },
          },
          video_duplicates: [[ITEMS[2]?.path, clip]],
        };
      if (command === "photo_video_frames") return ["data:image/jpeg;base64,AA==", "data:image/jpeg;base64,BB==", "data:image/jpeg;base64,CC==", "data:image/jpeg;base64,DD=="];
      if (command === "photo_preview") return "data:image/jpeg;base64,ZZ==";
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PhotoLibrary, { target });
    await settle();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    await settle();
    expect(target.textContent).toContain("0:26");
    expect(target.textContent).toContain("clip court ?");
    expect(target.querySelectorAll(".blur")).not.toHaveLength(0);
    // Survol : les images de la vidéo défilent.
    const video = target.querySelector<HTMLElement>(".video");
    video?.dispatchEvent(new PointerEvent("pointermove", { clientX: 0, bubbles: true }));
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_video_frames", { path: ITEMS[2]?.path });
    expect(video?.querySelector("img")?.getAttribute("src")).toBe("data:image/jpeg;base64,AA==");
    // Tri par résolution : la vidéo 4K d'abord ; filtre « Clips courts ».
    const sort = target.querySelector<HTMLSelectElement>('select[aria-label="Trier par"]');
    if (!sort) throw new Error("tri introuvable");
    sort.value = "resolution";
    sort.dispatchEvent(new Event("change", { bubbles: true }));
    await settle();
    expect(target.querySelector(".tile .name")?.textContent).toContain("C0002.MP4");
    button(target, "Clips courts").click();
    await settle();
    expect(target.querySelectorAll(".tile")).toHaveLength(1);
    target.querySelector<HTMLButtonElement>(".tile")?.click();
    await settle();
    expect(target.textContent).toContain("Clip très court ? Dure 0,8 s (seuil 2 s)");
    expect(target.textContent).toContain("Identique, octet pour octet, à : C0001.MP4");
  });

  // Scenario: Accepter les suggestions en un lot annulable
  it("P13 : rejets suggérés acceptés en un lot (aperçu d'abord), puis annulés", async () => {
    const target = await openLibrary();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_suggested_rejects") return [{ members: [ITEMS[1]?.path], reasons: ["possiblement floue (score 9, seuil 15)", "yeux fermés ?"] }];
      if (command === "photo_accept_suggestions") return 1;
      if (command === "photo_library") return { folder: FOLDER, items: ITEMS, sessions: [ITEMS.map((i) => i.path)] };
      return null;
    });
    button(target, "Accepter les suggestions…").click();
    await settle();
    expect(invoke).not.toHaveBeenCalledWith("photo_accept_suggestions", expect.anything());
    expect(target.textContent).toContain("1 photos suggérées au rejet");
    expect(target.textContent).toContain("possiblement floue (score 9, seuil 15), yeux fermés ?");
    button(target, "Rejeter ces 1 photos").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_accept_suggestions", { folder: FOLDER });
    button(target, "Annuler ce lot").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_undo_suggestions", { folder: FOLDER });
  });

  it("P13 : les rejetées vont dans Rejetées/ par l'exécuteur habituel (avec leur XMP), annulable", async () => {
    const target = await openLibrary();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_reject_moves")
        return [
          { path: "RAW/DSC00001.ARW", to: "Rejetées/RAW/DSC00001.ARW" },
          { path: "RAW/DSC00001.xmp", to: "Rejetées/RAW/DSC00001.xmp" },
        ];
      if (command === "act") return { done: [{ path: "RAW/DSC00001.ARW", detail: "déplacé" }], failed: [], refused: [], needs_second_confirmation: false };
      if (command === "photo_library") return { folder: FOLDER, items: ITEMS, sessions: [ITEMS.map((i) => i.path)] };
      return null;
    });
    button(target, "Ranger les rejetées…").click();
    await settle();
    expect(target.textContent).toContain("2 fichiers (photos, JPEG et XMP associés) iront dans le dossier Rejetées/");
    button(target, "Déplacer dans Rejetées/").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", {
      root: FOLDER,
      actions: [
        { kind: "move", path: "RAW/DSC00001.ARW", to: "Rejetées/RAW/DSC00001.ARW" },
        { kind: "move", path: "RAW/DSC00001.xmp", to: "Rejetées/RAW/DSC00001.xmp" },
      ],
      twice: false,
    });
  });

  it("P13 : plusieurs séances dans un dossier sont détectées et rangées en dossiers nommés", async () => {
    const day = (iso: string) => Math.floor(new Date(iso).getTime() / 1000);
    const morning = { ...ITEMS[1], path: `${FOLDER}/A.ARW`, name: "A.ARW", members: [`${FOLDER}/A.ARW`], modified: day("2026-10-11T09:00:00") };
    const evening = { ...ITEMS[1], path: `${FOLDER}/B.ARW`, name: "B.ARW", members: [`${FOLDER}/B.ARW`], modified: day("2026-10-11T19:00:00") };
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_recent") return [FOLDER];
      if (command === "photo_library") return { folder: FOLDER, items: [morning, evening], sessions: [[morning.path], [evening.path]] };
      if (command === "act") return { done: [], failed: [], refused: [], needs_second_confirmation: false };
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PhotoLibrary, { target });
    await settle();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    expect(target.textContent).toContain("2 séances détectées dans ce dossier");
    const names = [...target.querySelectorAll<HTMLInputElement>(".session-name")];
    type(names[0], "Cérémonie");
    type(names[1], "Soirée");
    button(target, "Ranger en dossiers de séance").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("act", {
      root: FOLDER,
      actions: [
        { kind: "move", path: "A.ARW", to: "2026-10-11 Cérémonie/A.ARW" },
        { kind: "move", path: "B.ARW", to: "2026-10-11 Soirée/B.ARW" },
      ],
      twice: false,
    });
  });

  it("P14 : l'export montre d'abord ce qui sera copié, puis copie vers la livraison choisie, sans GPS", async () => {
    const target = await openLibrary();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    const { open: pick } = await import("@tauri-apps/plugin-dialog");
    vi.mocked(pick).mockResolvedValue("/Users/k/Livraison");
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_export_plan") return { files: 2, bytes: 3e7, not_jpeg: 1 };
      if (command === "photo_export_run") return { copied: 2, gps_removed: 1, gps_kept: 1, errors: [], dest: "/Users/k/Livraison" };
      return null;
    });
    button(target, "Exporter la sélection…").click();
    await settle();
    button(target, "Voir ce qui sera copié").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_export_plan", { folder: FOLDER, selection: "kept", minStars: 3 });
    expect(target.textContent).toContain("2 fichiers à copier");
    expect(target.textContent).toContain("1 fichiers ne sont pas des JPEG");
    expect(invoke).not.toHaveBeenCalledWith("photo_export_run", expect.anything());
    button(target, "Choisir la livraison et copier").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_export_run", { folder: FOLDER, selection: "kept", minStars: 3, dest: "/Users/k/Livraison", stripGps: true });
    expect(target.textContent).toContain("2 copiés et vérifiés");
    expect(target.textContent).toContain("Position GPS retirée de 1 copies JPEG.");
  });

  it("choisir une photo affiche ce que l'appareil a noté", async () => {
    const target = await openLibrary();
    button(target, "2026-10-11 Mariage").click();
    await settle();
    target.querySelector<HTMLButtonElement>(".tile")?.click();
    await settle();
    expect(target.textContent).toContain("SONY ILCE-7M4");
    expect(target.textContent).toContain("1/250 s · f/1.8 · ISO 400 · 85 mm");
  });
});

import PhotoBackups from "./PhotoBackups.svelte";

describe("Espace Photographe : vérification des sauvegardes (P15)", () => {
  // Scenario: Séance non sauvegardée
  it("une séance présente seulement sur le disque interne est signalée « un seul exemplaire »", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_backups") return ["/Volumes/Externe/Photos"];
      if (command === "photo_recent") return ["/Users/k/Pictures/Photos/2026/2026-10-11 Mariage"];
      if (command === "photo_backup_check")
        return { total: 210, backed_up: 0, only_here: ["/x/DSC00001.ARW"], unverifiable: 0, complete: true, single_copy: true, backups: 1 };
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PhotoBackups, { target });
    await settle();
    expect(target.textContent).toContain("/Volumes/Externe/Photos");
    button(target, "Vérifier cette séance").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_backup_check", { folder: "/Users/k/Pictures/Photos/2026/2026-10-11 Mariage" });
    expect(target.textContent).toContain("Cette séance n'existe qu'à un seul endroit.");
    expect(target.textContent).toContain("0 originaux sur 210 retrouvés, identiques, dans 1 sauvegarde.");
  });

  it("un emplacement se retire, et une séance bien sauvegardée n'est pas signalée", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "photo_backups") return ["/Volumes/NAS"];
      if (command === "photo_set_backup") return [];
      if (command === "photo_recent") return ["/s"];
      if (command === "photo_backup_check") return { total: 3, backed_up: 3, only_here: [], unverifiable: 0, complete: true, single_copy: false, backups: 1 };
      return null;
    });
    const target = document.createElement("div");
    document.body.append(target);
    app = mount(PhotoBackups, { target });
    await settle();
    button(target, "Vérifier cette séance").click();
    await settle();
    expect(target.textContent).not.toContain("un seul endroit");
    button(target, "Retirer").click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_set_backup", { path: "/Volumes/NAS", present: false });
    expect(target.textContent).toContain("Aucun emplacement déclaré");
  });
});
