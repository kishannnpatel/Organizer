<script lang="ts">
  import { pl, t, tb } from "../lib/i18n.svelte";
  import type { ActResult } from "../lib/api";

  let { result, onconfirm }: { result: ActResult; onconfirm?: () => void } = $props();
</script>

<section class="outcome" role="status">
  <h3>{pl(result.done.length, "action effectuée", "actions effectuées")}</h3>
  <ul>
    {#each result.done as item, i (i)}
      <li><span class="mono">{item.path.normalize("NFC")}</span> <span class="ok">— {tb(item.detail)}</span></li>
    {/each}
    {#each [...result.failed, ...result.refused] as item, i (i)}
      <li><span class="mono">{item.path.normalize("NFC")}</span> <span class="danger-text">— {tb(item.detail)}</span></li>
    {/each}
  </ul>
  {#if result.needs_second_confirmation && onconfirm}
    <p>{t("Lot important : confirme une seconde fois pour mettre ces éléments à la corbeille.")}</p>
    <button class="primary" onclick={onconfirm}>{t("Je confirme une seconde fois")}</button>
  {/if}
  {#if result.done.length > 0}
    <p class="muted small">{t("Tout s'annule avec « Annuler le dernier rangement ».")}</p>
  {/if}
</section>
