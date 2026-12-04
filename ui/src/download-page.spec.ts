/* Page de téléchargement publique (site/, publiée par GitHub Pages) : les boutons mènent au
   bon fichier, la version est la bonne partout, rien n'est cassé (fichiers, ancres, données
   pour les moteurs de recherche), et l'avis « seulement sur Mac » s'affiche au bon endroit. */
import { describe, expect, it } from "vitest";
import page from "../../site/index.html?raw";
import sitemap from "../../site/sitemap.xml?raw";
import manifest from "../../package.json?raw";
import readme from "../../README.md?raw";
import workflow from "../../.github/workflows/pages.yml?raw";

const DOWNLOAD = "https://github.com/kishannnpatel/Organizer/releases/latest/download/Organizer.dmg";
const SITE = "https://kishannnpatel.github.io/Organizer/";
const version: string = JSON.parse(manifest).version;
const siteFiles = Object.keys(import.meta.glob("../../site/*")).map((path) => path.replace("../../site/", ""));

const doc = new DOMParser().parseFromString(page, "text/html");
const all = (selector: string) => [...doc.querySelectorAll(selector)];
const structured = () => JSON.parse(doc.querySelector('script[type="application/ld+json"]')?.textContent ?? "{}");

describe("page de téléchargement", () => {
  it("chaque bouton « Télécharger » mène au lien stable du dernier Organizer.dmg", () => {
    const buttons = all("a").filter((a) => /télécharger/i.test(a.textContent ?? ""));
    expect(buttons.length).toBeGreaterThanOrEqual(3);
    for (const a of buttons) expect(a.getAttribute("href")).toBe(DOWNLOAD);
  });

  it("la version affichée est celle de package.json, partout", () => {
    const shown = [...page.matchAll(/\b\d+\.\d+\.\d+\b/g)].map((m) => m[0]);
    expect(shown.length).toBeGreaterThanOrEqual(4);
    expect(new Set(shown)).toEqual(new Set([version]));
    expect(page).toContain(`releases/tag/v${version}`);
    expect(structured().softwareVersion).toBe(version);
  });

  it("chaque fichier cité par la page existe dans site/", () => {
    const refs = all("[src], [href]")
      .map((el) => el.getAttribute("src") ?? el.getAttribute("href") ?? "")
      .filter((ref) => ref !== "" && !/^(https?:|#|mailto:)/.test(ref));
    expect(refs).toContain("apercu.jpg");
    for (const ref of refs) expect(siteFiles, ref).toContain(ref);
  });

  it("chaque lien de la barre et des sections mène à une section qui existe", () => {
    const anchors = all('a[href^="#"]')
      .map((a) => (a.getAttribute("href") ?? "").slice(1))
      .filter((id) => id !== "");
    expect(anchors).toEqual(expect.arrayContaining(["fonctionnalites", "securite", "installation", "questions"]));
    for (const id of anchors) expect(doc.getElementById(id), id).not.toBeNull();
  });

  it("les images ont un texte alternatif et leurs dimensions (pas de saut à l'affichage)", () => {
    for (const img of all("img")) {
      expect(img.hasAttribute("alt"), img.outerHTML).toBe(true);
      expect(Number(img.getAttribute("width")), img.outerHTML).toBeGreaterThan(0);
      expect(Number(img.getAttribute("height")), img.outerHTML).toBeGreaterThan(0);
    }
  });

  it("le texte n'a pas de tiret long et chaque section a un titre", () => {
    expect(doc.body.textContent).not.toContain("—");
    for (const section of all("section")) expect(section.querySelector("h1, h2"), section.id).not.toBeNull();
  });

  it("les données pour les moteurs de recherche sont valides et cohérentes", () => {
    const data = structured();
    expect(data["@type"]).toBe("SoftwareApplication");
    expect(data.operatingSystem).toBe("macOS");
    expect(data.downloadUrl).toBe(DOWNLOAD);
    expect(data.offers).toMatchObject({ price: "0" });
    expect(doc.querySelector('link[rel="canonical"]')?.getAttribute("href")).toBe(SITE);
    expect(doc.querySelector('meta[property="og:image"]')?.getAttribute("content")).toBe(`${SITE}apercu.jpg`);
    expect(doc.querySelector('meta[name="description"]')?.getAttribute("content")?.length).toBeGreaterThan(80);
    expect(sitemap).toContain(`<loc>${SITE}</loc>`);
  });

  it("le README mène à la même page et au même fichier", () => {
    expect(readme).toContain(SITE);
    expect(readme).toContain(DOWNLOAD);
  });

  it("GitHub Pages publie site/ puis vérifie la page en ligne et le téléchargement", () => {
    expect(workflow).toMatch(/path:\s*site\s*$/m);
    expect(workflow).toContain(DOWNLOAD);
  });
});

describe("avis « Organizer est disponible uniquement sur Mac »", () => {
  const script = doc.querySelector("body > script:not([type])")?.textContent ?? "";
  const notices = doc.querySelectorAll(".not-mac").length;

  /** Rejoue le script de la page pour un appareil donné ; rend le nombre d'avis visibles. */
  function shown(userAgent: string, maxTouchPoints?: number): number {
    const view = new DOMParser().parseFromString(page, "text/html");
    new Function("navigator", "document", script)({ userAgent, maxTouchPoints }, view);
    return view.querySelectorAll(".not-mac:not([hidden])").length;
  }

  const SAFARI_MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Safari/605.1.15";
  const CHROME_MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/156.0.0.0 Safari/537.36";

  it("caché sur un Mac (Safari, Chrome, Firefox, ancien navigateur)", () => {
    expect(notices).toBe(2);
    expect(shown(SAFARI_MAC, 0)).toBe(0);
    expect(shown(CHROME_MAC, 0)).toBe(0);
    expect(shown("Mozilla/5.0 (Macintosh; Intel Mac OS X 15.0; rv:140.0) Gecko/20100101 Firefox/140.0", 0)).toBe(0);
    expect(shown(SAFARI_MAC, undefined)).toBe(0);
  });

  it("affiché sur Windows, Linux, Android, iPhone et iPad (qui se dit Mac mais est tactile)", () => {
    expect(shown("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/156.0.0.0 Safari/537.36", 0)).toBe(notices);
    expect(shown("Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0", 0)).toBe(notices);
    expect(shown("Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/156.0.0.0 Mobile Safari/537.36", 5)).toBe(notices);
    expect(shown("Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Mobile/15E148 Safari/604.1", 5)).toBe(notices);
    expect(shown("Mozilla/5.0 (iPhone; CPU iPhone OS 12_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/12.1 Mobile/15E148 Safari/604.1", undefined)).toBe(notices);
    expect(shown(SAFARI_MAC, 5)).toBe(notices);
  });
});
