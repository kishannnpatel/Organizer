<script lang="ts">
  import { t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  /* « Même plus tard, je veux savoir où sont mes fichiers » : tout vient du journal. */
  import { history, reveal, type History, type HistoryRow } from "../lib/api";

  let data = $state<History | null>(null);
  let filter = $state("");
  let error = $state("");

  async function load() {
    error = "";
    const r = await history();
    if (r.ok) data = r.value;
    else error = r.error;
  }
  load();

  const fold = (s: string) =>
    s
      .normalize("NFD")
      .replace(/\p{M}/gu, "")
      .toLowerCase();
  const matches = (row: HistoryRow) => {
    const words = fold(filter).split(/\s+/).filter(Boolean);
    const haystack = fold(`${row.name} ${row.original} ${row.now ?? ""} ${row.detail}`);
    return words.every((w) => haystack.includes(w));
  };
  const moved = $derived(data ? data.moved.filter(matches) : []);
  const left = $derived(data ? data.left.filter(matches) : []);
  const apps = $derived(left.filter((r) => r.name.toLowerCase().endsWith(".app")));
  const others = $derived(left.filter((r) => !r.name.toLowerCase().endsWith(".app")));

  async function show(path: string) {
    const r = await reveal(path);
    if (!r.ok) error = r.error;
  }
</script>

{#snippet line(row: HistoryRow)}
  <li class="card">
    <div class="what">
      <span class="strong">{row.name} <span class="pill">{tb(row.status)}</span></span>
      <span class="mono">{#if row.now && row.still_there}<PathLink path={row.now} />{:else}{row.now ?? t("dans la corbeille")}{/if}</span>
      <span class="muted small">{row.date} · {tb(row.detail)}</span>
    </div>
    {#if row.now && row.still_there}
      <button class="ghost" onclick={() => show(row.now ?? "")}>{t("Montrer")}</button>
    {/if}
  </li>
{/snippet}

<div class="tab">
  <div class="row">
    <input class="path" type="search" placeholder={t("Filtrer : facture, .app, Captures…")} bind:value={filter} aria-label={t("Filtrer l'historique")} />
    <button class="ghost" onclick={load}>{t("Actualiser")}</button>
  </div>
  <p class="muted small">{t("Chaque fichier rangé, archivé, mis à la corbeille ou laissé en place, avec sa place actuelle. Calculé à partir du journal, jamais estimé.")}</p>
  {#if error}<p class="notice" role="alert">{tb(error)}</p>{/if}
  {#if data}
    {#if apps.length > 0}
      <h3>{t("Applications ({n})", { n: apps.length })}</h3>
      <p class="muted small">{t("Organizer ne déplace jamais une application : elle est restée là où elle était.")}</p>
      <ul class="cards">{#each apps as row, i (i)}{@render line(row)}{/each}</ul>
    {/if}
    <h3>{t("Fichiers rangés ({n})", { n: moved.length })}</h3>
    {#if moved.length === 0}<p class="empty">{t("Rien pour l'instant : range un dossier depuis l'onglet Ranger.")}</p>{/if}
    <ul class="cards">{#each moved as row, i (i)}{@render line(row)}{/each}</ul>
    {#if others.length > 0}
      <h3>{t("Laissés en place ({n}) — et pourquoi", { n: others.length })}</h3>
      <ul class="cards">{#each others as row, i (i)}{@render line(row)}{/each}</ul>
    {/if}
  {/if}
</div>

<style>
  .what {
    display: grid;
    gap: 0.15rem;
    min-width: 0;
    flex: 1;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
  .pill {
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    border: 1px solid var(--color-rule-2);
    border-radius: 999px;
    padding: 0.05rem 0.45rem;
    margin-left: 0.3rem;
    color: var(--color-muted);
    font-weight: 400;
  }
</style>
