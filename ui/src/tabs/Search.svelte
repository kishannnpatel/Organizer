<script lang="ts">
  /* Recherche par mots et par sens dans les noms : par défaut dans les dossiers habituels,
     ou dans un dossier choisi. Aucune requête réseau. */
  import { search, type Found, type Item } from "../lib/api";
  import { t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import ScopeBar from "./ScopeBar.svelte";

  let query = $state("");
  let found = $state<Found<Item> | null>(null);
  let chosen = $state<string | null>(null);
  let error = $state("");
  let busy = $state(false);

  async function run() {
    if (!query.trim()) return;
    error = "";
    busy = true;
    const r = await search(chosen, query);
    busy = false;
    if (r.ok) found = r.value;
    else error = r.error;
  }

  function changeScope(root: string | null) {
    chosen = root;
    if (query.trim()) run();
  }
</script>

<div class="tab">
  <div class="row">
    <input
      class="path"
      type="search"
      placeholder={t("la facture d'énergie de mars")}
      bind:value={query}
      onkeydown={(e) => e.key === "Enter" && !busy && run()}
      aria-label={t("Recherche")}
    />
    <button class="primary" onclick={run} disabled={busy || query.trim() === ""}>{busy ? t("Je cherche…") : t("Chercher")}</button>
  </div>
  <ScopeBar scope={found?.scope ?? [t("Bureau, Documents, Téléchargements…")]} {chosen} {busy} onchange={changeScope} />
  <p class="muted small">{t("Recherche locale par mots et rapprochements de sens (énergie → électricité, EDF…). Aucune requête réseau.")}</p>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if found}
    {#if found.rows.length === 0}<p class="empty">{t("Rien trouvé.")}</p>{/if}
    <ul class="cards">
      {#each found.rows as hit (hit.path)}
        <li class="card"><span class="mono strong"><PathLink path={hit.path} root={found.root} /></span><span class="muted small">{tb(hit.detail)}</span></li>
      {/each}
    </ul>
  {/if}
</div>
