<script lang="ts">
  import { t } from "../lib/i18n.svelte";
  /* Contrôle du Mac : séparé du rangement. En haut ce qu'on règle (ventilateur),
     en dessous ce qu'on surveille (santé), mis à jour en continu. */
  import FansTab from "./FansTab.svelte";
  import HealthTab from "./HealthTab.svelte";
</script>

<div class="mac">
  <section class="block" aria-labelledby="titre-ventilateur">
    <h2 id="titre-ventilateur">{t("Ventilateur")}</h2>
    <p class="lead">{t("Automatique : le Mac décide. Manuel : tu choisis la vitesse avec le curseur.")}</p>
    <FansTab />
  </section>
  <section class="block" aria-labelledby="titre-sante">
    <h2 id="titre-sante">{t("Santé de la machine")}</h2>
    <p class="lead">{t("Températures, processeur, mémoire, batterie et disques.")}</p>
    <HealthTab />
  </section>
</div>

<style>
  .mac {
    display: grid;
    gap: 1.25rem;
    padding: 0.5rem 0 2rem;
  }
  .block {
    padding: 1rem 1.25rem 0.25rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper);
  }
  h2 {
    font-family: var(--font-display);
    font-weight: 500;
    font-size: 1.125rem;
    color: var(--color-ink);
    letter-spacing: var(--tracking-tight);
    margin: 0;
  }
  .lead {
    margin: 0.25rem 0 0;
    color: var(--color-muted);
    font-size: 0.875rem;
  }
</style>
