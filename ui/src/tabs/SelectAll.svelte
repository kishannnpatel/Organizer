<script lang="ts">
  /* Sélection en un clic, au-dessus d'une liste à cocher : tout cocher, tout décocher, et
     combien sont cochés. Pour choisir soi-même quelques éléments : « Tout désélectionner »,
     puis cocher ceux que l'on veut. */
  import { t } from "../lib/i18n.svelte";

  let {
    selected,
    total,
    onall,
    onnone,
    disabled = false,
  }: { selected: number; total: number; onall: () => void; onnone: () => void; disabled?: boolean } = $props();
</script>

<div class="select-all" role="group" aria-label={t("Sélection")}>
  <span class="small">{t("{n} sélectionné(s) sur {total}", { n: selected, total })}</span>
  <button class="ghost" onclick={onall} disabled={disabled || selected === total}>{t("Tout sélectionner")}</button>
  <button class="ghost" onclick={onnone} disabled={disabled || selected === 0}>{t("Tout désélectionner")}</button>
</div>

<style>
  .select-all {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: center;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
