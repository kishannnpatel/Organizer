<script lang="ts">
  /* Dossiers vides : trouvés, cochés, mis à la corbeille (jamais supprimés), annulables. */
  import { SvelteSet } from "svelte/reactivity";
  import { act, emptyFolders, type ActResult, type EmptyRow } from "../lib/api";
  import { plural } from "../lib/format";
  import PathLink from "../lib/PathLink.svelte";
  import ActOutcome from "./ActOutcome.svelte";

  let { root }: { root: string } = $props();
  let rows = $state<EmptyRow[] | null>(null);
  const unchecked = new SvelteSet<string>();
  let error = $state("");
  let busy = $state(false);
  let result = $state<ActResult | null>(null);
  const chosen = $derived(rows ? rows.filter((r) => !unchecked.has(r.path)) : []);

  async function analyse() {
    error = "";
    result = null;
    busy = true;
    const r = await emptyFolders(root);
    busy = false;
    if (r.ok) {
      rows = r.value;
      unchecked.clear();
    } else error = r.error;
  }

  async function run(twice: boolean) {
    const actions = chosen.map((r) => ({ kind: "trash" as const, path: r.path }));
    busy = true;
    const r = await act(root, actions, twice);
    busy = false;
    if (r.ok) {
      result = r.value;
      if (!r.value.needs_second_confirmation) rows = null;
    } else error = r.error;
  }

  function flip(path: string) {
    if (unchecked.has(path)) unchecked.delete(path);
    else unchecked.add(path);
  }
</script>

<div class="tab">
  <button class="primary" onclick={analyse} disabled={busy || root.trim() === ""}>Chercher les dossiers vides</button>
  <p class="muted small">
    Un dossier est vide s'il ne contient rien, ou seulement des sous-dossiers vides et les fichiers que le Finder dépose
    tout seul (.DS_Store). Les dépôts git, dépendances et dossiers cachés ne sont jamais proposés.
  </p>
  {#if error}<p class="notice danger" role="alert">{error}</p>{/if}
  {#if rows}
    {#if rows.length === 0}<p class="empty">Aucun dossier vide ici.</p>{:else}
      <ul class="cards">
        {#each rows as row (row.path)}
          <li class="card">
            <label class="check">
              <input type="checkbox" checked={!unchecked.has(row.path)} onchange={() => flip(row.path)} aria-label={`Mettre ${row.path} à la corbeille`} />
            </label>
            <div class="what">
              <span class="strong"><PathLink path={row.path} {root} label={`${row.path}/`} /></span>
              <span class="muted small">modifié le {row.modified}</span>
            </div>
          </li>
        {/each}
      </ul>
      <button class="primary" onclick={() => run(false)} disabled={busy || chosen.length === 0}>
        Mettre à la corbeille ({chosen.length})
      </button>
      <p class="muted small">Corbeille seulement, jamais de suppression définitive : {plural(chosen.length, "dossier")} restaurable{chosen.length > 1 ? "s" : ""} avec « Annuler le dernier rangement ».</p>
    {/if}
  {/if}
  {#if result}<ActOutcome {result} onconfirm={() => run(true)} />{/if}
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
