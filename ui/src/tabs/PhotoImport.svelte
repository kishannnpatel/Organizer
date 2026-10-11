<script lang="ts">
  /* Espace Photographe, P3 : import depuis une carte (SPEC-photo §2.2). Copie, jamais de
     déplacement ; chaque fichier relu et vérifié par empreinte ; déjà importés ignorés ;
     la carte n'est jamais modifiée. Aperçu d'abord, copie ensuite. */
  import { onDestroy } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    photoCards,
    photoImportDest,
    photoImportPlan,
    photoImportRun,
    photoSetImportDest,
    pickFolder,
    type ImportPlan,
    type ImportReport,
    type PhotoCard,
  } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import { tilde } from "../lib/places.svelte";

  let cards = $state<PhotoCard[]>([]);
  let dest = $state("");
  let session = $state(t("Séance"));
  let source = $state("");
  let plan = $state<ImportPlan | null>(null);
  let report = $state<ImportReport | null>(null);
  let progress = $state<{ done: number; total: number } | null>(null);
  let busy = $state(false);
  let error = $state("");

  async function refreshCards() {
    const r = await photoCards();
    if (r.ok) cards = r.value ?? [];
  }
  refreshCards();
  const timer = setInterval(refreshCards, 3000);
  photoImportDest().then((r) => {
    if (r.ok) dest = r.value ?? "";
  });
  const unlisten = listen<{ done: number; total: number }>("photo-import", (event) => (progress = event.payload));
  onDestroy(() => {
    clearInterval(timer);
    unlisten.then((stop) => stop()).catch(() => undefined);
  });

  async function prepare(from: string) {
    error = "";
    report = null;
    source = from;
    busy = true;
    const r = await photoImportPlan(from, session);
    busy = false;
    if (r.ok) plan = r.value;
    else error = r.error;
  }

  async function chooseSource() {
    const r = await pickFolder(t("Carte ou dossier à importer"));
    if (!r.ok) error = r.error;
    else if (r.value) await prepare(r.value);
  }

  async function chooseDest() {
    const r = await pickFolder(t("Dossier où ranger les séances importées"));
    if (!r.ok) return void (error = r.error);
    if (!r.value) return;
    const set = await photoSetImportDest(r.value);
    if (set.ok) {
      dest = set.value;
      if (plan) await prepare(source);
    } else error = set.error;
  }

  async function start() {
    if (!plan) return;
    error = "";
    busy = true;
    progress = { done: 0, total: plan.to_copy };
    const r = await photoImportRun(plan.source, session);
    busy = false;
    progress = null;
    plan = null;
    if (r.ok) report = r.value;
    else error = r.error;
  }
</script>

<section class="import" aria-labelledby="photo-import-title">
  <h3 id="photo-import-title">{t("Importer depuis une carte")}</h3>
  <p class="muted small">{t("Copie, jamais de déplacement : chaque fichier est relu et vérifié par empreinte, et la carte n'est jamais modifiée.")}</p>

  {#if cards.length}
    <ul class="cards">
      {#each cards as card (card.root)}
        <li class="card">
          <span><span class="strong">{card.name}</span> <span class="muted small">{t("carte détectée")}</span></span>
          <button class="primary" onclick={() => prepare(card.root)} disabled={busy}>{t("Préparer l'import")}</button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="muted small">{t("Aucune carte détectée : branche une carte (elle doit contenir un dossier DCIM), ou choisis un dossier.")}</p>
  {/if}

  <div class="row">
    <label class="field">
      <span>{t("Nom de la séance")}</span>
      <input type="text" bind:value={session} maxlength="80" disabled={busy} />
    </label>
    <button class="ghost" onclick={chooseSource} disabled={busy}>{t("Choisir un dossier source…")}</button>
  </div>
  <p class="small">{t("Destination :")} <span class="mono">{tilde(dest)}</span> <button class="link" onclick={chooseDest} disabled={busy}>{t("Changer…")}</button></p>

  {#if error}<p class="notice" role="alert">{tb(error)}</p>{/if}

  {#if plan}
    <div class="plan" role="region" aria-label={t("Aperçu de l'import")}>
      {#if plan.to_copy === 0}
        <p>{t("Rien à copier : les {n} fichiers de cette source sont déjà importés.", { n: plan.already })}</p>
      {:else}
        <p class="strong">{t("{n} à copier ({size}) : {raws} RAW, {images} JPEG/HEIC, {videos} vidéos.", { n: plan.to_copy, size: formatSize(plan.bytes), raws: plan.raws, images: plan.images, videos: plan.videos })}</p>
        {#if plan.already}<p class="muted small">{t("{n} déjà importés, ignorés.", { n: plan.already })}</p>{/if}
        <p class="small">{t("Dossiers de séance :")}</p>
        <ul class="folders">
          {#each plan.folders as folder (folder)}<li class="mono small">{tilde(folder)}</li>{/each}
        </ul>
        {#if progress}
          <p class="small" role="status">{t("Copie et vérification : {done} / {total}", { done: progress.done, total: progress.total })}</p>
          <progress max={progress.total} value={progress.done}></progress>
        {:else}
          <div class="row">
            <button class="primary" onclick={start} disabled={busy}>{t("Importer {n} fichiers", { n: plan.to_copy })}</button>
            <button class="ghost" onclick={() => (plan = null)} disabled={busy}>{t("Ne pas importer")}</button>
          </div>
        {/if}
      {/if}
    </div>
  {/if}

  {#if report}
    <div class="report" role="status">
      <p class="strong">{t("{n} copiés et vérifiés ({size}).", { n: report.copied, size: formatSize(report.bytes) })}</p>
      {#if report.already}<p class="small">{t("{n} déjà importés, ignorés.", { n: report.already })}</p>{/if}
      {#if report.errors.length}
        <p class="danger-text small">{pl(report.errors.length, "erreur")} :</p>
        <ul>
          {#each report.errors as [path, why] (path)}<li class="small"><span class="mono">{tilde(path)}</span> : {tb(why)}</li>{/each}
        </ul>
      {/if}
      {#each report.folders as folder (folder)}<p class="small"><PathLink path={folder} /></p>{/each}
      <p class="muted small">{t("La carte n'a pas été modifiée. Tu peux la formater dans ton appareil quand tes sauvegardes sont faites.")}</p>
    </div>
  {/if}
</section>

<style>
  .import {
    display: grid;
    gap: 0.55rem;
  }
  .import h3,
  .import p {
    margin: 0;
  }
  .cards,
  .folders {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.35rem;
  }
  .field {
    display: grid;
    gap: 0.25rem;
    font-size: 0.875rem;
    color: var(--color-ink);
  }
  .field input {
    font: inherit;
    padding: 0.5rem 0.65rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper);
    color: var(--color-ink);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
    align-items: end;
  }
  .plan,
  .report {
    display: grid;
    gap: 0.35rem;
    padding: 0.8rem 0.9rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper);
  }
  progress {
    width: 100%;
    accent-color: var(--color-accent);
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
  .danger-text {
    color: var(--color-danger);
  }
</style>
