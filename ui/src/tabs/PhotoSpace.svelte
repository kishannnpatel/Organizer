<script lang="ts">
  /* Espace Photographe (docs/SPEC-photo.md, PLAN §10). Incrément P1 : les règles
     d'utilisation passent avant tout. Tant qu'elles ne sont pas acceptées (ou qu'une nouvelle
     version est publiée), aucun champ de mot de passe n'existe ; refuser ramène à Organizer
     sans rien créer. Le mot de passe et le coffre chiffré arrivent à l'incrément P2. */
  import { photoRulesAccept, photoRulesStatus, type PhotoRulesStatus } from "../lib/api";
  import { t, tb } from "../lib/i18n.svelte";
  import { RULES_VERSION } from "../lib/photoRules";
  import PhotoRules from "./PhotoRules.svelte";

  let { onleave }: { onleave?: () => void } = $props();

  let status = $state<PhotoRulesStatus | null>(null);
  let error = $state("");
  let busy = $state(false);
  let reading = $state(false);

  async function load() {
    const r = await photoRulesStatus();
    if (r.ok) status = r.value;
    else error = r.error;
  }
  load();

  async function accept() {
    if (!status) return;
    error = "";
    busy = true;
    const r = await photoRulesAccept(RULES_VERSION);
    busy = false;
    if (r.ok) status = r.value;
    else error = r.error;
  }
</script>

<div class="tab photo">
  {#if error}<p class="notice" role="alert">{tb(error)}</p>{/if}

  {#if status?.needs}
    <PhotoRules mode="accept" {busy} onaccept={accept} onrefuse={() => onleave?.()} />
  {:else if status}
    <section class="lock" aria-labelledby="photo-lock-title">
      <h3 id="photo-lock-title">{t("Créer le mot de passe de l'espace")}</h3>
      <p class="muted small">{t("Le mot de passe et le coffre chiffré arrivent à la prochaine étape (P2) : d'ici là, l'espace reste fermé.")}</p>
      <button class="link" onclick={() => (reading = true)}>{t("Règles d'utilisation")}</button>
    </section>
    {#if reading}<PhotoRules mode="read" onclose={() => (reading = false)} />{/if}
  {/if}
</div>

<style>
  .lock {
    display: grid;
    gap: 0.4rem;
    max-width: 36rem;
    padding: 1rem 1.1rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
  }
  .lock h3 {
    margin: 0;
  }
  .lock p {
    margin: 0;
  }
  .link {
    background: none;
    border: none;
    padding: 0;
    color: var(--color-accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
</style>
