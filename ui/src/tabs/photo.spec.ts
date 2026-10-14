// Espace Photographe : règles (P1), mot de passe et verrou (P2), import (P3), sauvegardes (P15).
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
