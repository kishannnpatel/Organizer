<script lang="ts">
  /* Confidentialité : ce que l'app garde (sur cet ordinateur seulement) et l'effacement
     complet à la demande. Les fichiers rangés, eux, restent où ils sont. */
  import {
    assistantConfigure,
    assistantSettings,
    eraseMyData,
    exportMyData,
    pickFolder,
    privacyOverview,
    type Privacy,
  } from "../lib/api";
  import { resetAppearance } from "../lib/appearance.svelte";
  import { formatSize } from "../lib/format";
  import { t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";

  let data = $state<Privacy | null>(null);
  let error = $state("");
  let asking = $state(false);
  let busy = $state(false);
  let done = $state(false);
  let exported = $state("");
  let withdrawn = $state(false);

  async function load() {
    const r = await privacyOverview();
    if (r.ok) data = r.value;
    else error = r.error;
  }
  load();

  /** Portabilité (RGPD art. 20) : tout ce qui est gardé, dans un fichier JSON lisible. */
  async function exportAll() {
    error = "";
    exported = "";
    const folder = await pickFolder(t("Où enregistrer l'export de tes données"));
    if (!folder.ok) error = folder.error;
    else if (folder.value) {
      const r = await exportMyData(folder.value);
      if (r.ok) exported = r.value;
      else error = r.error;
    }
  }

  /** Retrait du consentement (RGPD art. 7) : aussi simple que de le donner. */
  async function withdraw() {
    error = "";
    const current = await assistantSettings();
    if (!current.ok) return void (error = current.error);
    const r = await assistantConfigure(current.value.model, false, "");
    if (r.ok) withdrawn = true;
    else error = r.error;
  }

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
      <li>{t("Seule exception : si tu branches Claude avec ta clé et coches l'accord, ta question et des chemins de fichiers partent chez Anthropic (États-Unis). Jamais le contenu d'un fichier, et un document sensible n'est même pas nommé.")}</li>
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

  <section class="rgpd">
    <h3>{t("Tes droits (RGPD)")}</h3>
    <ul>
      <li><span class="strong">{t("Responsable du traitement :")}</span> {t("personne d'autre que toi. L'auteur d'Organizer ne reçoit aucune donnée : pas de compte, pas de serveur, pas de statistiques, pas de cookies, pas de publicité.")}</li>
      <li><span class="strong">{t("Finalité et minimisation :")}</span> {t("l'app ne garde que ce qu'il faut pour annuler un rangement, dire où sont tes fichiers et retenir tes règles. Jamais le contenu de tes fichiers.")}</li>
      <li><span class="strong">{t("Durée de conservation :")}</span> {t("tant que tu ne l'effaces pas ; tout part avec le bouton ci-dessous, ou en supprimant l'application et son dossier.")}</li>
      <li><span class="strong">{t("Accès (art. 15) :")}</span> {t("la liste ci-dessus montre tout ce qui est gardé.")}</li>
      <li><span class="strong">{t("Portabilité (art. 20) :")}</span> {t("« Exporter mes données » crée un fichier JSON lisible avec tout cela (sauf la clé, jamais exportée).")}</li>
      <li><span class="strong">{t("Effacement (art. 17) :")}</span> {t("« Effacer mes données » efface tout, tout de suite.")}</li>
      <li><span class="strong">{t("Consentement (art. 7) :")}</span> {t("l'envoi à Claude n'a lieu qu'avec ton accord explicite, que tu retires ici en un clic. Anthropic traite alors ces données selon ses propres conditions, comme destinataire choisi par toi (transfert hors UE).")}</li>
    </ul>
    <div class="actions">
      <button class="ghost" onclick={exportAll}>{t("Exporter mes données")}</button>
      <button class="ghost" onclick={withdraw}>{t("Retirer mon accord d'envoi à Claude")}</button>
    </div>
    {#if exported}<p class="ok small" role="status">{t("Export créé :")} <PathLink path={exported} /></p>{/if}
    {#if withdrawn}<p class="ok small" role="status">{t("Accord retiré : plus rien ne part chez Claude. L'IA locale reste disponible.")}</p>{/if}
  </section>

  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if done && data?.warning}
    <p class="notice danger" role="alert">{tb(data.warning)} {t("Tes fichiers rangés n'ont pas bougé.")}</p>
  {:else if done}
    <p class="ok" role="status">{t("Tout est effacé. Tes fichiers rangés n'ont pas bougé.")}</p>
  {/if}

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
  .rgpd ul {
    margin: 0.25rem 0 0.75rem;
    padding-left: 1.1rem;
    display: grid;
    gap: 0.3rem;
    color: var(--color-ink-2);
    font-size: 0.875rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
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
