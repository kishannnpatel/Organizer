<script lang="ts">
  /* Espace Photographe, P15 : vérification des sauvegardes (SPEC-photo §2.8). Tu déclares tes
     emplacements (disque externe, NAS, dossier synchronisé) ; pour une séance, chaque original
     est cherché, identique (taille puis empreinte), dans ces emplacements. Tout est seulement
     lu. « Cette séance n'existe qu'à un seul endroit » si aucun original n'est retrouvé. */
  import { photoBackupCheck, photoBackups, photoRecent, photoSetBackup, pickFolder, type BackupReport } from "../lib/api";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import { tilde } from "../lib/places.svelte";

  let backups = $state<string[]>([]);
  let recent = $state<string[]>([]);
  let session = $state("");
  let report = $state<BackupReport | null>(null);
  let checking = $state(false);
  let error = $state("");

  photoBackups().then((r) => {
    if (r.ok) backups = r.value ?? [];
  });
  photoRecent().then((r) => {
    if (r.ok) {
      recent = r.value ?? [];
      session = recent[0] ?? "";
    }
  });

  async function add() {
    const r = await pickFolder(t("Emplacement de sauvegarde"));
    if (!r.ok) return void (error = r.error);
    if (!r.value) return;
    const set = await photoSetBackup(r.value, true);
    if (set.ok) backups = set.value;
    else error = set.error;
  }

  async function remove(path: string) {
    const r = await photoSetBackup(path, false);
    if (r.ok) backups = r.value;
    else error = r.error;
  }

  async function check() {
    if (!session) return;
    error = "";
    report = null;
    checking = true;
    const r = await photoBackupCheck(session);
    checking = false;
    if (r.ok) report = r.value;
    else error = r.error;
  }

  const name = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;
</script>

<section class="backups" aria-labelledby="photo-backups-title">
  <h3 id="photo-backups-title">{t("Vérifier les sauvegardes")}</h3>
  <p class="muted small">{t("Cet espace ne remplace pas une sauvegarde. Garde tes séances importantes à au moins deux endroits : l'app vérifie que chaque original existe, identique, dans tes sauvegardes. Rien n'y est écrit.")}</p>

  <div class="list">
    <span class="strong small">{t("Emplacements de sauvegarde")}</span>
    {#each backups as path (path)}
      <span class="item"><span class="mono small">{tilde(path)}</span> <button class="link" onclick={() => remove(path)}>{t("Retirer")}</button></span>
    {:else}
      <span class="muted small">{t("Aucun emplacement déclaré pour l'instant.")}</span>
    {/each}
    <button class="ghost" onclick={add}>{t("Ajouter un emplacement…")}</button>
  </div>

  <div class="row">
    <label class="check small">
      {t("Séance")}
      <select bind:value={session} aria-label={t("Séance à vérifier")}>
        {#each recent as folder (folder)}<option value={folder}>{name(folder)}</option>{/each}
      </select>
    </label>
    <button class="primary" onclick={check} disabled={!session || checking}>{checking ? t("Vérification…") : t("Vérifier cette séance")}</button>
  </div>

  {#if error}<p class="notice" role="alert">{tb(error)}</p>{/if}

  {#if report}
    <div class="report" role="status">
      {#if report.single_copy}
        <p class="alert">{t("Cette séance n'existe qu'à un seul endroit.")}</p>
      {/if}
      <p>{t("{b} originaux sur {n} retrouvés, identiques, dans {s}.", { b: report.backed_up, n: report.total, s: pl(report.backups, "sauvegarde") })}</p>
      {#if report.only_here.length && !report.single_copy}
        <p class="small">{t("Seulement ici :")} {report.only_here.slice(0, 6).map(name).join(", ")}{report.only_here.length > 6 ? "…" : ""}</p>
      {/if}
      {#if report.unverifiable}<p class="muted small">{t("{n} copies possibles restées dans le cloud, non lues (les lire les téléchargerait).", { n: report.unverifiable })}</p>{/if}
      {#if !report.complete}<p class="muted small">{t("Vérification arrêtée au bout de 2 minutes : relance-la pour aller plus loin.")}</p>{/if}
    </div>
  {/if}
</section>

<style>
  .backups {
    display: grid;
    gap: 0.6rem;
  }
  .backups h3,
  .backups p {
    margin: 0;
  }
  .list {
    display: grid;
    gap: 0.3rem;
    justify-items: start;
  }
  .item {
    display: inline-flex;
    gap: 0.5rem;
    align-items: center;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
    align-items: center;
  }
  .row select {
    margin-left: 0.4rem;
  }
  .report {
    display: grid;
    gap: 0.35rem;
    padding: 0.8rem 0.9rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper);
  }
  .alert {
    color: var(--color-danger);
    font-weight: 600;
  }
  .link {
    background: none;
    border: none;
    padding: 0;
    color: var(--color-accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
