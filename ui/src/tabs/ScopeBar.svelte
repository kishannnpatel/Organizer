<script lang="ts">
  /* Où une analyse de ménage cherche : les dossiers habituels (par défaut, l'app cherche
     toute seule) ou un dossier choisi. */
  import { pickFolder } from "../lib/api";
  import { folderLabel, t } from "../lib/i18n.svelte";

  let {
    scope,
    chosen,
    busy,
    onchange,
  }: { scope: string[]; chosen: string | null; busy: boolean; onchange: (root: string | null) => void } = $props();
  let error = $state("");

  async function choose() {
    error = "";
    const r = await pickFolder();
    if (!r.ok) error = r.error;
    else if (r.value) onchange(r.value);
  }
</script>

<div class="scope">
  <p class="muted small">
    {#if chosen}
      {t("Recherche dans {d}.", { d: chosen })}
    {:else}
      {t("Suggestions trouvées toutes seules dans tes dossiers habituels : {d}.", { d: scope.map(folderLabel).join(", ") || "…" })}
    {/if}
  </p>
  <div class="row">
    <button class="ghost" onclick={choose} disabled={busy}>{t("Chercher dans un autre dossier…")}</button>
    {#if chosen}<button class="ghost" onclick={() => onchange(null)} disabled={busy}>{t("Revenir aux suggestions")}</button>{/if}
  </div>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
</div>

<style>
  .scope {
    display: grid;
    gap: 0.4rem;
  }
  .scope p {
    margin: 0;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
