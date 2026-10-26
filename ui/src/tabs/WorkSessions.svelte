<script lang="ts">
  /* Hallmark · pre-emit critique: P4 H4 E4 S4 R5 V4
     Reprendre mon travail : les séances de travail des derniers jours, retrouvées d'après les
     dates de modification des fichiers (une pause de plus de 45 minutes ouvre une nouvelle
     séance). Un clic rouvre toute une séance : chaque document dans son application. Lecture
     seule : rien n'est déplacé. */
  import { openPath, workSessions, type Found, type WorkSession } from "../lib/api";
  import { i18n, pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";

  const PERIODS = [3, 7, 14, 30];
  /** Au-delà, « Tout rouvrir » demande confirmation. */
  const CONFIRM_ABOVE = 8;
  const SHOWN = 6;

  let days = $state(14);
  let found = $state<Found<WorkSession> | null>(null);
  let error = $state("");
  let busy = $state(false);
  let asking = $state<number | null>(null);
  let opened = $state<number | null>(null);

  async function load() {
    error = "";
    busy = true;
    const r = await workSessions(days);
    busy = false;
    if (r.ok) found = r.value;
    else error = r.error;
  }
  load();

  const locale = $derived(i18n.lang === "en" ? "en-GB" : "fr-FR");
  const time = (s: number) => new Date(s * 1000).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });

  /** « Aujourd'hui », « Hier » ou le jour en toutes lettres. */
  function dayLabel(s: number): string {
    const day = new Date(s * 1000);
    const start = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
    const diff = Math.round((start(new Date()) - start(day)) / 86_400_000);
    if (diff === 0) return t("Aujourd'hui");
    if (diff === 1) return t("Hier");
    return day.toLocaleDateString(locale, { weekday: "long", day: "numeric", month: "long" });
  }

  /** Séances regroupées par jour, dans l'ordre (la plus récente d'abord). */
  const byDay = $derived.by(() => {
    const out: { label: string; sessions: { index: number; session: WorkSession }[] }[] = [];
    (found?.rows ?? []).forEach((session, index) => {
      const label = dayLabel(session.end);
      const last = out[out.length - 1];
      if (last && last.label === label) last.sessions.push({ index, session });
      else out.push({ label, sessions: [{ index, session }] });
    });
    return out;
  });

  /** Dossier où la séance a le plus travaillé (« Documents/Stage »). */
  function mainFolder(session: WorkSession): string {
    const counts: Record<string, number> = {};
    for (const f of session.files) {
      const folder = f.shown.includes("/") ? f.shown.slice(0, f.shown.lastIndexOf("/")) : "";
      counts[folder] = (counts[folder] ?? 0) + 1;
    }
    return Object.entries(counts).sort((a, b) => b[1] - a[1])[0]?.[0] ?? "";
  }

  async function reopen(index: number) {
    const session = found?.rows[index];
    if (!session) return;
    asking = null;
    error = "";
    for (const file of session.files) {
      const r = await openPath(file.path);
      if (!r.ok) error = r.error;
    }
    opened = index;
  }

  function ask(index: number) {
    const session = found?.rows[index];
    if (!session) return;
    if (session.files.length > CONFIRM_ABOVE) asking = index;
    else reopen(index);
  }
</script>

<div class="tab">
  <div class="row">
    <label class="check">
      {t("Sur les")}
      <select
        value={days}
        disabled={busy}
        onchange={(e) => {
          days = Number(e.currentTarget.value);
          load();
        }}
      >
        {#each PERIODS as d (d)}<option value={d}>{pl(d, "dernier jour", "derniers jours")}</option>{/each}
      </select>
    </label>
    <span class="muted small">{t("D'après les dates de modification des fichiers de tes dossiers habituels. Rien n'est déplacé ici.")}</span>
  </div>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if busy && !found}<p class="muted" role="status">{t("Recherche de tes séances de travail…")}</p>{/if}
  {#if found}
    {#if !found.complete}<p class="muted small">{t("Recherche arrêtée au bout d'une minute : voici ce qui a été trouvé jusque-là.")}</p>{/if}
    {#if found.rows.length === 0}<p class="empty">{t("Aucun fichier modifié sur cette période.")}</p>{/if}
    {#each byDay as day (day.label)}
      <section class="day" aria-label={day.label}>
        <h3>{day.label}</h3>
        <ul class="cards">
          {#each day.sessions as { index, session } (index)}
            {@const folder = mainFolder(session)}
            <li class="card session">
              <div class="head">
                <span class="strong">{time(session.start)} - {time(session.end)}</span>
                <span class="muted small">{pl(session.files.length, "fichier")}{folder ? ` · ${folder}` : ""}</span>
                {#if asking === index}
                  <span class="confirm small" role="alertdialog" aria-label={t("Confirmation")}>
                    {t("Ouvrir {n} fichiers ?", { n: session.files.length })}
                    <button class="primary" onclick={() => reopen(index)}>{t("Oui, tout rouvrir")}</button>
                    <button class="ghost" onclick={() => (asking = null)}>{t("Non")}</button>
                  </span>
                {:else}
                  <button class="primary" onclick={() => ask(index)}>{t("Tout rouvrir ({n})", { n: session.files.length })}</button>
                {/if}
              </div>
              <ul class="files">
                {#each session.files.slice(0, SHOWN) as file (file.path)}
                  <li><span class="mono"><PathLink path={file.path} label={file.shown} /></span> <span class="muted small">{time(file.modified)}</span></li>
                {/each}
              </ul>
              {#if session.files.length > SHOWN}
                <details>
                  <summary class="small">{pl(session.files.length - SHOWN, "autre fichier", "autres fichiers")}</summary>
                  <ul class="files">
                    {#each session.files.slice(SHOWN) as file (file.path)}
                      <li><span class="mono"><PathLink path={file.path} label={file.shown} /></span> <span class="muted small">{time(file.modified)}</span></li>
                    {/each}
                  </ul>
                </details>
              {/if}
              {#if opened === index}<p class="muted small" role="status">{t("Séance rouverte : chaque document s'ouvre dans son application.")}</p>{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/each}
  {/if}
</div>

<style>
  .day h3 {
    text-transform: none;
  }
  .session {
    display: grid;
    gap: 0.4rem;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.9rem;
  }
  .head button,
  .head .confirm {
    margin-left: auto;
  }
  .confirm {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    flex-wrap: wrap;
  }
  .files {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.2rem;
  }
  .files li {
    display: flex;
    gap: 0.6rem;
    align-items: baseline;
    min-width: 0;
  }
  details summary {
    cursor: pointer;
    color: var(--color-ink-2);
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
