<script lang="ts">
  /* Hallmark · pre-emit critique: P4 H4 E4 S4 R5 V4
     Espace disque : dès l'ouverture, ce qui prend de la place dans le dossier personnel.
     Un clic sur un dossier descend dedans ; « Choisir un dossier… » mesure n'importe lequel.
     En bas, le détail par type et les plus gros fichiers du dossier affiché. Lecture seule. */
  import { disk, pickFolder, reveal, space, systemData, type Disk, type Space, type SpaceRow, type SystemPlace } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import { squarify } from "../lib/treemap";

  let view = $state<Space | null>(null);
  let details = $state<Disk | null>(null);
  let error = $state("");
  let busy = $state(false);
  let measuring = $state("");

  async function open(path: string | null) {
    error = "";
    details = null;
    busy = true;
    measuring = path ?? "~";
    const r = await space(path);
    busy = false;
    if (r.ok) view = r.value;
    else error = r.error;
  }
  open(null);

  async function choose() {
    const r = await pickFolder();
    if (!r.ok) error = r.error;
    else if (r.value) await open(r.value);
  }

  async function analyse() {
    if (!view) return;
    error = "";
    busy = true;
    const r = await disk(view.path);
    busy = false;
    if (r.ok) details = r.value;
    else error = r.error;
  }

  /** Fil d'Ariane : chaque dossier parent, depuis le dossier personnel s'il le contient. */
  const crumbs = $derived.by(() => {
    if (!view) return [] as [string, string][];
    const inHome = view.path === view.home || view.path.startsWith(`${view.home}/`);
    const base = inHome ? view.home : "";
    const rest = view.path.slice(base.length).split("/").filter(Boolean);
    const out: [string, string][] = [[base || "/", inHome ? t("Dossier personnel") : "/"]];
    let acc = base;
    for (const part of rest) {
      acc = `${acc}/${part}`;
      out.push([acc, part]);
    }
    return out;
  });
  const share = (bytes: number, total: number) => (total > 0 ? Math.max(0.5, (bytes / total) * 100) : 0);

  /* Carte de l'espace (à la DaisyDisk) : une case par élément, surface proportionnelle à la
     place mesurée. Au-delà de MAP_TILES éléments, les plus petits sont regroupés en une case. */
  const MAP_W = 1600;
  const MAP_H = 560;
  const MAP_TILES = 40;
  type MapItem = { entry: SpaceRow | null; label: string; bytes: number };
  const tiles = $derived.by(() => {
    if (!view) return [];
    const measured = view.entries.filter((e) => !e.protected && e.bytes > 0);
    const shown: MapItem[] = measured.slice(0, MAP_TILES - 1).map((e) => ({ entry: e, label: e.is_dir ? `${e.name}/` : e.name, bytes: e.bytes }));
    const rest = measured.slice(MAP_TILES - 1);
    if (rest.length === 1 && rest[0]) shown.push({ entry: rest[0], label: rest[0].name, bytes: rest[0].bytes });
    else if (rest.length > 1) shown.push({ entry: null, label: pl(rest.length, "autre élément", "autres éléments"), bytes: rest.reduce((s, e) => s + e.bytes, 0) });
    return squarify(shown, (m) => m.bytes, MAP_W, MAP_H);
  });

  /* « Données système » : mesurées à la demande (plusieurs secondes), en lecture seule. */
  let system = $state<{ places: SystemPlace[]; snapshots: number | null } | null>(null);
  let systemBusy = $state(false);
  async function measureSystem() {
    error = "";
    systemBusy = true;
    const r = await systemData();
    systemBusy = false;
    if (r.ok) system = r.value;
    else error = r.error;
  }
  const systemMax = $derived(system ? Math.max(1, ...system.places.map((p) => p.bytes ?? 0)) : 1);

  async function openTile(item: MapItem) {
    if (!item.entry) return;
    if (item.entry.is_dir) await open(item.entry.path);
    else {
      const r = await reveal(item.entry.path);
      if (!r.ok) error = r.error;
    }
  }
</script>

<div class="tab">
  <div class="row">
    <nav class="crumbs" aria-label={t("Dossier mesuré")}>
      {#each crumbs as [path, label], i (path)}
        {#if i > 0}<span class="muted" aria-hidden="true">/</span>{/if}
        <button class="crumb" onclick={() => open(path)} disabled={busy} aria-current={i === crumbs.length - 1 ? "page" : undefined}>{label}</button>
      {/each}
    </nav>
  </div>
  <div class="row">
    {#if view?.parent}<button class="ghost" onclick={() => open(view?.parent ?? null)} disabled={busy}>{t("↑ Dossier parent")}</button>{/if}
    <button class="ghost" onclick={choose} disabled={busy}>{t("Choisir un dossier…")}</button>
    <button class="ghost" onclick={() => open(null)} disabled={busy}>{t("Dossier personnel")}</button>
  </div>

  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if busy && !details}
    <p class="muted" role="status">{t("Mesure de {p}… (un gros dossier peut prendre quelques secondes)", { p: measuring })}</p>
  {/if}

  {#if view && !busy}
    <p class="muted">
      <strong class="total">{formatSize(view.total)}</strong>
      {t("dans {p}", { p: view.path })}{view.complete ? "" : ` · ${t("mesure arrêtée au bout de 40 s : tailles minimales")}`}
    </p>
    {#if view.entries.length === 0}<p class="empty">{t("Ce dossier est vide.")}</p>{/if}
    {#if tiles.length > 1}
      <div class="map" role="group" aria-label={t("Carte de l'espace occupé")}>
        {#each tiles as tile, i (tile.item.entry?.path ?? `reste-${i}`)}
          {@const label = `${tile.item.label} · ${formatSize(tile.item.bytes)}`}
          <button
            class="tile"
            class:folder={tile.item.entry?.is_dir}
            class:rest={!tile.item.entry}
            class:alt={i % 2 === 1}
            style:left="{(tile.x / MAP_W) * 100}%"
            style:top="{(tile.y / MAP_H) * 100}%"
            style:width="{(tile.w / MAP_W) * 100}%"
            style:height="{(tile.h / MAP_H) * 100}%"
            title={tile.item.entry?.is_dir ? t("{l} - cliquer pour voir ce qu'il contient", { l: label }) : tile.item.entry ? t("{l} - cliquer pour le montrer dans le Finder", { l: label }) : label}
            aria-label={label}
            disabled={busy || !tile.item.entry}
            onclick={() => openTile(tile.item)}
          >
            {#if tile.w / MAP_W > 0.09 && tile.h / MAP_H > 0.12}
              <span class="tile-name">{tile.item.label}</span>
              <span class="tile-size">{formatSize(tile.item.bytes)}</span>
            {/if}
          </button>
        {/each}
      </div>
    {/if}
    <ul class="space-list">
      {#each view.entries as entry (entry.path)}
        <li>
          <span class="name">
            {#if entry.is_dir && !entry.protected}
              <button class="dir" onclick={() => open(entry.path)} title={t("Voir ce qui prend de la place dans {p}", { p: entry.name })}>{entry.name}/</button>
            {:else}
              <PathLink path={entry.path} label={entry.name} />
            {/if}
            {#if entry.hidden}<span class="pill">{t("caché")}</span>{/if}
            {#if entry.protected}<span class="pill" title={t("Données des applications ou photothèque : macOS les protège, Organizer n'y entre pas.")}>{t("protégé")}</span>{/if}
          </span>
          <span class="bar"><span style:width="{share(entry.bytes, view.total)}%"></span></span>
          <span class="mono small size">{entry.protected ? t("non mesuré") : `${entry.complete ? "" : "≥ "}${formatSize(entry.bytes)}`}</span>
          <span class="muted small count">{entry.is_dir ? pl(entry.files, "fichier") : ""}</span>
          <span class="finder">{#if entry.is_dir}<PathLink path={entry.path} label={t("Finder")} />{/if}</span>
        </li>
      {/each}
    </ul>
    <div class="row">
      <button class="primary" onclick={analyse} disabled={busy}>{t("Détail par type et plus gros fichiers")}</button>
      <span class="muted small">{t("Lecture seule : rien n'est déplacé ni supprimé ici.")}</span>
    </div>
  {/if}

  <section class="system" aria-label={t("Données système")}>
    <h3>{t("« Données système » : ce que macOS ne détaille pas")}</h3>
    <p class="muted small">{t("Réglages › Stockage range sous ce nom des caches, des sauvegardes d'iPhone, des fichiers de développement… Organizer les mesure dans ton dossier personnel et dit comment les réduire. Il n'y touche pas : c'est la Bibliothèque.")}</p>
    {#if !system}
      <button class="ghost" onclick={measureSystem} disabled={systemBusy}>{systemBusy ? t("Mesure en cours…") : t("Mesurer")}</button>
    {:else}
      <ul class="system-list">
        {#each system.places as place (place.id)}
          <li>
            <div class="what">
              <span class="strong">{t(place.label)}</span>
              <span class="mono muted small">{place.path}</span>
              <span class="small">{t(place.advice)}</span>
            </div>
            <span class="bar"><span style:width="{place.bytes === null ? 0 : Math.max(0.5, (place.bytes / systemMax) * 100)}%"></span></span>
            <span class="mono small size">
              {place.bytes === null ? t("accès refusé par macOS") : `${place.complete ? "" : "≥ "}${formatSize(place.bytes)}`}
            </span>
          </li>
        {/each}
        {#if system.snapshots !== null}
          <li>
            <div class="what">
              <span class="strong">{t("Instantanés locaux de Time Machine")}</span>
              <span class="small">{t("macOS les supprime seul quand la place manque ; il n'en donne pas la taille sans droits administrateur.")}</span>
            </div>
            <span></span>
            <span class="mono small size">{pl(system.snapshots, "instantané", "instantanés")}</span>
          </li>
        {/if}
      </ul>
      {#if system.places.some((p) => p.bytes === null)}
        <p class="muted small">{t("« Accès refusé » : macOS protège ces dossiers ; Réglages Système › Confidentialité et sécurité › Accès complet au disque permet à Organizer de les mesurer.")}</p>
      {/if}
      <button class="ghost" onclick={measureSystem} disabled={systemBusy}>{systemBusy ? t("Mesure en cours…") : t("Mesurer à nouveau")}</button>
    {/if}
  </section>

  {#if details}
    <p class="muted">{t("{s} mesurés", { s: formatSize(details.total) })} · {pl(details.files, "fichier")}</p>
    <h3>{t("Par type")}</h3>
    <ul class="bars">
      {#each details.by_type as [name, bytes] (name)}
        <li><span>{name}</span><span class="bar"><span style:width="{share(bytes, details.total)}%"></span></span><span class="mono small">{formatSize(bytes)}</span></li>
      {/each}
    </ul>
    <h3>{t("Plus gros fichiers")}</h3>
    <ul class="bars">
      {#each details.largest_files as [name, bytes] (name)}
        <li><span class="mono"><PathLink path={name} root={view?.path ?? ""} /></span><span class="bar"><span style:width="{share(bytes, details.total)}%"></span></span><span class="mono small">{formatSize(bytes)}</span></li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem;
    font-family: var(--font-mono);
    font-size: 0.8125rem;
    min-width: 0;
  }
  .crumb {
    background: none;
    border: none;
    padding: 0.15rem 0.25rem;
    color: var(--color-accent);
    overflow-wrap: anywhere;
    white-space: normal;
  }
  .crumb[aria-current="page"] {
    color: var(--color-ink);
    font-weight: 600;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
  .total {
    font-family: var(--font-display);
    font-size: 1.5rem;
    color: var(--color-ink);
    margin-right: 0.4rem;
  }
  .space-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.15rem;
  }
  .space-list li {
    display: grid;
    grid-template-columns: minmax(0, 16rem) minmax(0, 1fr) 6.5rem 6rem 4rem;
    gap: 0.75rem;
    align-items: center;
    padding: 0.35rem 0.5rem;
    border-radius: var(--radius);
  }
  .space-list li:hover {
    background: var(--color-paper-2);
  }
  .name {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    min-width: 0;
    font-family: var(--font-mono);
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }
  .dir {
    background: none;
    border: none;
    padding: 0;
    color: var(--color-ink);
    font: inherit;
    font-weight: 600;
    text-align: left;
    cursor: pointer;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .dir:hover {
    color: var(--color-accent);
  }
  .bar {
    height: 0.6rem;
    background: var(--color-paper-3);
    border-radius: 999px;
    overflow: hidden;
  }
  .bar > span {
    display: block;
    height: 100%;
    background: var(--color-accent);
  }
  .size {
    text-align: right;
    color: var(--color-ink);
  }
  .finder {
    font-size: 0.75rem;
  }
  .pill {
    font-family: var(--font-mono);
    font-size: 0.625rem;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    border: 1px solid var(--color-rule-2);
    border-radius: 999px;
    padding: 0 0.35rem;
    color: var(--color-muted);
  }
  /* Carte : cases séparées par un filet de la couleur du fond ; dossiers en couleur
     principale (on y descend d'un clic), fichiers en gris, reste regroupé en hachures. */
  .map {
    position: relative;
    width: 100%;
    aspect-ratio: 1600 / 560;
    min-height: 9rem;
    margin: 0.75rem 0 1rem;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--color-paper-3);
  }
  .tile {
    position: absolute;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: flex-start;
    gap: 0.1rem;
    padding: 0.35rem 0.45rem;
    border: 1px solid var(--color-paper);
    border-radius: 0;
    background: var(--color-rule-2);
    color: var(--color-ink);
    overflow: hidden;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }
  .tile.folder {
    background: color-mix(in oklch, var(--color-accent) 78%, var(--color-paper));
    color: var(--color-accent-ink);
  }
  /* Une case sur deux un peu plus claire : deux dossiers voisins se distinguent. */
  .tile.folder.alt {
    background: color-mix(in oklch, var(--color-accent) 62%, var(--color-paper));
  }
  .tile.alt:not(.folder):not(.rest) {
    background: var(--color-rule);
  }
  .tile.rest {
    background: repeating-linear-gradient(135deg, var(--color-paper-3) 0 6px, var(--color-rule) 6px 12px);
    cursor: default;
  }
  .tile:not(:disabled):hover,
  .tile:focus-visible {
    outline: 2px solid var(--color-ink);
    outline-offset: -2px;
    z-index: 1;
  }
  .tile:disabled {
    opacity: 1;
  }
  .tile-name {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    font-family: var(--font-mono);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .tile-size {
    font-family: var(--font-mono);
    font-size: 0.6875rem;
  }
  .system {
    margin-top: 1.5rem;
    padding-top: 0.75rem;
    border-top: 1px solid var(--color-rule);
  }
  .system-list {
    list-style: none;
    margin: 0 0 0.75rem;
    padding: 0;
    display: grid;
    gap: 0.5rem;
  }
  .system-list li {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 12rem) 9rem;
    gap: 0.75rem;
    align-items: center;
  }
  .system-list .what {
    display: grid;
    gap: 0.1rem;
    min-width: 0;
  }
  @media (max-width: 760px) {
    .system-list li {
      grid-template-columns: minmax(0, 1fr) 7rem;
    }
    .system-list .bar {
      display: none;
    }
    .space-list li {
      grid-template-columns: minmax(0, 1fr) 5.5rem;
    }
    .space-list .bar,
    .space-list .count,
    .space-list .finder {
      display: none;
    }
  }
</style>
