<script lang="ts">
  /* Apparence : thème, couleur principale, police et taille du texte. Chaque choix s'applique
     tout de suite à toute l'application et reste retenu au prochain lancement. */
  import {
    appearance,
    resetAppearance,
    setAppearance,
    type Accent,
    type Font,
    type Size,
    type Theme,
  } from "../lib/appearance.svelte";
  import { t } from "../lib/i18n.svelte";

  const THEMES: [Theme, string, string][] = [
    ["systeme", "Comme le Mac", "suit le réglage clair / sombre du système"],
    ["clair", "Clair", "fond clair, texte foncé"],
    ["sombre", "Sombre", "fond foncé, reposant le soir"],
  ];
  const ACCENTS: [Accent, string][] = [
    ["cobalt", "Cobalt (d'origine)"],
    ["emeraude", "Émeraude"],
    ["violet", "Violet"],
    ["ambre", "Ambre"],
    ["rose", "Rose"],
    ["graphite", "Graphite"],
  ];
  const FONTS: [Font, string][] = [
    ["defaut", "D'origine (Inter, Space Grotesk)"],
    ["systeme", "Système (San Francisco)"],
    ["arrondie", "Arrondie"],
    ["avenir", "Avenir"],
    ["empattements", "À empattements (New York, Georgia)"],
    ["lisible", "Très lisible (Verdana)"],
    ["machine", "Machine à écrire (monospace)"],
  ];
  const SIZES: [Size, string][] = [
    ["petit", "Petit"],
    ["normal", "Normal"],
    ["grand", "Grand"],
    ["tres-grand", "Très grand"],
  ];
</script>

<div class="tab appearance">
  <section aria-labelledby="titre-theme">
    <h3 id="titre-theme">{t("Thème")}</h3>
    <div class="choices-grid" role="radiogroup" aria-labelledby="titre-theme">
      {#each THEMES as [id, label, hint] (id)}
        <button
          class="choice theme-{id}"
          class:selected={appearance.theme === id}
          role="radio"
          aria-checked={appearance.theme === id}
          onclick={() => setAppearance("theme", id)}
        >
          <span class="sample" aria-hidden="true"><span></span><span></span><span></span></span>
          <span class="strong">{t(label)}</span>
          <span class="muted small">{t(hint)}</span>
        </button>
      {/each}
    </div>
  </section>

  <section aria-labelledby="titre-couleur">
    <h3 id="titre-couleur">{t("Couleur principale")}</h3>
    <p class="muted small">{t("Boutons, liens, menu actif et coin « Mon Mac ».")}</p>
    <div class="swatches" role="radiogroup" aria-labelledby="titre-couleur">
      {#each ACCENTS as [id, label] (id)}
        <button
          class="swatch"
          class:selected={appearance.accent === id}
          role="radio"
          aria-checked={appearance.accent === id}
          onclick={() => setAppearance("accent", id)}
        >
          <span class="dot" style:background="var(--swatch-{id})" aria-hidden="true"></span>
          {t(label)}
        </button>
      {/each}
    </div>
  </section>

  <section aria-labelledby="titre-police">
    <h3 id="titre-police">{t("Police du texte")}</h3>
    <div class="fonts" role="radiogroup" aria-labelledby="titre-police">
      {#each FONTS as [id, label] (id)}
        <button
          class="font-choice"
          style:--sample-font="var(--font-choice-{id})"
          class:selected={appearance.font === id}
          role="radio"
          aria-checked={appearance.font === id}
          onclick={() => setAppearance("font", id)}
        >
          <span class="font-name">{t(label)}</span>
          <span class="font-sample">{t("Ranger, retrouver, faire le ménage — 0123456789")}</span>
        </button>
      {/each}
    </div>
  </section>

  <section aria-labelledby="titre-taille">
    <h3 id="titre-taille">{t("Taille du texte")}</h3>
    <div class="swatches" role="radiogroup" aria-labelledby="titre-taille">
      {#each SIZES as [id, label] (id)}
        <button class="swatch" class:selected={appearance.size === id} role="radio" aria-checked={appearance.size === id} onclick={() => setAppearance("size", id)}>
          {t(label)}
        </button>
      {/each}
    </div>
  </section>

  <div class="row">
    <button class="ghost" onclick={resetAppearance}>{t("Revenir aux réglages d'origine")}</button>
    <span class="muted small">{t("Chaque choix s'applique tout de suite et reste retenu sur cet ordinateur.")}</span>
  </div>
</div>

<style>
  .appearance {
    gap: 1.5rem;
  }
  section h3 {
    margin-top: 0;
  }
  section p {
    margin: 0 0 0.5rem;
  }
  .choices-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 13rem), 1fr));
    gap: 0.75rem;
  }
  .choice,
  .swatch,
  .font-choice {
    font: inherit;
    text-align: left;
    cursor: pointer;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper-2);
    color: var(--color-ink);
  }
  .choice {
    display: grid;
    gap: 0.3rem;
    padding: 0.75rem;
  }
  .selected {
    border-color: var(--color-accent);
    box-shadow: 0 0 0 1px var(--color-accent);
  }
  /* Vignette du thème : trois bandes (fond, carte, accent). */
  .sample {
    display: grid;
    grid-template-columns: 2fr 1fr 1fr;
    height: 2.25rem;
    border-radius: calc(var(--radius) - 2px);
    overflow: hidden;
    border: 1px solid var(--color-rule);
  }
  .sample span:nth-child(3) {
    background: var(--color-accent);
  }
  .theme-clair .sample span:nth-child(1) {
    background: var(--preview-clair-paper);
  }
  .theme-clair .sample span:nth-child(2) {
    background: var(--preview-clair-rule);
  }
  .theme-sombre .sample span:nth-child(1) {
    background: var(--preview-sombre-paper);
  }
  .theme-sombre .sample span:nth-child(2) {
    background: var(--preview-sombre-rule);
  }
  .theme-systeme .sample span:nth-child(1) {
    background: linear-gradient(90deg, var(--preview-clair-paper) 50%, var(--preview-sombre-paper) 50%);
  }
  .theme-systeme .sample span:nth-child(2) {
    background: var(--color-paper-3);
  }
  .swatches {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .swatch {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.45rem 0.8rem;
    font-size: 0.875rem;
  }
  .dot {
    width: 1rem;
    height: 1rem;
    border-radius: 999px;
  }
  .fonts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 18rem), 1fr));
    gap: 0.5rem;
  }
  .font-choice {
    display: grid;
    gap: 0.25rem;
    padding: 0.65rem 0.8rem;
  }
  .font-name {
    font-size: 0.75rem;
    color: var(--color-muted);
    font-family: var(--font-mono);
  }
  .font-sample {
    font-size: 1.05rem;
  }
  .font-sample {
    font-family: var(--sample-font);
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
