// Espace Photographe, incrément P1 : règles d'utilisation (features/photo.feature, scénarios 1 à 6).
import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import spec from "../../../docs/SPEC-photo.md?raw";
import rulesRs from "../../../crates/core/src/photo/rules.rs?raw";
import { setLang } from "../lib/i18n.svelte";
import { RULES, RULES_VERSION } from "../lib/photoRules";
import PhotoSpace from "./PhotoSpace.svelte";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

let app: ReturnType<typeof mount> | undefined;

afterEach(() => {
  if (app) unmount(app);
  app = undefined;
  document.body.innerHTML = "";
  invoke.mockReset();
  setLang("fr");
});

async function settle() {
  for (let i = 0; i < 6; i += 1) {
    await tick();
    await Promise.resolve();
  }
  flushSync();
}

const NEVER = { version: 1, accepted: null, needs: true };
const ACCEPTED = { version: 1, accepted: { version: 1, date: "2026-10-11T14:05:09Z" }, needs: false };

async function open(status: object, onleave = vi.fn()) {
  invoke.mockImplementation(async (command: string) => (command === "photo_rules_accept" ? ACCEPTED : status));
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

describe("Espace Photographe : règles d'utilisation", () => {
  it("les règles s'affichent avant le mot de passe, au premier plan", async () => {
    const { target } = await open(NEVER);
    const dialog = target.querySelector('[role="dialog"]');
    expect(dialog?.getAttribute("aria-modal")).toBe("true");
    expect(dialog?.textContent).toContain("Règles d'utilisation de l'Espace Photographe");
    expect(dialog?.querySelectorAll("h3")).toHaveLength(10);
    expect(target.querySelector('input[type="password"]')).toBeNull();
    expect(target.textContent).not.toContain("Créer le mot de passe");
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

  it("accepter après lecture complète ouvre l'écran du mot de passe et enregistre la version", async () => {
    const { target } = await open(NEVER);
    scrollTo(target, 800);
    target.querySelector<HTMLInputElement>('input[type="checkbox"]')?.click();
    flushSync();
    const accept = button(target, "J'ai lu et j'accepte");
    expect(accept.disabled).toBe(false);
    accept.click();
    await settle();
    expect(invoke).toHaveBeenCalledWith("photo_rules_accept", { version: RULES_VERSION });
    expect(target.querySelector('[role="dialog"]')).toBeNull();
    expect(target.textContent).toContain("Créer le mot de passe de l'espace");
  });

  it("refuser ramène à Organizer sans rien enregistrer", async () => {
    const { target, onleave } = await open(NEVER);
    button(target, "Refuser").click();
    await settle();
    expect(onleave).toHaveBeenCalledTimes(1);
    expect(invoke).not.toHaveBeenCalledWith("photo_rules_accept", expect.anything());
  });

  it("une nouvelle version des règles est redemandée", async () => {
    const { target } = await open({ version: 2, accepted: { version: 1, date: "2026-10-11T14:05:09Z" }, needs: true });
    expect(target.querySelector('[role="dialog"]')).not.toBeNull();
    expect(target.textContent).not.toContain("Créer le mot de passe");
  });

  it("les règles restent consultables depuis l'écran du mot de passe", async () => {
    const { target } = await open(ACCEPTED);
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
