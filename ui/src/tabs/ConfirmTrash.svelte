<script lang="ts">
  /* Confirmation avant la corbeille : le premier clic montre ce qui va partir, le second agit.
     (« Suppression = corbeille native uniquement, après confirmation. ») */
  import { t } from "../lib/i18n.svelte";

  let {
    label,
    count,
    trash = count,
    disabled = false,
    onconfirm,
  }: {
    label: string;
    /** Éléments concernés par le bouton. */
    count: number;
    /** Dont ceux qui vont à la corbeille (les autres sont archivés). */
    trash?: number;
    disabled?: boolean;
    onconfirm: () => void;
  } = $props();
  let asking = $state(false);
</script>

{#if asking}
  <div class="confirm" role="alertdialog" aria-label={t("Confirmation")}>
    <span>
      {trash === count
        ? t("Mettre {n} élément(s) à la corbeille ? Tout reste restaurable avec « Annuler ».", { n: count })
        : t("Mettre {n} élément(s) à la corbeille et en archiver {a} ? Tout reste restaurable avec « Annuler ».", { n: trash, a: count - trash })}
    </span>
    <button
      class="primary"
      onclick={() => {
        asking = false;
        onconfirm();
      }}>{t("Oui, à la corbeille")}</button
    >
    <button class="ghost" onclick={() => (asking = false)}>{t("Non")}</button>
  </div>
{:else}
  <button class="primary" onclick={() => (asking = true)} disabled={disabled || count === 0}>{label} ({count})</button>
{/if}

<style>
  .confirm {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
    align-items: center;
    padding: 0.6rem 0.75rem;
    border: 1px solid var(--color-danger);
    border-radius: var(--radius);
    background: var(--color-paper-2);
    color: var(--color-ink);
    font-size: 0.875rem;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
