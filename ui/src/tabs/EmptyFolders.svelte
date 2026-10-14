<script lang="ts">
  import { pl, t, tb } from "../lib/i18n.svelte";
  /* Dossiers vides : l'application les cherche elle-même dans tout le dossier personnel dès
     l'ouverture de la page. Corbeille seulement, jamais de suppression ; tout s'annule. */
  import { SvelteSet } from "svelte/reactivity";
  import { act, emptyFolders, type ActResult, type EmptyScan } from "../lib/api";
  import PathLink from "../lib/PathLink.svelte";
  import ActOutcome from "./ActOutcome.svelte";
  import ConfirmTrash from "./ConfirmTrash.svelte";
  import ManualTrash from "./ManualTrash.svelte";
  import SelectAll from "./SelectAll.svelte";

  let scan = $state<EmptyScan | null>(null);
  const unchecked = new SvelteSet<string>();
  let error = $state("");
  let busy = $state(false);
  let result = $state<ActResult | null>(null);
  const chosen = $derived(scan ? scan.folders.filter((r) => !unchecked.has(r.path)) : []);

  async function analyse() {
    error = "";
    busy = true;
    const r = await emptyFolders();
    busy = false;
    if (r.ok) {
      scan = r.value;
      unchecked.clear();
    } else error = r.error;
  }
  analyse();

  async function run(twice: boolean) {
    if (!scan) return;
    const actions = chosen.map((r) => ({ kind: "trash" as const, path: r.path }));
    busy = true;
    const r = await act(scan.root, actions, twice);
    busy = false;
    if (!r.ok) {
      error = r.error;
      return;
    }
    if (!r.value.needs_second_confirmation) await analyse();
    result = r.value;
  }

  function flip(path: string) {
    if (unchecked.has(path)) unchecked.delete(path);
    else unchecked.add(path);
  }

  /** Tout décocher : rien ne part ; on coche ensuite soi-même les dossiers voulus. */
  function selectNone() {
    for (const row of scan?.folders ?? []) unchecked.add(row.path);
  }
</script>

<div class="tab">
  <div class="row">
    <ManualTrash ondone={() => analyse()} />
  </div>
  <div class="row">
    <button class="primary" onclick={analyse} disabled={busy}>{busy ? t("Recherche dans ton dossier personnel…") : t("Chercher à nouveau")}</button>
  </div>
  <p class="muted small">
    {t("Organizer parcourt tout ton dossier personnel (Bureau, Documents, Téléchargements…) et trouve lui-même les dossiers vides : rien dedans, ou seulement des sous-dossiers vides et le .DS_Store du Finder. Jamais dans la Bibliothèque, un dossier caché, un dépôt git ou des dépendances.")}
  </p>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if result}<ActOutcome {result} onconfirm={() => run(true)} onundone={() => analyse()} />{/if}
  {#if scan}
    {#if !scan.complete}
      <p class="muted small" role="status">{t("Recherche arrêtée au bout d'une minute : voici ce qui a été trouvé jusque-là.")}</p>
    {/if}
    {#if scan.folders.length === 0}<p class="empty">{t("Aucun dossier vide.")}</p>{:else}
      <p class="muted">{pl(scan.folders.length, "dossier vide trouvé", "dossiers vides trouvés")} {t("dans")} <span class="mono">{scan.root}</span></p>
      <SelectAll selected={chosen.length} total={scan.folders.length} onall={() => unchecked.clear()} onnone={selectNone} disabled={busy} />
      <ul class="cards">
        {#each scan.folders as row (row.path)}
          <li class="card">
            <label class="check">
              <input type="checkbox" checked={!unchecked.has(row.path)} onchange={() => flip(row.path)} aria-label={t("Mettre {p} à la corbeille", { p: row.path })} />
            </label>
            <div class="what">
              <span class="strong"><PathLink path={row.path} root={scan.root} label={`${row.path}/`} /></span>
              <span class="muted small">{t("modifié le {d}", { d: row.modified })}</span>
            </div>
          </li>
        {/each}
      </ul>
      <ConfirmTrash label={t("Mettre à la corbeille")} count={chosen.length} disabled={busy} onconfirm={() => run(false)} />
      <p class="muted small">{t("Corbeille seulement, jamais de suppression définitive : restaurables avec « Annuler le dernier rangement ».")}</p>
    {/if}
  {/if}
</div>

<style>
  .card {
    justify-content: flex-start;
  }
  .what {
    display: grid;
    gap: 0.15rem;
    min-width: 0;
    flex: 1;
  }
</style>
