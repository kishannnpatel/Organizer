<script lang="ts">
  /* Confidentialité : ce que l'app garde (sur cet ordinateur seulement) et l'effacement
     complet à la demande. Les fichiers rangés, eux, restent où ils sont. */
  import { eraseMyData, privacyOverview, type Privacy } from "../lib/api";
  import { resetAppearance } from "../lib/appearance.svelte";
  import { formatSize } from "../lib/format";
  import { t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";

  let data = $state<Privacy | null>(null);
  let error = $state("");
  let asking = $state(false);
  let busy = $state(false);
  let done = $state(false);

  async function load() {
    const r = await privacyOverview();
    if (r.ok) data = r.value;
    else error = r.error;
  }
  load();

  async function erase() {
    asking = false;
    error = "";
    busy = true;
    const r = await eraseMyData();
    busy = false;
    if (r.ok) {
      data = r.value;
      resetAppearance();
      done = true;
    } else error = r.error;
  }
</script>

<div class="tab privacy">
  <section class="promise">
    <h3>{t("Ce qui sort de ton ordinateur")}</h3>
    <ul>
      <li>{t("Rien n'est envoyé à l'auteur de l'application, ni à aucun serveur : il n'y en a pas.")}</li>
      <li>{t("Seule exception : si tu branches Claude avec ta clé et coches l'accord, ta question, des chemins et de courts extraits partent chez Anthropic. Jamais l'extrait d'un document sensible.")}</li>
      <li>{t("Les questions posées à l'IA et ses réponses ne sont enregistrées nulle part.")}</li>
    </ul>
  </section>

  <section>
    <h3>{t("Ce que l'application garde sur cet ordinateur")}</h3>
    {#if data}
      <p class="muted small">{t("Dossier :")} <PathLink path={data.folder} /></p>
      <ul class="cards">
        {#each data.items as item (item.name)}
          <li class="card">
            <div class="what">
              <span class="strong mono">{tb(item.name)}</span>
              <span class="muted small">{tb(item.what)}</span>
            </div>
            <span class="small">{item.present ? (item.bytes > 0 ? formatSize(item.bytes) : t("enregistrée")) : t("vide")}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </section>

  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if done}<p class="ok" role="status">{t("Tout est effacé. Tes fichiers rangés n'ont pas bougé.")}</p>{/if}

  {#if asking}
    <div class="confirm" role="alertdialog" aria-label={t("Confirmation")}>
      <span>{t("Effacer l'historique, les rapports, les règles, les réglages de l'IA et la clé ? Les rangements passés ne pourront plus être annulés. Tes fichiers ne bougent pas.")}</span>
      <button class="danger-button" onclick={erase} disabled={busy}>{t("Oui, tout effacer")}</button>
      <button class="ghost" onclick={() => (asking = false)}>{t("Non")}</button>
    </div>
  {:else}
    <button class="danger-button" onclick={() => (asking = true)} disabled={busy}>{t("Effacer mes données")}</button>
  {/if}
</div>

<style>
  .privacy {
    gap: 1.25rem;
  }
  .promise ul {
    margin: 0.25rem 0 0;
    padding-left: 1.1rem;
    display: grid;
    gap: 0.3rem;
    color: var(--color-ink-2);
  }
  section h3 {
    margin-top: 0;
  }
  .what {
    display: grid;
    gap: 0.15rem;
    min-width: 0;
    flex: 1;
  }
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
  .danger-button {
    background: transparent;
    color: var(--color-danger);
    border: 1px solid var(--color-danger);
    font-weight: 500;
    justify-self: start;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
