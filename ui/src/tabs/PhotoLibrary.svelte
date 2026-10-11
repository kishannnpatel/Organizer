<script lang="ts">
  /* Espace Photographe.
     P4 : une séance s'affiche vite grâce à l'aperçu JPEG intégré aux RAW (lu par macOS, mis en
     cache chiffré dans le coffre, jamais en clair sur le disque), avec les réglages de prise de vue.
     P5 : tri au clavier. Flèches pour avancer, P garder, X rejeter, U annuler le choix, 0 à 5
     étoiles, 6 à 9 étiquettes de couleur, Z loupe à 100 %, C comparer 2 à 4 photos (Maj + clic
     pour les choisir), Échap pour revenir. Rien ne bouge sur le disque : ce sont des marques.
     P6 : une paire RAW + JPEG est une seule photo ; ses deux fichiers sont marqués ensemble.
     P7 : « Analyser » mesure la netteté (sur les yeux, le visage ou la zone la plus nette) ;
     sous le seuil, la photo est « possiblement floue », avec la raison. Simple suggestion :
     rien n'est rejeté ni déplacé. La loupe se centre sur la zone mesurée.
     P8 : rafales (photos proches dans le temps et à l'image), la meilleure suggérée.
     P9 : exposition, avec l'histogramme ; P10 : « yeux fermés ? ». Toujours des suggestions.
     P11 : les notes vont dans des fichiers XMP à côté des photos (Lightroom, Bridge, Capture
     One), après un aperçu, avec annulation ; un tri déjà fait ailleurs est repris.
     P12 : vidéos. Aperçu au survol (quatre images), durée, résolution, cadence, format ;
     « clip court ? » (déclenchement accidentel) et vidéos identiques ; tri par date,
     résolution ou cadence. Mêmes touches que les photos.
     P13 : séances détectées (plus de 2 h sans photo), rangées en dossiers nommés ; rejets
     suggérés acceptés en un lot annulable ; rejetées rangées dans `Rejetées/` ou mises à la
     corbeille, par l'exécuteur habituel (aperçu, politiques, journal, annulation).
     P14 : export de la sélection (gardées, ou à partir de N étoiles) vers un dossier de
     livraison : copies relues, jamais par-dessus un fichier, GPS retiré des copies JPEG. */
  import { SvelteMap, SvelteSet } from "svelte/reactivity";
  import { onDestroy } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import ActOutcome from "./ActOutcome.svelte";
  import {
    act,
    photoAcceptSuggestions,
    photoExportPlan,
    photoExportRun,
    photoRejectMoves,
    photoSuggestedRejects,
    photoUndoSuggestions,
    type ActResult,
    photoAnalysis,
    photoAnalyze,
    photoInfo,
    photoLibrary,
    photoMark,
    photoPreview,
    photoRecent,
    photoSetBlurThreshold,
    photoVideoFrames,
    photoXmpPlan,
    photoXmpUndo,
    photoXmpWrite,
    pickFolder,
    type Analysis,
    type Library,
    type SessionAnalysis,
    type VideoMeta,
    type Mark,
    type MediaItem,
    type PhotoInfo,
  } from "../lib/api";
  import { i18n, pl, t, tb } from "../lib/i18n.svelte";
  import { formatSize } from "../lib/format";
  import { tilde } from "../lib/places.svelte";

  type FilterId =
    | "all"
    | "keep"
    | "reject"
    | "undecided"
    | "stars"
    | "label"
    | "blurry"
    | "burst"
    | "eyes"
    | "exposure"
    | "videos"
    | "short";

  let recent = $state<string[]>([]);
  let library = $state<Library | null>(null);
  let current = $state(0);
  let info = $state<PhotoInfo | null>(null);
  let error = $state("");
  let loading = $state(false);
  let filter = $state<FilterId>("all");
  let minStars = $state(1);
  let label = $state<NonNullable<Mark["label"]>>("Red");
  let advance = $state(true);
  let loupe = $state(false);
  let compare = $state<string[] | null>(null);
  let actual = $state(false); // zoom 100 % (loupe et comparaison)
  const thumbs = new SvelteMap<string, string>();
  const large = new SvelteMap<string, string>();
  const chosen = new SvelteSet<string>();
  let grid = $state<HTMLElement>();
  let generation = 0;
  const analyses = new SvelteMap<string, Analysis>();
  let threshold = $state(15);
  let limits = $state({ high: 0.02, low: 0.05 });
  const burstOf = new SvelteMap<string, { size: number; best: string }>();
  const videoMeta = new SvelteMap<string, VideoMeta>();
  const twinOf = new SvelteMap<string, string[]>();
  let shortClip = $state(2);
  let sort = $state<"date" | "resolution" | "cadence">("date");
  const hoverFrames = new SvelteMap<string, string[]>();
  const hoverIndex = new SvelteMap<string, number>();

  const isShort = (path: string) => {
    const d = videoMeta.get(path)?.duration_secs;
    return typeof d === "number" && d < shortClip;
  };
  const clock = (secs: number) => `${Math.floor(secs / 60)}:${String(Math.floor(secs % 60)).padStart(2, "0")}`;
  const number = (value: number) => value.toLocaleString(i18n.lang === "en" ? "en-US" : "fr-FR", { maximumFractionDigits: 2 });

  async function hover(path: string, event: PointerEvent) {
    const tile = event.currentTarget as HTMLElement;
    const x = event.clientX - tile.getBoundingClientRect().left;
    hoverIndex.set(path, Math.max(0, Math.min(3, Math.floor((x / Math.max(1, tile.clientWidth)) * 4))));
    if (hoverFrames.has(path)) return;
    hoverFrames.set(path, []);
    const r = await photoVideoFrames(path);
    if (r.ok) hoverFrames.set(path, r.value ?? []);
  }
  const frameOf = (path: string) => {
    const frames = hoverFrames.get(path);
    const index = hoverIndex.get(path);
    return frames && index !== undefined ? frames[index] : undefined;
  };

  // P13
  let sessionNames = $state<string[]>([]);
  let suggested = $state<{ members: string[]; reasons: string[] }[] | null>(null);
  let batchDone = $state<number | null>(null);
  let rejectMoves = $state<{ path: string; to: string }[] | null>(null);
  let actResult = $state<ActResult | null>(null);

  const day = (secs: number) => {
    const d = new Date(secs * 1000);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
  };
  const itemOf = (path: string) => library?.items.find((i) => i.path === path);
  const sessionDay = (paths: string[]) => day(itemOf(paths[0] ?? "")?.modified ?? 0);
  const relative = (path: string) => (library ? path.slice(library.folder.length).replace(/^[\\/]/, "") : path);

  async function reload() {
    if (library) await open(library.folder);
  }

  async function arrangeSessions() {
    if (!library) return;
    const moves = library.sessions.flatMap((paths, i) => {
      const folderName = `${sessionDay(paths)} ${sessionNames[i]?.trim() || t("Séance")}`;
      return paths
        .flatMap((p) => itemOf(p)?.members ?? [p])
        .map((p) => ({ kind: "move" as const, path: relative(p), to: `${folderName}/${relative(p)}` }));
    });
    const r = await act(library.folder, moves, false);
    if (r.ok) actResult = r.value;
    else error = r.error;
    await reload();
  }

  async function prepareSuggestions() {
    if (!library) return;
    batchDone = null;
    const r = await photoSuggestedRejects(library.folder);
    if (r.ok) suggested = r.value ?? [];
    else error = r.error;
  }

  async function acceptSuggestions() {
    if (!library) return;
    const r = await photoAcceptSuggestions(library.folder);
    suggested = null;
    if (!r.ok) return void (error = r.error);
    batchDone = r.value;
    await reload();
  }

  async function undoSuggestions() {
    if (!library) return;
    const r = await photoUndoSuggestions(library.folder);
    batchDone = null;
    if (!r.ok) error = r.error;
    await reload();
  }

  async function prepareRejects() {
    if (!library) return;
    actResult = null;
    const r = await photoRejectMoves(library.folder);
    if (r.ok) rejectMoves = r.value ?? [];
    else error = r.error;
  }

  async function arrangeRejects(kind: "move" | "trash") {
    if (!library || !rejectMoves) return;
    const requests = rejectMoves.map((m) => (kind === "move" ? { kind, path: m.path, to: m.to } : { kind, path: m.path }));
    const r = await act(library.folder, requests, false);
    rejectMoves = null;
    if (r.ok) actResult = r.value;
    else error = r.error;
    await reload();
  }

  // P14
  let exporting = $state(false);
  let exportSelection = $state<"kept" | "stars">("kept");
  let exportStars = $state(3);
  let stripGps = $state(true);
  let exportPlan = $state<{ files: number; bytes: number; not_jpeg: number } | null>(null);
  let exportDone = $state<{ copied: number; gps_removed: number; gps_kept: number; errors: [string, string][]; dest: string } | null>(null);

  async function prepareExport() {
    if (!library) return;
    exportDone = null;
    const r = await photoExportPlan(library.folder, exportSelection, exportStars);
    if (r.ok) exportPlan = r.value;
    else error = r.error;
  }

  async function runExport() {
    if (!library) return;
    const dest = await pickFolder(t("Dossier de livraison"));
    if (!dest.ok) return void (error = dest.error);
    if (!dest.value) return;
    const r = await photoExportRun(library.folder, exportSelection, exportStars, dest.value, stripGps);
    exportPlan = null;
    if (r.ok) exportDone = r.value;
    else error = r.error;
  }

  let xmpPlan = $state<{ creates: number; updates: number } | null>(null);
  let xmpDone = $state<{ created: number; updated: number; skipped: number } | null>(null);

  async function prepareXmp() {
    if (!library) return;
    error = "";
    xmpDone = null;
    const r = await photoXmpPlan(library.folder);
    if (r.ok) xmpPlan = r.value;
    else error = r.error;
  }

  async function writeXmp() {
    if (!library) return;
    const r = await photoXmpWrite(library.folder);
    xmpPlan = null;
    if (r.ok) xmpDone = r.value;
    else error = r.error;
  }

  async function undoXmp() {
    const r = await photoXmpUndo();
    xmpDone = null;
    if (!r.ok) error = r.error;
  }
  let analyzing = $state<{ done: number; total: number } | null>(null);
  const unlisten = listen<{ done: number; total: number }>("photo-analyse", (event) => (analyzing = event.payload));
  onDestroy(() => {
    unlisten.then((stop) => stop()).catch(() => undefined);
  });

  const blurry = (path: string) => {
    const a = analyses.get(path);
    return !!a && a.sharpness.score < threshold;
  };
  const ZONES: Record<Analysis["sharpness"]["zone"], string> = { Eyes: "yeux", Face: "visage", Detailed: "zone la plus nette" };
  const why = (a: Analysis) =>
    t("score de netteté {s}, seuil {t}, zone : {z}", { s: Math.round(a.sharpness.score), t: threshold, z: t(ZONES[a.sharpness.zone]) });

  function keepAnalyses(result: SessionAnalysis | null) {
    if (!result) return;
    threshold = result.blur_threshold;
    limits = { high: result.highlight_limit, low: result.shadow_limit };
    analyses.clear();
    for (const { path, analysis } of result.items) analyses.set(path, analysis);
    burstOf.clear();
    for (const burst of result.bursts ?? []) for (const member of burst.members) burstOf.set(member, { size: burst.members.length, best: burst.best });
    videoMeta.clear();
    for (const [path, meta] of Object.entries(result.videos ?? {})) videoMeta.set(path, meta);
    shortClip = result.short_clip_secs ?? 2;
    twinOf.clear();
    for (const group of result.video_duplicates ?? []) for (const member of group) twinOf.set(member, group.filter((other) => other !== member));
  }

  const percent = (part: number) =>
    `${(part * 100).toLocaleString(i18n.lang === "en" ? "en-US" : "fr-FR", { maximumFractionDigits: 1 })} %`;
  const exposureNote = (path: string): string | null => {
    const e = analyses.get(path)?.exposure;
    if (!e) return null;
    if (e.clipped_high > limits.high)
      return t("Possiblement cramée : {p} de pixels à 250 ou plus (seuil {s})", { p: percent(e.clipped_high), s: percent(limits.high) });
    if (e.clipped_low > limits.low)
      return t("Possiblement bouchée : {p} de pixels à 5 ou moins (seuil {s})", { p: percent(e.clipped_low), s: percent(limits.low) });
    return null;
  };
  const bestName = (path: string) => path.split(/[\\/]/).pop() ?? path;

  async function analyze() {
    if (!library) return;
    error = "";
    analyzing = { done: 0, total: library.items.filter((i) => i.kind !== "Video").length };
    const r = await photoAnalyze(library.folder);
    analyzing = null;
    if (r.ok) keepAnalyses(r.value);
    else error = r.error;
  }

  async function setThreshold(value: number) {
    const r = await photoSetBlurThreshold(value);
    if (r.ok) threshold = r.value;
    else error = r.error;
  }

  /** Loupe : centre la vue sur la zone où la netteté a été mesurée (yeux, visage…). */
  function centerOnZone(image: HTMLImageElement, path: string) {
    const a = analyses.get(path);
    const view = image.parentElement;
    if (!a || !view || !actual) return;
    const fx = (a.sharpness.rect.x + a.sharpness.rect.w / 2) / a.width;
    const fy = (a.sharpness.rect.y + a.sharpness.rect.h / 2) / a.height;
    view.scrollLeft = fx * view.scrollWidth - view.clientWidth / 2;
    view.scrollTop = fy * view.scrollHeight - view.clientHeight / 2;
  }

  photoRecent().then((r) => {
    if (r.ok) recent = r.value ?? [];
  });

  function matches(item: MediaItem): boolean {
    const m = item.mark;
    switch (filter) {
      case "keep":
        return m.choice === "Keep";
      case "reject":
        return m.choice === "Reject";
      case "undecided":
        return m.choice === "Undecided";
      case "stars":
        return m.stars >= minStars;
      case "label":
        return m.label === label;
      case "blurry":
        return blurry(item.path);
      case "burst":
        return burstOf.has(item.path);
      case "eyes":
        return !!analyses.get(item.path)?.eyes_closed;
      case "exposure":
        return !!exposureNote(item.path);
      case "videos":
        return item.kind === "Video";
      case "short":
        return isShort(item.path);
      default:
        return true;
    }
  }

  /** Tri : par date de prise de vue, ou par résolution / cadence (vidéos d'abord). */
  function sortKey(item: MediaItem): number {
    const meta = videoMeta.get(item.path);
    if (sort === "resolution") return -((meta?.width ?? 0) * (meta?.height ?? 0));
    if (sort === "cadence") return -(meta?.fps ?? 0);
    return item.modified;
  }
  const visible = $derived(
    library ? library.items.filter(matches).sort((a, b) => sortKey(a) - sortKey(b) || a.modified - b.modified) : [],
  );
  const item = $derived(visible[Math.min(current, visible.length - 1)]);

  /** Charge les miniatures dans l'ordre, trois à la fois ; s'arrête si une autre séance s'ouvre. */
  async function loadThumbs(paths: string[], mine: number) {
    let next = 0;
    async function worker() {
      while (next < paths.length && mine === generation) {
        const path = paths[next++];
        if (!path || thumbs.has(path)) continue;
        const r = await photoPreview(path, "mini");
        if (r.ok && mine === generation) thumbs.set(path, r.value);
      }
    }
    await Promise.all([worker(), worker(), worker()]);
  }

  async function loadLarge(path: string) {
    if (large.has(path)) return;
    const r = await photoPreview(path, "grand");
    if (r.ok) large.set(path, r.value);
  }

  async function open(folder: string) {
    error = "";
    loading = true;
    generation += 1;
    const mine = generation;
    const r = await photoLibrary(folder);
    loading = false;
    if (!r.ok) return void (error = r.error);
    library = r.value;
    current = 0;
    info = null;
    loupe = false;
    compare = null;
    chosen.clear();
    analyses.clear();
    photoAnalysis(folder).then((a) => {
      if (a.ok && mine === generation) keepAnalyses(a.value);
    });
    if (!recent.includes(folder)) recent = [folder, ...recent];
    loadThumbs(
      r.value.items.map((i) => i.path),
      mine,
    );
  }

  async function choose() {
    const r = await pickFolder(t("Séance à ouvrir"));
    if (!r.ok) error = r.error;
    else if (r.value) await open(r.value);
  }

  async function select(index: number) {
    current = Math.max(0, Math.min(index, visible.length - 1));
    const path = visible[current]?.path;
    info = null;
    if (!path) return;
    if (loupe) loadLarge(path);
    const r = await photoInfo(path);
    if (r.ok && visible[current]?.path === path) info = r.value;
  }

  function click(index: number, event: MouseEvent) {
    const path = visible[index]?.path;
    if (event.shiftKey && path) {
      if (chosen.has(path)) chosen.delete(path);
      else if (chosen.size < 4) chosen.add(path);
    }
    select(index);
    grid?.focus();
  }

  async function mark(key: string) {
    const target = item;
    if (!library || !target) return;
    const r = await photoMark(library.folder, target.members, key);
    if (!r.ok) return void (error = r.error);
    error = "";
    target.mark = r.value;
    if (advance && (key === "p" || key === "x")) select(current + 1);
  }

  /** Nombre de colonnes réellement affichées, pour monter et descendre au clavier. */
  function columns(): number {
    const template = grid ? getComputedStyle(grid).gridTemplateColumns : "";
    return Math.max(1, template.split(" ").filter(Boolean).length);
  }

  function openCompare() {
    const paths = chosen.size >= 2 ? [...chosen] : visible.slice(current, current + 2).map((i) => i.path);
    if (paths.length < 2) return;
    compare = paths;
    paths.forEach(loadLarge);
  }

  function onkeydown(event: KeyboardEvent) {
    if (!library || event.metaKey || event.ctrlKey || event.altKey) return;
    const key = event.key.toLowerCase();
    const moves: Record<string, number> = { arrowright: 1, arrowleft: -1, arrowdown: columns(), arrowup: -columns() };
    if (key in moves) {
      event.preventDefault();
      select(current + (loupe || compare ? Math.sign(moves[key] ?? 0) : (moves[key] ?? 0)));
    } else if (/^[pxu0-9]$/.test(key)) {
      event.preventDefault();
      mark(key);
    } else if (key === "z") {
      event.preventDefault();
      if (loupe || compare) actual = !actual;
      else if (item) {
        loupe = true;
        actual = true;
        loadLarge(item.path);
      }
    } else if (key === "c") {
      event.preventDefault();
      if (compare) compare = null;
      else openCompare();
    } else if (key === "escape") {
      loupe = false;
      compare = null;
      actual = false;
    }
  }

  /** Comparaison : les vues défilent ensemble (zoom synchronisé). */
  function syncScroll(event: Event) {
    const source = event.currentTarget as HTMLElement;
    const x = source.scrollLeft / Math.max(1, source.scrollWidth - source.clientWidth);
    const y = source.scrollTop / Math.max(1, source.scrollHeight - source.clientHeight);
    for (const view of source.closest(".compare")?.querySelectorAll<HTMLElement>(".view") ?? []) {
      if (view === source) continue;
      view.scrollLeft = x * (view.scrollWidth - view.clientWidth);
      view.scrollTop = y * (view.scrollHeight - view.clientHeight);
    }
  }

  const name = (folder: string) => folder.split(/[\\/]/).filter(Boolean).pop() ?? folder;
  const settings = (i: PhotoInfo) =>
    [i.exposure, i.f_number ? `f/${i.f_number}` : null, i.iso ? `ISO ${i.iso}` : null, i.focal_mm ? `${i.focal_mm} mm` : null]
      .filter(Boolean)
      .join(" · ");
  const LABELS: [NonNullable<Mark["label"]>, string][] = [
    ["Red", "rouge"],
    ["Yellow", "jaune"],
    ["Green", "vert"],
    ["Blue", "bleu"],
  ];
  const FILTERS: [FilterId, string][] = [
    ["all", "Toutes"],
    ["keep", "Gardées"],
    ["reject", "Rejetées"],
    ["undecided", "Non triées"],
  ];
  const count = (choice: Mark["choice"]) => library?.items.filter((i) => i.mark.choice === choice).length ?? 0;
  const labelName = (id: Mark["label"]) => t(LABELS.find(([known]) => known === id)?.[1] ?? "");
</script>

<section class="library" aria-label={t("Séances")}>
  <div class="sessions">
    {#each recent as folder (folder)}
      <button class="chip" class:active={library?.folder === folder} onclick={() => open(folder)} title={tilde(folder)}>{name(folder)}</button>
    {/each}
    <button class="ghost" onclick={choose}>{t("Ouvrir une séance…")}</button>
  </div>

  {#if error}<p class="notice" role="alert">{tb(error)}</p>{/if}
  {#if loading}<p class="muted small" role="status">{t("Lecture de la séance…")}</p>{/if}

  {#if library}
    <p class="muted small">
      {tilde(library.folder)} · {pl(library.items.length, "photo")} ·
      {t("{k} gardées, {r} rejetées, {u} à trier", { k: count("Keep"), r: count("Reject"), u: count("Undecided") })}
    </p>
    <div class="filters" role="group" aria-label={t("Filtre")}>
      {#each FILTERS as [id, text] (id)}
        <button class="chip" class:active={filter === id} onclick={() => ((filter = id), (current = 0))}>{t(text)}</button>
      {/each}
      <button class="chip" class:active={filter === "stars"} onclick={() => ((filter = "stars"), (current = 0))}>{t("Au moins")}</button>
      <select value={minStars} onchange={(e) => ((minStars = Number(e.currentTarget.value)), (filter = "stars"), (current = 0))} aria-label={t("Étoiles minimum")}>
        {#each [1, 2, 3, 4, 5] as n (n)}<option value={n}>{"★".repeat(n)}</option>{/each}
      </select>
      <select value={label} onchange={(e) => ((label = e.currentTarget.value as NonNullable<Mark["label"]>), (filter = "label"), (current = 0))} aria-label={t("Étiquette")}>
        {#each LABELS as [id, text] (id)}<option value={id}>{t(text)}</option>{/each}
      </select>
      <button class="chip" class:active={filter === "blurry"} onclick={() => ((filter = "blurry"), (current = 0))}>{t("Possiblement floues")}</button>
      <button class="chip" class:active={filter === "burst"} onclick={() => ((filter = "burst"), (current = 0))}>{t("Rafales")}</button>
      <button class="chip" class:active={filter === "eyes"} onclick={() => ((filter = "eyes"), (current = 0))}>{t("Yeux fermés")}</button>
      <button class="chip" class:active={filter === "exposure"} onclick={() => ((filter = "exposure"), (current = 0))}>{t("Exposition")}</button>
      <button class="chip" class:active={filter === "videos"} onclick={() => ((filter = "videos"), (current = 0))}>{t("Vidéos")}</button>
      <button class="chip" class:active={filter === "short"} onclick={() => ((filter = "short"), (current = 0))}>{t("Clips courts")}</button>
      <select value={sort} onchange={(e) => ((sort = e.currentTarget.value as typeof sort), (current = 0))} aria-label={t("Trier par")}>
        <option value="date">{t("Par date")}</option>
        <option value="resolution">{t("Par résolution")}</option>
        <option value="cadence">{t("Par cadence")}</option>
      </select>
      <label class="check small"><input type="checkbox" bind:checked={advance} /> {t("Avancer après P ou X")}</label>
    </div>
    <div class="filters">
      {#if analyzing}
        <span class="small" role="status">{t("Analyse : {done} / {total}", analyzing)}</span>
        <progress max={analyzing.total} value={analyzing.done}></progress>
      {:else}
        <button class="ghost" onclick={analyze}>{analyses.size ? t("Réanalyser la séance") : t("Analyser la séance")}</button>
      {/if}
      <label class="check small">{t("Seuil de flou")} <input class="threshold" type="number" min="1" max="500" value={threshold} onchange={(e) => setThreshold(Number(e.currentTarget.value))} /></label>
      <span class="muted small">{t("Suggestions seulement : rien n'est rejeté ni déplacé automatiquement.")}</span>
      <button class="ghost" onclick={prepareXmp}>{t("Écrire les notes en XMP…")}</button>
      <button class="ghost" onclick={prepareSuggestions}>{t("Accepter les suggestions…")}</button>
      <button class="ghost" onclick={prepareRejects}>{t("Ranger les rejetées…")}</button>
      <button class="ghost" onclick={() => ((exporting = !exporting), (exportPlan = null), (exportDone = null))}>{t("Exporter la sélection…")}</button>
    </div>
    {#if exporting}
      <div class="xmp" role="region" aria-label={t("Exporter la sélection")}>
        <select value={exportSelection} onchange={(e) => ((exportSelection = e.currentTarget.value as "kept" | "stars"), (exportPlan = null))} aria-label={t("Photos à exporter")}>
          <option value="kept">{t("Les photos gardées")}</option>
          <option value="stars">{t("À partir de N étoiles")}</option>
        </select>
        {#if exportSelection === "stars"}
          <select value={exportStars} onchange={(e) => ((exportStars = Number(e.currentTarget.value)), (exportPlan = null))} aria-label={t("Étoiles minimum")}>
            {#each [1, 2, 3, 4, 5] as n (n)}<option value={n}>{"★".repeat(n)}</option>{/each}
          </select>
        {/if}
        <label class="check small"><input type="checkbox" bind:checked={stripGps} /> {t("Retirer la position GPS des copies JPEG")}</label>
        <button class="ghost" onclick={prepareExport}>{t("Voir ce qui sera copié")}</button>
        {#if exportPlan}
          <span>{t("{n} fichiers à copier ({size}). Les originaux ne bougent pas.", { n: exportPlan.files, size: formatSize(exportPlan.bytes) })}</span>
          {#if stripGps && exportPlan.not_jpeg}<span class="muted small">{t("{n} fichiers ne sont pas des JPEG (RAW, HEIC, vidéos) : copiés tels quels, avec leur position GPS s'ils en ont une.", { n: exportPlan.not_jpeg })}</span>{/if}
          {#if exportPlan.files}<button class="primary" onclick={runExport}>{t("Choisir la livraison et copier")}</button>{/if}
        {/if}
        {#if exportDone}
          <span>{t("{n} copiés et vérifiés dans {dest}.", { n: exportDone.copied, dest: tilde(exportDone.dest) })}</span>
          {#if exportDone.gps_removed}<span class="muted small">{t("Position GPS retirée de {n} copies JPEG.", { n: exportDone.gps_removed })}</span>{/if}
          {#each exportDone.errors as [path, why] (path)}<span class="blur-text small">{bestName(path)} : {tb(why)}</span>{/each}
        {/if}
      </div>
    {/if}
    {#if library.sessions.length > 1}
      <div class="xmp" role="region" aria-label={t("Séances détectées")}>
        <span class="strong">{t("{n} séances détectées dans ce dossier (plus de 2 h sans photo).", { n: library.sessions.length })}</span>
        {#each library.sessions as paths, i (i)}
          <label class="check small">
            {sessionDay(paths)} · {pl(paths.length, "photo")}
            <input class="session-name" type="text" placeholder={t("Nom de la séance")} bind:value={sessionNames[i]} />
          </label>
        {/each}
        <button class="ghost" onclick={arrangeSessions}>{t("Ranger en dossiers de séance")}</button>
      </div>
    {/if}
    {#if suggested}
      <div class="xmp" role="region" aria-label={t("Rejets suggérés")}>
        {#if suggested.length === 0}
          <span>{t("Aucun rejet suggéré : lance d'abord l'analyse, ou tout semble net.")}</span>
          <button class="ghost" onclick={() => (suggested = null)}>{t("Fermer")}</button>
        {:else}
          <span>{t("{n} photos suggérées au rejet (floues, yeux fermés, clips très courts). Les photos gardées ne sont pas touchées. Rien ne bouge sur le disque.", { n: suggested.length })}</span>
          <ul class="reasons">
            {#each suggested.slice(0, 8) as s (s.members[0])}<li class="small"><span class="mono">{bestName(s.members[0] ?? "")}</span> : {s.reasons.map(tb).join(", ")}</li>{/each}
          </ul>
          <button class="primary" onclick={acceptSuggestions}>{t("Rejeter ces {n} photos", { n: suggested.length })}</button>
          <button class="ghost" onclick={() => (suggested = null)}>{t("Non")}</button>
        {/if}
      </div>
    {/if}
    {#if batchDone !== null}
      <div class="xmp" role="status">
        <span>{t("{n} photos rejetées en un lot.", { n: batchDone })}</span>
        <button class="ghost" onclick={undoSuggestions}>{t("Annuler ce lot")}</button>
      </div>
    {/if}
    {#if rejectMoves}
      <div class="xmp" role="region" aria-label={t("Ranger les rejetées")}>
        {#if rejectMoves.length === 0}
          <span>{t("Aucune photo rejetée à ranger.")}</span>
          <button class="ghost" onclick={() => (rejectMoves = null)}>{t("Fermer")}</button>
        {:else}
          <span>{t("{n} fichiers (photos, JPEG et XMP associés) iront dans le dossier Rejetées/ de la séance. Annulable.", { n: rejectMoves.length })}</span>
          <button class="primary" onclick={() => arrangeRejects("move")}>{t("Déplacer dans Rejetées/")}</button>
          <button class="ghost" onclick={() => arrangeRejects("trash")}>{t("Mettre à la corbeille")}</button>
          <button class="ghost" onclick={() => (rejectMoves = null)}>{t("Non")}</button>
          <span class="muted small">{t("Corbeille : les règles de sécurité s'appliquent (une photo récente peut être refusée) ; la corbeille n'est jamais vidée.")}</span>
        {/if}
      </div>
    {/if}
    {#if actResult}<ActOutcome result={actResult} onundone={reload} />{/if}
    {#if xmpPlan}
      <div class="xmp" role="region" aria-label={t("Aperçu XMP")}>
        {#if xmpPlan.creates + xmpPlan.updates === 0}
          <span>{t("Les XMP sont déjà à jour.")}</span>
          <button class="ghost" onclick={() => (xmpPlan = null)}>{t("Fermer")}</button>
        {:else}
          <span>{t("{c} fichiers XMP à créer, {u} à mettre à jour. Seuls les étoiles, le rejet (-1) et l'étiquette changent ; les réglages de Lightroom sont gardés ; les photos ne sont pas modifiées.", { c: xmpPlan.creates, u: xmpPlan.updates })}</span>
          <button class="primary" onclick={writeXmp}>{t("Écrire")}</button>
          <button class="ghost" onclick={() => (xmpPlan = null)}>{t("Non")}</button>
        {/if}
      </div>
    {/if}
    {#if xmpDone}
      <div class="xmp" role="status">
        <span>{t("XMP écrits : {c} créés, {u} mis à jour.", { c: xmpDone.created, u: xmpDone.updated })}</span>
        {#if xmpDone.skipped}<span class="muted">{t("{n} modifiés entre-temps par un autre logiciel : laissés tels quels.", { n: xmpDone.skipped })}</span>{/if}
        <button class="ghost" onclick={undoXmp}>{t("Annuler l'écriture")}</button>
      </div>
    {/if}
    <p class="muted keys">{t("Clavier : ← → ↑ ↓ avancer · P garder · X rejeter · U annuler · 1-5 étoiles · 6-9 couleur · Z loupe 100 % · C comparer (Maj + clic pour choisir) · Échap")}</p>

    {#if visible.length === 0}
      <p class="empty">{t("Aucune photo pour ce filtre.")}</p>
    {:else}
      <!-- La grille reçoit le focus et les touches de tri (comme Lightroom) : chaque photo reste
           un bouton cliquable, le clavier agit sur la photo courante. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <ul class="grid" bind:this={grid} tabindex="0" {onkeydown} aria-label={t("Photos de la séance")}>
        {#each visible as photo, index (photo.path)}
          <li>
            <button
              class="tile"
              class:selected={index === current}
              class:rejected={photo.mark.choice === "Reject"}
              class:chosen={chosen.has(photo.path)}
              onclick={(e) => click(index, e)}
              aria-current={index === current}
              tabindex="-1"
            >
              {#if photo.kind === "Video"}
                <span class="video" onpointermove={(e) => hover(photo.path, e)} onpointerleave={() => hoverIndex.delete(photo.path)} role="presentation">
                  {#if frameOf(photo.path) ?? thumbs.get(photo.path)}<img src={frameOf(photo.path) ?? thumbs.get(photo.path)} alt={photo.name} />{:else}<span class="placeholder">{t("vidéo")}</span>{/if}
                  <span class="duration">{typeof videoMeta.get(photo.path)?.duration_secs === "number" ? clock(videoMeta.get(photo.path)?.duration_secs ?? 0) : t("vidéo")}</span>
                </span>
              {:else if thumbs.get(photo.path)}
                <img src={thumbs.get(photo.path)} alt={photo.name} />
              {:else}
                <span class="placeholder">…</span>
              {/if}
              <span class="meta">
                <span class="name mono">{photo.name}{#if photo.members.length > 1}&nbsp;<span class="pair">+JPEG</span>{/if}</span>
                <span class="badges">
                  {#if photo.mark.choice === "Keep"}<span class="keep" title={t("gardée")}>✓</span>{/if}
                  {#if photo.mark.choice === "Reject"}<span class="reject" title={t("rejetée")}>✗</span>{/if}
                  {#if photo.mark.stars}<span class="stars">{"★".repeat(photo.mark.stars)}</span>{/if}
                  {#if photo.mark.label}<span class="dot label-{photo.mark.label.toLowerCase()}" title={labelName(photo.mark.label)}></span>{/if}
                  {#if blurry(photo.path)}<span class="blur" title={why(analyses.get(photo.path) as Analysis)}>{t("floue ?")}</span>{/if}
                  {#if analyses.get(photo.path)?.eyes_closed}<span class="blur">{t("yeux fermés ?")}</span>{/if}
                  {#if exposureNote(photo.path)}<span class="blur" title={exposureNote(photo.path)}>{t("exposition ?")}</span>{/if}
                  {#if isShort(photo.path)}<span class="blur" title={t("Dure {d} s, seuil {s} s", { d: number(videoMeta.get(photo.path)?.duration_secs ?? 0), s: shortClip })}>{t("clip court ?")}</span>{/if}
                  {#if twinOf.has(photo.path)}<span class="blur">{t("doublon")}</span>{/if}
                  {#if burstOf.get(photo.path)?.best === photo.path}<span class="best" title={t("Meilleure de la rafale")}>{t("meilleure")}</span>{:else if burstOf.has(photo.path)}<span class="muted">{t("rafale")}</span>{/if}
                </span>
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}

    {#if item && item.kind === "Video" && videoMeta.get(item.path)}
      {@const v = videoMeta.get(item.path) as VideoMeta}
      <div class="info" role="status">
        <span class="strong">{item.name}</span>
        {#if typeof v.duration_secs === "number"}<span>{clock(v.duration_secs)}</span>{/if}
        {#if v.width && v.height}<span>{v.width} × {v.height}</span>{/if}
        {#if v.fps}<span>{t("{n} i/s", { n: number(v.fps) })}</span>{/if}
        {#if v.codec}<span class="muted mono">{v.codec}</span>{/if}
        {#if isShort(item.path)}<span class="blur-text">{t("Clip très court ? Dure {d} s (seuil {s} s) : peut-être un déclenchement accidentel.", { d: number(v.duration_secs ?? 0), s: shortClip })}</span>{/if}
        {#if twinOf.get(item.path)}<span class="blur-text">{t("Identique, octet pour octet, à : {names}", { names: (twinOf.get(item.path) ?? []).map(bestName).join(", ") })}</span>{/if}
      </div>
    {:else if item && info}
      <div class="info" role="status">
        <span class="strong">{info.camera ?? t("Appareil inconnu")}</span>
        {#if info.lens}<span class="muted">{info.lens}</span>{/if}
        {#if settings(info)}<span>{settings(info)}</span>{/if}
        {#if info.taken}<span class="muted">{info.taken}</span>{/if}
        {#if info.width && info.height}<span class="muted">{info.width} × {info.height}</span>{/if}
        {#if analyses.get(item.path)}
          {@const a = analyses.get(item.path) as Analysis}
          <span class:blur-text={blurry(item.path)}>{blurry(item.path) ? t("Possiblement floue : {why}", { why: why(a) }) : t("Nette : {why}", { why: why(a) })}</span>
          {#if a.faces}<span class="muted">{pl(a.faces, "visage")}</span>{/if}
          {#if a.eyes_closed}<span class="blur-text">{t("Yeux fermés ? Sur au moins un visage, les deux yeux semblent fermés.")}</span>{/if}
          {#if exposureNote(item.path)}<span class="blur-text">{exposureNote(item.path)}</span>{/if}
          {#if burstOf.get(item.path)}
            {@const burst = burstOf.get(item.path) as { size: number; best: string }}
            <span>{t("Rafale de {n} photos ; la meilleure : {best}", { n: burst.size, best: bestName(burst.best) })}</span>
          {/if}
          {#if a.exposure}
            <svg class="histogram" viewBox="0 0 64 20" preserveAspectRatio="none" role="img" aria-label={t("Histogramme")}>
              {#each a.exposure.histogram as part, i (i)}
                <rect x={i} width="1" y={20 - Math.min(20, part * 400)} height={Math.min(20, part * 400)} />
              {/each}
            </svg>
          {/if}
        {/if}
      </div>
    {/if}
  {:else if recent.length === 0}
    <p class="muted small">{t("Importe une carte, ou ouvre un dossier de photos pour commencer.")}</p>
  {/if}

  {#if loupe && item}
    <div class="overlay" role="dialog" aria-modal="true" aria-label={t("Loupe")} tabindex="0" {onkeydown}>
      <div class="view" class:actual>
        {#if large.get(item.path)}<img src={large.get(item.path)} alt={item.name} onload={(e) => centerOnZone(e.currentTarget as HTMLImageElement, item.path)} />{:else}<p class="muted">…</p>{/if}
      </div>
      <p class="caption">{item.name} · {actual ? "100 %" : t("ajusté")} · {t("Z zoom, ← → photo suivante, Échap pour fermer")}</p>
    </div>
  {/if}

  {#if compare}
    <div class="overlay compare" role="dialog" aria-modal="true" aria-label={t("Comparaison")} tabindex="0" {onkeydown}>
      <div class="side-by-side" style:--count={compare.length}>
        {#each compare as path (path)}
          <div class="view" class:actual onscroll={syncScroll}>
            {#if large.get(path)}<img src={large.get(path)} alt={path.split(/[\\/]/).pop()} />{:else}<p class="muted">…</p>{/if}
          </div>
        {/each}
      </div>
      <p class="caption">{t("{n} photos côte à côte · Z zoom synchronisé · Échap pour fermer", { n: compare.length })}</p>
    </div>
  {/if}
</section>

<style>
  .library {
    display: grid;
    gap: 0.55rem;
  }
  .library p {
    margin: 0;
  }
  .sessions,
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    align-items: center;
  }
  .chip {
    background: var(--color-paper);
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
    padding: 0.3rem 0.65rem;
  }
  .chip.active {
    border-color: var(--color-accent);
    color: var(--color-accent);
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
  .keys {
    font-size: 0.75rem;
  }
  .grid {
    list-style: none;
    margin: 0;
    padding: 0.2rem;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr));
    gap: 0.5rem;
    border-radius: var(--radius);
  }
  .tile {
    width: 100%;
    display: grid;
    gap: 0.25rem;
    padding: 0.3rem;
    background: var(--color-paper);
    border: 2px solid transparent;
    border-radius: var(--radius);
    color: var(--color-ink-2);
  }
  .tile.selected {
    border-color: var(--color-accent);
  }
  .tile.chosen {
    outline: 2px dashed var(--color-accent);
    outline-offset: 1px;
  }
  .tile.rejected img {
    opacity: 0.35;
  }
  .tile img,
  .placeholder {
    width: 100%;
    aspect-ratio: 3 / 2;
    object-fit: contain;
    background: var(--color-paper-3);
    border-radius: calc(var(--radius) - 2px);
  }
  .placeholder {
    display: grid;
    place-items: center;
    color: var(--color-muted);
    font-size: 0.8rem;
  }
  .meta {
    display: flex;
    justify-content: space-between;
    gap: 0.3rem;
    min-width: 0;
  }
  .name {
    font-size: 0.72rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pair {
    color: var(--color-muted);
  }
  .badges {
    display: inline-flex;
    gap: 0.25rem;
    align-items: center;
    font-size: 0.75rem;
  }
  .keep {
    color: var(--color-accent);
    font-weight: 600;
  }
  .reject {
    color: var(--color-danger);
    font-weight: 600;
  }
  .stars {
    color: var(--color-ink);
  }
  .dot {
    width: 0.6rem;
    height: 0.6rem;
    border-radius: 50%;
  }
  .label-red {
    background: var(--label-red);
  }
  .label-yellow {
    background: var(--label-yellow);
  }
  .label-green {
    background: var(--label-green);
  }
  .label-blue {
    background: var(--label-blue);
  }
  .blur {
    color: var(--color-danger);
    font-size: 0.7rem;
  }
  .xmp {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 0.7rem;
    align-items: center;
    padding: 0.55rem 0.8rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper);
    font-size: 0.85rem;
  }
  .primary {
    background: var(--color-accent);
    color: var(--color-accent-ink);
    border: 1px solid var(--color-accent);
  }
  .video {
    position: relative;
    display: block;
  }
  .duration {
    position: absolute;
    right: 0.3rem;
    bottom: 0.3rem;
    padding: 0.05rem 0.3rem;
    border-radius: 3px;
    background: color-mix(in oklch, var(--color-ink) 70%, transparent);
    color: var(--color-paper);
    font-size: 0.7rem;
  }
  .session-name {
    margin-left: 0.4rem;
    font: inherit;
    padding: 0.2rem 0.45rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper);
    color: var(--color-ink);
  }
  .reasons {
    flex-basis: 100%;
    margin: 0;
    padding-left: 1rem;
  }
  .best {
    color: var(--color-accent);
    font-size: 0.7rem;
    font-weight: 600;
  }
  .histogram {
    width: 8rem;
    height: 2rem;
    fill: var(--color-ink-2);
    background: var(--color-paper-3);
    border-radius: 3px;
  }
  .blur-text {
    color: var(--color-danger);
  }
  .threshold {
    width: 4.5rem;
    margin-left: 0.35rem;
    font: inherit;
    padding: 0.2rem 0.35rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper);
    color: var(--color-ink);
  }
  progress {
    flex: 1 1 10rem;
    accent-color: var(--color-accent);
  }
  .info {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 0.9rem;
    padding: 0.6rem 0.8rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper);
    font-size: 0.85rem;
  }
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    gap: 0.5rem;
    padding: 1rem;
    background: color-mix(in oklch, var(--color-ink) 88%, transparent);
  }
  .side-by-side {
    display: grid;
    grid-template-columns: repeat(var(--count), minmax(0, 1fr));
    gap: 0.5rem;
    min-height: 0;
  }
  .view {
    overflow: hidden;
    display: grid;
    place-items: center;
    min-height: 0;
  }
  .view img {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
  }
  .view.actual {
    overflow: auto;
    place-items: start;
  }
  .view.actual img {
    max-width: none;
    max-height: none;
  }
  .caption {
    color: var(--color-paper);
    font-size: 0.8rem;
    text-align: center;
  }
</style>
