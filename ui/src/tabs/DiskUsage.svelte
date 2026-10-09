<script lang="ts">
  /* Espace disque : dès l'ouverture, ce qui prend de la place dans le dossier personnel.
     Un clic sur un dossier descend dedans ; « Choisir un dossier… » mesure n'importe lequel.
     En bas, le détail par type et les plus gros fichiers du dossier affiché. Lecture seule. */
  import { disk, pickFolder, space, type Disk, type Space } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";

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
  @media (max-width: 760px) {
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
