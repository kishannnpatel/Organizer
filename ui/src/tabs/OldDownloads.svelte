<script lang="ts">
  /* Hallmark · pre-emit critique: P4 H4 E4 S4 R5 V4
     Vieux téléchargements (à la CleanMyMac) : ce qui traîne dans les téléchargements sans
     avoir servi depuis le seuil. Cochés d'office : installeurs, archives et téléchargements
     inachevés, en général inutiles une fois passés ; dossiers et autres fichiers, à choisir
     soi-même. Corbeille seulement, après confirmation ; tout s'annule. */
  import { SvelteSet } from "svelte/reactivity";
  import { act, oldDownloads, type ActResult, type Found, type OldDownloadRow } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { folderLabel, pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import ActOutcome from "./ActOutcome.svelte";
  import ConfirmTrash from "./ConfirmTrash.svelte";
  import SelectAll from "./SelectAll.svelte";

  const THRESHOLDS = [1, 3, 6, 12];
  /** Ordre d'affichage, avec ce que chaque groupe veut dire. */
  const KINDS: [OldDownloadRow["kind"], string, string][] = [
    ["unfinished", "Téléchargements inachevés", "jamais terminés (.crdownload, .part…)"],
    ["installer", "Installeurs", "images disque et paquets (.dmg, .pkg…), en général déjà installés"],
    ["archive", "Archives", "fichiers compressés (.zip, .rar…), en général déjà ouverts"],
    ["folder", "Dossiers", "souvent une archive déjà décompressée : à vérifier avant de jeter"],
    ["other", "Autres fichiers", "documents, images, vidéos… : à choisir toi-même"],
  ];
  const CHECKED_BY_DEFAULT: string[] = ["unfinished", "installer", "archive"];

  let months = $state(3);
  let found = $state<Found<OldDownloadRow> | null>(null);
  const selected = new SvelteSet<string>();
  let error = $state("");
  let busy = $state(false);
  let result = $state<ActResult | null>(null);

  const eligible = $derived(found ? found.rows.filter((r) => !r.refused) : []);
  const chosen = $derived(eligible.filter((r) => selected.has(r.path)));
  const chosenBytes = $derived(chosen.reduce((s, r) => s + r.bytes, 0));
  const groups = $derived(
    KINDS.map(([kind, label, hint]) => ({ kind, label, hint, rows: found ? found.rows.filter((r) => r.kind === kind) : [] })).filter(
      (g) => g.rows.length > 0,
    ),
  );

  async function analyse() {
    error = "";
    busy = true;
    const r = await oldDownloads(months);
    busy = false;
    if (!r.ok) {
      error = r.error;
      return;
    }
    found = r.value;
    selected.clear();
    for (const row of r.value.rows) if (!row.refused && CHECKED_BY_DEFAULT.includes(row.kind)) selected.add(row.path);
  }
  analyse();

  async function run(twice: boolean) {
    if (!found || chosen.length === 0) return;
    busy = true;
    const r = await act(found.root, chosen.map((row) => ({ kind: "trash" as const, path: row.path })), twice);
    busy = false;
    if (!r.ok) {
      error = r.error;
      return;
    }
    if (!r.value.needs_second_confirmation) await analyse();
    result = r.value;
  }

  function flip(path: string) {
    if (selected.has(path)) selected.delete(path);
    else selected.add(path);
  }
</script>

<div class="tab">
  <div class="row">
    <label class="check">
      {t("Rien ouvert depuis")}
      <select
        value={months}
        disabled={busy}
        onchange={(e) => {
          months = Number(e.currentTarget.value);
          analyse();
        }}
      >
        {#each THRESHOLDS as m (m)}<option value={m}>{m === 12 ? pl(1, "an") : `${m} ${t("mois")}`}</option>{/each}
      </select>
    </label>
    {#if found}<span class="muted small">{t("Dans {d}.", { d: found.scope.map(folderLabel).join(", ") })}</span>{/if}
  </div>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if result}<ActOutcome {result} onconfirm={() => run(true)} onundone={() => analyse()} />{/if}
  {#if busy && !found}<p class="muted" role="status">{t("Recherche des vieux téléchargements…")}</p>{/if}
  {#if found}
    {#if found.rows.length === 0}
      <p class="empty">{t("Rien de vieux dans les téléchargements.")}</p>
    {:else}
      <h3>{t("Suggestions : {n} · {s} récupérables", { n: pl(chosen.length, "élément choisi", "éléments choisis"), s: formatSize(chosenBytes) })}</h3>
      <SelectAll
        selected={chosen.length}
        total={eligible.length}
        onall={() => eligible.forEach((r) => selected.add(r.path))}
        onnone={() => selected.clear()}
        disabled={busy}
      />
      {#each groups as group (group.kind)}
        <section class="group" aria-label={t(group.label)}>
          <h4>{t(group.label)} <span class="muted small">· {t(group.hint)}</span></h4>
          <ul class="cards">
            {#each group.rows as row (row.path)}
              <li class="card">
                <label class="check">
                  <input
                    type="checkbox"
                    checked={!row.refused && selected.has(row.path)}
                    disabled={!!row.refused || busy}
                    onchange={() => flip(row.path)}
                    aria-label={t("Mettre {p} à la corbeille", { p: row.path })}
                  />
                </label>
                <div class="what">
                  <span class="mono strong"><PathLink path={row.path} root={found.root} label={row.kind === "folder" ? `${row.path}/` : row.path} /></span>
                  <span class="muted small">
                    {t("dernière utilisation {d}", { d: row.last_used })} · {tb(row.source)}
                    {#if row.refused}<br /><span class="kept">{t("gardé :")} {tb(row.refused)}</span>{/if}
                  </span>
                </div>
                <span class="mono small size">{formatSize(row.bytes)}</span>
              </li>
            {/each}
          </ul>
        </section>
      {/each}
      <ConfirmTrash label={t("Mettre à la corbeille")} count={chosen.length} disabled={busy} onconfirm={() => run(false)} />
      <p class="muted small">{t("Corbeille seulement, jamais de suppression définitive : tout revient avec « Annuler ». Les politiques s'appliquent : rien de récent, aucune photo, aucun papier administratif.")}</p>
    {/if}
  {/if}
</div>

<style>
  .group {
    margin: 0.25rem 0;
  }
  h4 {
    font-family: var(--font-display);
    font-weight: 500;
    font-style: normal;
    font-size: 0.9375rem;
    color: var(--color-ink);
    margin: 0.5rem 0 0.4rem;
  }
  .card {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    gap: 0.75rem;
    align-items: center;
  }
  .what {
    display: flex;
    flex-direction: column;
    gap: 0.15rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .size {
    color: var(--color-ink);
    white-space: nowrap;
  }
  .kept {
    color: var(--color-ink-2);
  }
</style>
