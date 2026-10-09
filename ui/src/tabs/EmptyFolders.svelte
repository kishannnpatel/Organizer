<script lang="ts">
  /* Dossiers vides : l'application les cherche elle-même dans tout le dossier personnel dès
     l'ouverture de la page. Corbeille seulement, jamais de suppression ; tout s'annule. */
  import { SvelteSet } from "svelte/reactivity";
  import { act, emptyFolders, type ActResult, type EmptyScan } from "../lib/api";
  import { plural } from "../lib/format";
  import PathLink from "../lib/PathLink.svelte";
  import ActOutcome from "./ActOutcome.svelte";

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
</script>

<div class="tab">
  <div class="row">
    <button class="primary" onclick={analyse} disabled={busy}>{busy ? "Recherche dans ton dossier personnel…" : "Chercher à nouveau"}</button>
  </div>
  <p class="muted small">
    Organizer parcourt tout ton dossier personnel (Bureau, Documents, Téléchargements…) et trouve lui-même les dossiers
    vides : rien dedans, ou seulement des sous-dossiers vides et le .DS_Store du Finder. Jamais dans la Bibliothèque, un
    dossier caché, un dépôt git ou des dépendances.
  </p>
  {#if error}<p class="notice danger" role="alert">{error}</p>{/if}
  {#if result}<ActOutcome {result} onconfirm={() => run(true)} />{/if}
  {#if scan}
    {#if !scan.complete}
      <p class="muted small" role="status">Recherche arrêtée au bout d'une minute : voici ce qui a été trouvé jusque-là.</p>
    {/if}
    {#if scan.folders.length === 0}<p class="empty">Aucun dossier vide.</p>{:else}
      <p class="muted">{plural(scan.folders.length, "dossier vide trouvé", "dossiers vides trouvés")} dans <span class="mono">{scan.root}</span></p>
      <ul class="cards">
        {#each scan.folders as row (row.path)}
          <li class="card">
            <label class="check">
              <input type="checkbox" checked={!unchecked.has(row.path)} onchange={() => flip(row.path)} aria-label={`Mettre ${row.path} à la corbeille`} />
            </label>
            <div class="what">
              <span class="strong"><PathLink path={row.path} root={scan.root} label={`${row.path}/`} /></span>
              <span class="muted small">modifié le {row.modified}</span>
            </div>
          </li>
        {/each}
      </ul>
      <button class="primary" onclick={() => run(false)} disabled={busy || chosen.length === 0}>
        Mettre à la corbeille ({chosen.length})
      </button>
      <p class="muted small">Corbeille seulement, jamais de suppression définitive : restaurables avec « Annuler le dernier rangement ».</p>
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
