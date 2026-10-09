<script lang="ts">
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import { act, forgotten, type ActResult, type ForgottenRow } from "../lib/api";
  import { formatSize } from "../lib/format";
  import ActOutcome from "./ActOutcome.svelte";

  let { root }: { root: string } = $props();
  /** Seuils proposés, en mois. */
  const THRESHOLDS = [1, 3, 6, 12, 24, 36, 60, 120];
  let months = $state(24);
  const label = (m: number) => (m === 1 ? t("1 mois") : m < 12 ? `${m} ${t("mois")}` : pl(m / 12, "an"));
  let rows = $state<ForgottenRow[] | null>(null);
  let choice = $state<Record<string, "keep" | "archive" | "trash">>({});
  let error = $state("");
  let busy = $state(false);
  let result = $state<ActResult | null>(null);

  async function analyse() {
    error = "";
    result = null;
    busy = true;
    const r = await forgotten(root, months);
    busy = false;
    if (r.ok) {
      rows = r.value;
      choice = Object.fromEntries(r.value.map((f) => [f.path, f.protected ? "archive" : "keep"]));
    } else error = r.error;
  }

  async function run(twice: boolean) {
    const actions = Object.entries(choice)
      .filter(([, c]) => c !== "keep")
      .map(([path, c]) => ({ kind: c as "archive" | "trash", path }));
    busy = true;
    const r = await act(root, actions, twice);
    busy = false;
    if (r.ok) {
      result = r.value;
      rows = null;
    } else error = r.error;
  }
</script>

<div class="tab">
  <div class="row">
    <label class="check">{t("Rien ouvert depuis")}
      <select bind:value={months}>
        {#each THRESHOLDS as m (m)}<option value={m}>{label(m)}</option>{/each}
      </select>
    </label>
    <button class="primary" onclick={analyse} disabled={busy || root.trim() === ""}>{t("Chercher les dossiers oubliés")}</button>
  </div>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if rows}
    {#if rows.length === 0}<p class="empty">{t("Aucun dossier oublié ici.")}</p>{/if}
    <ul class="cards">
      {#each rows as row (row.path)}
        <li class="card">
          <div>
            <span class="mono strong"><PathLink path={row.path} {root} label={`${row.path}/`} /></span>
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
    {#if rows.length > 0}
      <button class="primary" onclick={() => run(false)} disabled={busy}>{t("Appliquer mes choix")}</button>
    {/if}
  {/if}
  {#if result}<ActOutcome {result} onconfirm={() => run(true)} />{/if}
</div>
