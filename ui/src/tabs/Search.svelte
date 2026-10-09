<script lang="ts">
  import { t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import { search, type Item } from "../lib/api";

  let { root }: { root: string } = $props();
  let query = $state("");
  let hits = $state<Item[] | null>(null);
  let error = $state("");
  let busy = $state(false);

  async function run() {
    error = "";
    busy = true;
    const r = await search(root, query);
    busy = false;
    if (r.ok) hits = r.value;
    else error = r.error;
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
    <button class="primary" onclick={run} disabled={busy || root.trim() === "" || query.trim() === ""}>{t("Chercher")}</button>
  </div>
  <p class="muted small">{t("Recherche locale par mots et rapprochements de sens (énergie → électricité, EDF…). Aucune requête réseau.")}</p>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if hits}
    {#if hits.length === 0}<p class="empty">{t("Rien trouvé.")}</p>{/if}
    <ul class="cards">
      {#each hits as hit (hit.path)}
        <li class="card"><span class="mono strong"><PathLink path={hit.path} {root} /></span><span class="muted small">{tb(hit.detail)}</span></li>
      {/each}
    </ul>
  {/if}
</div>
