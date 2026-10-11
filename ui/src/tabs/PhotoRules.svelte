<script lang="ts">
  /* Règles d'utilisation de l'Espace Photographe (SPEC-photo §2.0), dans une fenêtre au
     premier plan. Mode « accept » : impossible de passer au mot de passe sans avoir fait
     défiler le texte jusqu'en bas ET coché la case ; « Refuser » ramène à Organizer.
     Mode « read » : simple consultation, refermable. */
  import { RULES } from "../lib/photoRules";
  import { i18n, t } from "../lib/i18n.svelte";

  let {
    mode,
    busy = false,
    onaccept,
    onrefuse,
    onclose,
  }: { mode: "accept" | "read"; busy?: boolean; onaccept?: () => void; onrefuse?: () => void; onclose?: () => void } = $props();

  const text = $derived(RULES[i18n.lang]);
  let box = $state<HTMLElement>();
  let bottom = $state(false);
  let ticked = $state(false);

  /** Lu jusqu'en bas, ou texte entier visible sans défiler. Sans mise en page réelle
      (hauteur nulle), rien n'est considéré comme lu. */
  function check() {
    if (box && box.scrollHeight > 0 && box.scrollTop + box.clientHeight >= box.scrollHeight - 4) bottom = true;
  }

  $effect(() => {
    if (!box) return;
    check();
    // Le texte reçoit le focus : les flèches et Page suivante le font défiler au clavier.
    box.focus();
  });

  function onkeydown(event: KeyboardEvent) {
    if (mode === "read" && event.key === "Escape") onclose?.();
  }
</script>

<svelte:window {onkeydown} onresize={check} />

<div class="backdrop">
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="photo-rules-title">
    <h2 id="photo-rules-title">{text.title}</h2>
    <!-- Zone qui défile : elle doit pouvoir recevoir le focus pour défiler au clavier (WCAG 2.1.1). -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="text" bind:this={box} onscroll={check} tabindex="0" role="region" aria-label={text.title}>
      {#each text.rules as rule (rule.title)}
        <h3>{rule.title}</h3>
        <p>{rule.text}</p>
      {/each}
    </div>
    {#if mode === "accept"}
      <label class="check"><input type="checkbox" bind:checked={ticked} /> {t("J'ai lu toutes les règles")}</label>
      {#if !bottom}<p class="hint" role="status">{t("Fais défiler le texte jusqu'en bas pour pouvoir accepter.")}</p>{/if}
      <div class="actions">
        <button class="ghost" onclick={() => onrefuse?.()} disabled={busy}>{t("Refuser")}</button>
        <button class="primary" onclick={() => onaccept?.()} disabled={!bottom || !ticked || busy}>{t("J'ai lu et j'accepte")}</button>
      </div>
    {:else}
      <div class="actions">
        <button class="primary" onclick={() => onclose?.()}>{t("Fermer")}</button>
      </div>
    {/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 20;
    display: grid;
    place-items: center;
    padding: 1rem;
    background: color-mix(in oklch, var(--color-ink) 45%, transparent);
  }
  .dialog {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto auto auto;
    gap: 0.75rem;
    width: min(42rem, 100%);
    max-height: min(42rem, calc(100vh - 2rem));
    padding: 1.25rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper);
    color: var(--color-ink-2);
  }
  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-weight: 600;
    font-size: 1.2rem;
    color: var(--color-ink);
  }
  .text {
    overflow-y: auto;
    padding: 0.25rem 0.9rem 0.75rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
    font-size: 0.9rem;
    line-height: 1.5;
  }
  .text h3 {
    margin: 0.9rem 0 0.2rem;
    font-family: var(--font-display);
    font-weight: 500;
    font-size: 0.95rem;
    color: var(--color-ink);
  }
  .text p {
    margin: 0;
  }
  .check {
    display: inline-flex;
    gap: 0.4rem;
    align-items: center;
    font-size: 0.9rem;
    color: var(--color-ink);
  }
  .hint {
    margin: 0;
    font-size: 0.8125rem;
    color: var(--color-muted);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    justify-content: flex-end;
  }
  button {
    font: inherit;
    font-size: 0.875rem;
    border-radius: var(--radius);
    padding: 0.55rem 0.9rem;
    cursor: pointer;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .primary {
    background: var(--color-accent);
    color: var(--color-accent-ink);
    border: 1px solid var(--color-accent);
    font-weight: 500;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
