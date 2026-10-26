<script lang="ts">
  /* Dossiers oubliés : dès l'ouverture, les sous-dossiers des dossiers habituels dont rien
     n'a servi depuis le seuil choisi. Suggestion : archiver en .zip vérifié (annulable). */
  import { act, forgotten, type ActResult, type Found, type ForgottenRow } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import ActOutcome from "./ActOutcome.svelte";
  import ConfirmTrash from "./ConfirmTrash.svelte";
  import ManualTrash from "./ManualTrash.svelte";
  import ScopeBar from "./ScopeBar.svelte";

  /** Seuils proposés, en mois. */
  const THRESHOLDS = [1, 3, 6, 12, 24, 36, 60, 120];
  let months = $state(24);
  const label = (m: number) => (m === 1 ? t("1 mois") : m < 12 ? `${m} ${t("mois")}` : pl(m / 12, "an"));
  let found = $state<Found<ForgottenRow> | null>(null);
  let chosen = $state<string | null>(null);
  let choice = $state<Record<string, "keep" | "archive" | "trash">>({});
  let error = $state("");
  let busy = $state(false);
  let result = $state<ActResult | null>(null);
  const planned = $derived(Object.values(choice).filter((c) => c !== "keep").length);
  const trashed = $derived(Object.values(choice).filter((c) => c === "trash").length);

  async function analyse(root: string | null = chosen) {
    chosen = root;
    error = "";
    busy = true;
    const r = await forgotten(root, months);
    busy = false;
    if (r.ok) {
      found = r.value;
      // Suggestion par défaut : archiver (rien n'est perdu, tout s'annule).
      choice = Object.fromEntries(r.value.rows.map((f) => [f.path, "archive"]));
    } else error = r.error;
  }
  analyse(null);

  /** Le même choix pour tous les dossiers (jamais la corbeille pour un dossier protégé). */
  function setAll(kind: "keep" | "archive" | "trash") {
    if (!found) return;
    choice = Object.fromEntries(found.rows.map((f) => [f.path, kind === "trash" && f.protected ? "archive" : kind]));
  }

  async function run(twice: boolean) {
    if (!found) return;
    const actions = Object.entries(choice)
      .filter(([, c]) => c !== "keep")
      .map(([path, c]) => ({ kind: c as "archive" | "trash", path }));
    busy = true;
    const r = await act(found.root, actions, twice);
    busy = false;
    if (!r.ok) {
      error = r.error;
      return;
    }
    if (!r.value.needs_second_confirmation) await analyse();
    result = r.value;
  }
</script>

<div class="tab">
  <ScopeBar scope={found?.scope ?? []} {chosen} {busy} onchange={(root) => analyse(root)} />
  <ManualTrash ondone={() => analyse()} />
  <div class="row">
    <label class="check">{t("Rien ouvert depuis")}
      <select
        value={months}
        onchange={(e) => {
          months = Number(e.currentTarget.value);
          analyse();
        }}
      >
        {#each THRESHOLDS as m (m)}<option value={m} selected={m === months}>{label(m)}</option>{/each}
      </select>
    </label>
  </div>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if result}<ActOutcome {result} onconfirm={() => run(true)} onundone={() => analyse()} />{/if}
  {#if busy && !found}<p class="muted" role="status">{t("Recherche des dossiers oubliés…")}</p>{/if}
  {#if found}
    {#if found.rows.length === 0}<p class="empty">{t("Aucun dossier oublié ici.")}</p>{:else}
      <h3>{t("Suggestions : {n} à archiver", { n: pl(found.rows.length, "dossier") })}</h3>
      <div class="row all" role="group" aria-label={t("Choisir pour tous")}>
        <span class="muted small">{t("Tout :")}</span>
        <button class="ghost" onclick={() => setAll("keep")} disabled={busy}>{t("Garder")}</button>
        <button class="ghost" onclick={() => setAll("archive")} disabled={busy}>{t("Archiver (.zip)")}</button>
        <button class="ghost" onclick={() => setAll("trash")} disabled={busy}>{t("Corbeille")}</button>
      </div>
      <ul class="cards">
        {#each found.rows as row (row.path)}
          <li class="card">
            <div>
              <span class="mono strong"><PathLink path={row.path} root={found.root} label={`${row.path}/`} /></span>
              <p class="muted small">
                {pl(row.files, "fichier")} · {formatSize(row.bytes)} · {t("dernière utilisation {d}", { d: row.last_used })}
                <br />{t("source : {s}", { s: tb(row.source) })}{row.protected ? t(" · contient des documents protégés : jamais de corbeille") : ""}
              </p>
            </div>
            <div class="choices">
              <label><input type="radio" bind:group={choice[row.path]} value="keep" /> {t("Garder")}</label>
              <label><input type="radio" bind:group={choice[row.path]} value="archive" /> {t("Archiver (.zip)")}</label>
              <label class:disabled={row.protected}><input type="radio" bind:group={choice[row.path]} value="trash" disabled={row.protected} /> {t("Corbeille")}</label>
            </div>
          </li>
        {/each}
      </ul>
      {#if trashed > 0}
        <ConfirmTrash label={t("Appliquer mes choix")} count={planned} trash={trashed} disabled={busy} onconfirm={() => run(false)} />
      {:else}
        <button class="primary" onclick={() => run(false)} disabled={busy || planned === 0}>{t("Appliquer mes choix")} ({planned})</button>
      {/if}
    {/if}
  {/if}
</div>

<style>
  .all {
    gap: 0.4rem;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
    padding: 0.35rem 0.7rem;
  }
</style>
