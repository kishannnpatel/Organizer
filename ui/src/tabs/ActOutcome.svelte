<script lang="ts">
  /* Bilan d'une action de ménage, avec l'annulation à portée de main (sans changer de page). */
  import { undo, type ActResult, type Outcome } from "../lib/api";
  import { pl, t, tb } from "../lib/i18n.svelte";

  let { result, onconfirm, onundone }: { result: ActResult; onconfirm?: () => void; onundone?: () => void } = $props();
  // L'annulation et son erreur valent pour le résultat affiché à ce moment-là : une nouvelle
  // action (nouveau résultat) retrouve son propre bouton « Annuler ».
  let cancelled = $state.raw<{ of: ActResult; outcome: Outcome } | null>(null);
  let failure = $state.raw<{ of: ActResult; message: string } | null>(null);
  const undone = $derived(cancelled?.of === result ? cancelled.outcome : null);
  const error = $derived(failure?.of === result ? failure.message : "");
  let busy = $state(false);

  async function cancel() {
    const of = result;
    failure = null;
    busy = true;
    const r = await undo();
    busy = false;
    if (r.ok) {
      cancelled = { of, outcome: r.value };
      onundone?.();
    } else failure = { of, message: r.error };
  }
</script>

<section class="outcome" role="status">
  <h3>{pl(result.done.length, "action effectuée", "actions effectuées")}</h3>
  <ul>
    {#each result.done as item, i (i)}
      <li><span class="mono">{item.path.normalize("NFC")}</span> <span class="ok">- {tb(item.detail)}</span></li>
    {/each}
    {#each [...result.failed, ...result.refused] as item, i (i)}
      <li><span class="mono">{item.path.normalize("NFC")}</span> <span class="danger-text">- {tb(item.detail)}</span></li>
    {/each}
  </ul>
  {#if result.needs_second_confirmation && onconfirm}
    <p>{t("Lot important : confirme une seconde fois pour mettre ces éléments à la corbeille.")}</p>
    <button class="primary" onclick={onconfirm}>{t("Je confirme une seconde fois")}</button>
  {/if}
  {#if result.done.length > 0}
    {#if undone}
      <p class="small ok">{t(undone.moved.length === 1 ? "Annulé : {n} à sa place." : "Annulé : {n} à leur place.", { n: pl(undone.moved.length, "élément revenu", "éléments revenus") })}</p>
    {:else}
      <div class="row">
        <button class="ghost" onclick={cancel} disabled={busy}>{busy ? t("Annulation…") : t("Annuler")}</button>
        <span class="muted small">{t("Tout revient à sa place, la corbeille comprise.")}</span>
      </div>
    {/if}
  {/if}
  {#if error}<p class="danger-text small" role="alert">{tb(error)}</p>{/if}
</section>

<style>
  .row {
    display: flex;
    gap: 0.75rem;
    align-items: center;
    flex-wrap: wrap;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
