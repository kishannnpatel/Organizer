<script lang="ts">
  /* Hallmark · pre-emit critique: P4 H4 E4 S4 R5 V4
     Sauvegardes : ce que tu perdrais si ton Mac tombait en panne aujourd'hui. Les fichiers des
     dossiers habituels qui ne sont ni dans iCloud, ni dans une sauvegarde Time Machine (modifiés
     depuis la dernière). Puis, avant de vendre, donner ou faire réparer le Mac, ce qu'il faut
     vérifier. Lecture seule : rien n'est copié ni déplacé ici. */
  import { backupStatus, reveal, type BackupStatus } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { folderLabel, i18n, pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";

  let { ongo }: { ongo?: (page: string) => void } = $props();

  const SHOWN = 20;
  let data = $state<BackupStatus | null>(null);
  let error = $state("");
  let busy = $state(false);
  let all = $state(false);

  async function load() {
    error = "";
    busy = true;
    const r = await backupStatus();
    busy = false;
    if (r.ok) data = r.value;
    else error = r.error;
  }
  load();

  const locale = $derived(i18n.lang === "en" ? "en-GB" : "fr-FR");
  const date = (s: number) => new Date(s * 1000).toLocaleDateString(locale, { day: "numeric", month: "long", year: "numeric" });
  const daysAgo = (s: number) => Math.floor((Date.now() / 1000 - s) / 86_400);
  const configured = $derived(!!data && data.destinations.length > 0);
  const maxBytes = $derived(data ? Math.max(1, ...data.folders.map((f) => f.bytes)) : 1);

  async function show(path: string) {
    const r = await reveal(path);
    if (!r.ok) error = r.error;
  }
</script>

<div class="tab">
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if busy && !data}<p class="muted" role="status">{t("Je regarde ce qui est sauvegardé…")}</p>{/if}
  {#if data}
    <section class="state" aria-label={t("État des sauvegardes")}>
      <div class="line">
        <span class="mark" class:ok={configured && data.last_backup !== null} aria-hidden="true"></span>
        <div>
          <p class="strong">Time Machine</p>
          {#if !configured}
            <p class="muted small">{t("Pas configuré : en dehors d'iCloud, rien n'est sauvegardé. Branche un disque, puis Réglages Système › Général › Time Machine.")}</p>
          {:else if data.last_backup === null}
            <p class="muted small">{t("Configuré sur « {d} », mais aucune sauvegarde terminée connue.", { d: data.destinations.join(", ") })}</p>
          {:else}
            <p class="muted small">{t("Dernière sauvegarde le {d} (il y a {n}) sur « {s} ».", { d: date(data.last_backup), n: pl(daysAgo(data.last_backup), "jour", "jours"), s: data.destinations.join(", ") })}</p>
          {/if}
        </div>
      </div>
      <div class="line">
        <span class="mark" class:ok={data.in_icloud.length > 0} aria-hidden="true"></span>
        <div>
          <p class="strong">iCloud Drive</p>
          <p class="muted small">
            {data.in_icloud.length > 0
              ? t("Synchronisés avec iCloud : {d}.", { d: data.in_icloud.map(folderLabel).join(", ") })
              : t("Aucun dossier habituel n'est synchronisé avec iCloud.")}
          </p>
        </div>
      </div>
    </section>

    <section aria-label={t("Ce que tu perdrais")}>
      {#if data.count === 0}
        <p class="empty">{t("Tout ce qui compte dans tes dossiers habituels est sauvegardé ou dans iCloud.")}</p>
      {:else}
        <h3>
          {t("Si ton Mac tombait en panne aujourd'hui, tu perdrais {n} ({s}).", { n: pl(data.count, "fichier"), s: formatSize(data.bytes) })}
        </h3>
        <p class="muted small">
          {configured && data.last_backup !== null
            ? t("Fichiers modifiés depuis la dernière sauvegarde, hors iCloud. Les installeurs et téléchargements inachevés ne comptent pas.")
            : t("Fichiers hors iCloud, sans aucune sauvegarde. Les installeurs et téléchargements inachevés ne comptent pas.")}
        </p>
        {#if !data.complete}<p class="muted small">{t("Recherche arrêtée au bout d'une minute : voici ce qui a été trouvé jusque-là.")}</p>{/if}
        <ul class="bars">
          {#each data.folders as f (f.name)}
            <li><span>{folderLabel(f.name)}</span><span class="bar"><span style:width="{Math.max(1, (f.bytes / maxBytes) * 100)}%"></span></span><span class="mono small">{pl(f.count, "fichier")} · {formatSize(f.bytes)}</span></li>
          {/each}
        </ul>
        <h4>{t("Les plus récents")}</h4>
        <ul class="cards">
          {#each data.recent.slice(0, all ? data.recent.length : SHOWN) as file (file.path)}
            <li class="card">
              <span class="mono"><PathLink path={file.path} label={file.shown} /></span>
              <span class="muted small">{date(file.modified)} · {formatSize(file.size)}</span>
              <button class="ghost" onclick={() => show(file.path)}>{t("Montrer")}</button>
            </li>
          {/each}
        </ul>
        {#if !all && data.recent.length > SHOWN}<button class="ghost" onclick={() => (all = true)}>{t("Voir les {n} plus récents", { n: data.recent.length })}</button>{/if}
      {/if}
    </section>

    <section class="before" aria-label={t("Avant de vendre, donner ou faire réparer ce Mac")}>
      <h3>{t("Avant de vendre, donner ou faire réparer ce Mac")}</h3>
      <ol>
        <li>
          <span class="strong">{t("Sauvegarder.")}</span>
          {data.count === 0 ? t("C'est fait : rien n'existe que sur ce Mac.") : t("{n} n'existent que sur ce Mac : lance une sauvegarde Time Machine ou copie-les ailleurs.", { n: pl(data.count, "fichier") })}
        </li>
        <li>
          <span class="strong">{t("Repérer les documents sensibles.")}</span>
          {t("RIB, pièces d'identité, fiches de paie et mots de passe qui traînent.")}
          {#if ongo}<button class="link" onclick={() => ongo("sensibles")}>{t("Les voir")}</button>{/if}
        </li>
        <li>
          <span class="strong">{t("Effacer le Mac.")}</span>
          {t("Réglages Système › Général › Transférer ou réinitialiser › Effacer contenu et réglages : macOS efface tout et déconnecte ton compte Apple. À ne faire qu'une fois la sauvegarde vérifiée.")}
        </li>
      </ol>
    </section>
    <button class="ghost" onclick={load} disabled={busy}>{busy ? t("Je regarde…") : t("Vérifier à nouveau")}</button>
  {/if}
</div>

<style>
  .state {
    display: grid;
    gap: 0.75rem;
    padding: 0.85rem 1rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
  }
  .line {
    display: flex;
    gap: 0.75rem;
    align-items: flex-start;
  }
  .line p {
    margin: 0;
  }
  .mark {
    flex: none;
    width: 0.7rem;
    height: 0.7rem;
    margin-top: 0.35rem;
    border-radius: 999px;
    background: var(--color-danger);
  }
  .mark.ok {
    background: var(--color-accent);
  }
  h4 {
    font-family: var(--font-display);
    font-weight: 500;
    font-size: 0.9375rem;
    color: var(--color-ink);
    margin: 1rem 0 0.4rem;
  }
  .card .mono {
    flex: 1 1 18rem;
    min-width: 0;
  }
  .before ol {
    margin: 0;
    padding-left: 1.25rem;
    display: grid;
    gap: 0.5rem;
    line-height: 1.5;
  }
  .link {
    background: none;
    border: none;
    color: var(--color-accent);
    padding: 0 0 0 0.3rem;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
