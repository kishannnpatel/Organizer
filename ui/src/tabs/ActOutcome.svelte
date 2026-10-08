<script lang="ts">
  import type { ActResult } from "../lib/api";
  import { plural } from "../lib/format";

  let { result, onconfirm }: { result: ActResult; onconfirm?: () => void } = $props();
</script>

<section class="outcome" role="status">
  <h3>{plural(result.done.length, "action effectuée", "actions effectuées")}</h3>
  <ul>
    {#each result.done as item (item.path + item.detail)}
      <li><span class="mono">{item.path}</span> <span class="ok">— {item.detail}</span></li>
    {/each}
    {#each [...result.failed, ...result.refused] as item (item.path + item.detail)}
      <li><span class="mono">{item.path}</span> <span class="danger-text">— {item.detail}</span></li>
    {/each}
  </ul>
  {#if result.needs_second_confirmation && onconfirm}
    <p>Lot important : confirme une seconde fois pour mettre ces éléments à la corbeille.</p>
    <button class="primary" onclick={onconfirm}>Je confirme une seconde fois</button>
  {/if}
  {#if result.done.length > 0}
    <p class="muted small">Tout s'annule avec « Annuler le dernier rangement ».</p>
  {/if}
</section>
