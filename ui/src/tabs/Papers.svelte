<script lang="ts">
  /* Mes papiers : carte d'identité, passeport, titre de séjour, permis de conduire retrouvés
     dans les dossiers habituels, et leur date d'expiration lue sur ce Mac (reconnaissance de
     texte d'Apple, sans réseau). Une date mal lue se corrige à la main ; un rappel s'ajoute à
     Calendrier quatre mois avant. Les fichiers ne sont jamais modifiés. */
  import { paperReminder, paperSetDate, papersScan, papersStatus, type Paper, type Papers } from "../lib/api";
  import { i18n, pl, t, tb } from "../lib/i18n.svelte";
  import { daysUntil, dueCount, paperState } from "../lib/papers";
  import PathLink from "../lib/PathLink.svelte";

  let { onupdate }: { onupdate?: (due: number) => void } = $props();

  let data = $state<Papers | null>(null);
  let error = $state("");
  let busy = $state(false);
  let notice = $state("");
  /** Papier dont on saisit la date. */
  let editing = $state<string | null>(null);
  let typed = $state("");

  function show(value: Papers) {
    data = value;
    onupdate?.(dueCount(value.papers));
  }

  async function load() {
    error = "";
    busy = true;
    const r = await papersStatus();
    busy = false;
    if (!r.ok) {
      error = r.error;
      return;
    }
    show(r.value);
    if (r.value.at_unix === null) await scan();
  }
  load();

  async function scan() {
    error = "";
    notice = "";
    busy = true;
    const r = await papersScan();
    busy = false;
    if (r.ok) show(r.value);
    else error = r.error;
  }

  function edit(paper: Paper) {
    editing = paper.path;
    typed = paper.expires ?? "";
  }

  async function save(path: string) {
    error = "";
    const r = await paperSetDate(path, typed || null);
    if (r.ok) {
      show(r.value);
      editing = null;
    } else error = r.error;
  }

  async function remind(path: string) {
    error = "";
    notice = "";
    const r = await paperReminder(path);
    if (r.ok) notice = t("Rappel ouvert dans Calendrier : choisis le calendrier et valide.");
    else error = r.error;
  }

  const locale = $derived(i18n.lang === "en" ? "en-GB" : "fr-FR");
  const date = (iso: string) => {
    const [y = 1970, m = 1, d = 1] = iso.split("-").map(Number);
    return new Date(y, m - 1, d).toLocaleDateString(locale, { day: "numeric", month: "long", year: "numeric" });
  };
  /** « dans 12 jours », « dans 4 mois », « dans 3 ans ». */
  const delay = (days: number) =>
    days < 60 ? pl(days, "jour", "jours") : days < 730 ? pl(Math.round(days / 30.44), "mois", "mois") : pl(Math.floor(days / 365.25), "an", "ans");
  const FOUND: Record<string, string> = {
    mrz: "lue dans la bande en bas du document, chiffres de contrôle vérifiés",
    label: "lue à côté de la mention d'expiration",
    latest: "date la plus tardive du document : vérifie-la",
    typed: "saisie par toi",
  };
</script>

<div class="tab">
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if notice}<p class="notice" role="status">{notice}</p>{/if}
  {#if busy}<p class="muted" role="status">{t("Je lis tes papiers sur ce Mac (quelques secondes par document)…")}</p>{/if}
  {#if data && data.at_unix !== null}
    {#if data.papers.length === 0}
      <p class="empty">{t("Aucune pièce d'identité trouvée dans tes dossiers habituels. Organizer cherche les images et PDF dont le nom parle de carte d'identité, passeport, titre de séjour ou permis de conduire.")}</p>
    {:else}
      <ul class="cards">
        {#each data.papers as paper (paper.path)}
          {@const state = paper.expires ? paperState(paper.expires) : null}
          <li class="card paper" class:expired={state === "expired"} class:soon={state === "soon"}>
            <div class="what">
              <span class="strong">{paper.kind ? t(paper.kind) : t("Pièce d'identité")}</span>
              <span class="mono small"><PathLink path={paper.path} label={paper.shown} /></span>
              {#if paper.expires}
                {@const days = daysUntil(paper.expires)}
                {#if state === "expired"}
                  <span class="danger-text">{t("Expirée depuis le {d}.", { d: date(paper.expires) })}</span>
                {:else if state === "soon"}
                  <span class="soon-text">{t("Expire le {d}, dans {n} : lance le renouvellement maintenant, les rendez-vous se prennent des semaines à l'avance.", { d: date(paper.expires), n: delay(days) })}</span>
                {:else}
                  <span>{t("Expire le {d} (dans {n}).", { d: date(paper.expires), n: delay(days) })}</span>
                {/if}
                {#if paper.found}<span class="muted small">{t(FOUND[paper.found] ?? "")}</span>{/if}
              {:else if paper.read}
                <span class="muted">{t("Date d'expiration non lue dans le document.")}</span>
              {:else}
                <span class="muted">{t("Pas encore lu : il le sera à la prochaine recherche.")}</span>
              {/if}
              {#if editing === paper.path}
                <span class="row">
                  <input type="date" bind:value={typed} aria-label={t("Date d'expiration de {p}", { p: paper.shown })} />
                  <button class="primary" onclick={() => save(paper.path)}>{t("Enregistrer")}</button>
                  <button class="ghost" onclick={() => (editing = null)}>{t("Fermer")}</button>
                </span>
              {/if}
            </div>
            <div class="actions">
              {#if paper.expires}<button class="ghost" onclick={() => remind(paper.path)}>{t("Rappel dans Calendrier")}</button>{/if}
              {#if editing !== paper.path}<button class="ghost" onclick={() => edit(paper)}>{paper.expires ? t("Corriger la date") : t("Indiquer la date")}</button>{/if}
            </div>
          </li>
        {/each}
      </ul>
      {#if !data.complete}<p class="muted small">{t("Les autres documents seront lus à la prochaine recherche (30 par recherche).")}</p>{/if}
    {/if}
    <p class="muted small">{t("Lus sur ce Mac par la reconnaissance de texte d'Apple : rien ne part sur le réseau. Seuls le chemin, le type de pièce et la date sont gardés. Le rappel arrive quatre mois avant l'expiration.")}</p>
    <button class="ghost" onclick={scan} disabled={busy}>{t("Chercher à nouveau")}</button>
  {/if}
</div>

<style>
  .paper {
    align-items: flex-start;
    border-left: 3px solid var(--color-rule-2);
  }
  .paper.soon {
    border-left-color: var(--color-accent);
  }
  .paper.expired {
    border-left-color: var(--color-danger);
  }
  .what {
    display: grid;
    gap: 0.2rem;
    flex: 1 1 20rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .soon-text {
    color: var(--color-accent);
  }
  .actions {
    display: flex;
    gap: 0.4rem;
    flex-wrap: wrap;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
