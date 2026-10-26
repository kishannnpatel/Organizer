<script lang="ts">
  /* Recherche, deux façons : par mots et par sens dans les noms (dossiers habituels ou un
     dossier choisi), ou par le site d'où vient un fichier (adresse notée par macOS au
     téléchargement, index Spotlight). Aucune requête réseau, rien n'est modifié. */
  import { search, searchOrigin, type Found, type Item } from "../lib/api";
  import { t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import ScopeBar from "./ScopeBar.svelte";

  let mode = $state<"nom" | "origine">("nom");
  let query = $state("");
  let found = $state<Found<Item> | null>(null);
  let chosen = $state<string | null>(null);
  let error = $state("");
  let busy = $state(false);

  async function run() {
    if (!query.trim()) return;
    error = "";
    busy = true;
    const r = mode === "nom" ? await search(chosen, query) : await searchOrigin(query);
    busy = false;
    if (r.ok) found = r.value;
    else error = r.error;
  }

  function switchTo(next: "nom" | "origine") {
    if (mode === next) return;
    mode = next;
    found = null;
    error = "";
    query = "";
  }

  function changeScope(root: string | null) {
    chosen = root;
    if (query.trim()) run();
  }
</script>

<div class="tab">
  <div class="modes" role="radiogroup" aria-label={t("Chercher par")}>
    <button class="mode" class:selected={mode === "nom"} role="radio" aria-checked={mode === "nom"} onclick={() => switchTo("nom")}>{t("Par nom")}</button>
    <button class="mode" class:selected={mode === "origine"} role="radio" aria-checked={mode === "origine"} onclick={() => switchTo("origine")}>{t("Par site d'origine")}</button>
  </div>
  <div class="row">
    <input
      class="path"
      type="search"
      placeholder={mode === "nom" ? t("la facture d'énergie de mars") : t("caf, impots.gouv.fr, ameli…")}
      bind:value={query}
      onkeydown={(e) => e.key === "Enter" && !busy && run()}
      aria-label={mode === "nom" ? t("Recherche") : t("Site d'origine")}
    />
    <button class="primary" onclick={run} disabled={busy || query.trim() === ""}>{busy ? t("Je cherche…") : t("Chercher")}</button>
  </div>
  {#if mode === "nom"}
    <ScopeBar scope={found?.scope ?? [t("Bureau, Documents, Téléchargements…")]} {chosen} {busy} onchange={changeScope} />
    <p class="muted small">{t("Recherche locale par mots et rapprochements de sens (énergie → électricité, EDF…). Aucune requête réseau.")}</p>
  {:else}
    <p class="muted small">{t("macOS note l'adresse d'où vient chaque fichier téléchargé avec un navigateur. Organizer la lit dans l'index Spotlight, pour tout le Mac ; rien ne part sur le réseau.")}</p>
  {/if}
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if found}
    {#if found.rows.length === 0}<p class="empty">{t("Rien trouvé.")}</p>{/if}
    <ul class="cards">
      {#each found.rows as hit (hit.path)}
        <li class="card"><span class="mono strong"><PathLink path={hit.path} root={found.root} /></span><span class="muted small detail">{tb(hit.detail)}</span></li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .modes {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .mode {
    background: var(--color-paper-2);
    border: 1px solid var(--color-rule-2);
    color: var(--color-ink);
  }
  .mode.selected {
    border-color: var(--color-accent);
    box-shadow: inset 0 0 0 1px var(--color-accent);
    font-weight: 500;
  }
  .detail {
    overflow-wrap: anywhere;
    min-width: 0;
  }
</style>
