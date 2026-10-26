<script lang="ts">
  /* Doublons : dès l'ouverture, les fichiers en double dans tous les dossiers habituels à la
     fois ; on garde le plus ancien, les copies cochées vont à la corbeille (annulable). */
  import { SvelteSet } from "svelte/reactivity";
  import { act, duplicates, type ActResult, type DuplicateRow, type Found } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import ActOutcome from "./ActOutcome.svelte";
  import ConfirmTrash from "./ConfirmTrash.svelte";
  import ScopeBar from "./ScopeBar.svelte";
  import SelectAll from "./SelectAll.svelte";

  let found = $state<Found<DuplicateRow> | null>(null);
  let chosen = $state<string | null>(null);
  const kept = new SvelteSet<string>();
  let error = $state("");
  let busy = $state(false);
  let result = $state<ActResult | null>(null);
  /** Copies que les politiques garderont (photo, papier, code, récent…), avec la raison. */
  const protectedCopies = $derived<Record<string, string>>(
    Object.fromEntries(found ? found.rows.flatMap((g) => (g.refused ?? []).map((r) => [r.path, r.detail])) : []),
  );
  const eligible = (g: DuplicateRow) => g.copies.filter((c) => !Object.hasOwn(protectedCopies, c));
  const copies = $derived(found ? found.rows.flatMap((g) => eligible(g).filter((c) => !kept.has(c))) : []);
  const allCopies = $derived(found ? found.rows.flatMap(eligible) : []);
  const wasted = $derived(found ? found.rows.reduce((s, g) => s + g.size * eligible(g).filter((c) => !kept.has(c)).length, 0) : 0);

  async function analyse(root: string | null = chosen) {
    chosen = root;
    error = "";
    busy = true;
    const r = await duplicates(root);
    busy = false;
    if (r.ok) {
      found = r.value;
      kept.clear();
    } else error = r.error;
  }
  analyse(null);

  async function run(twice: boolean) {
    if (!found || copies.length === 0) return;
    busy = true;
    const r = await act(found.root, copies.map((path) => ({ kind: "trash" as const, path })), twice);
    busy = false;
    if (!r.ok) {
      error = r.error;
      return;
    }
    if (!r.value.needs_second_confirmation) await analyse();
    result = r.value;
  }

  function flip(path: string) {
    if (kept.has(path)) kept.delete(path);
    else kept.add(path);
  }

  /** Tout décocher : rien ne part ; on coche ensuite soi-même ce qu'on veut mettre à la corbeille. */
  function selectNone() {
    for (const path of allCopies) kept.add(path);
  }
</script>

<div class="tab">
  <ScopeBar scope={found?.scope ?? []} {chosen} {busy} onchange={(root) => analyse(root)} />
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if result}<ActOutcome {result} onconfirm={() => run(true)} onundone={() => analyse()} />{/if}
  {#if busy && !found}<p class="muted" role="status">{t("Recherche des doublons…")}</p>{/if}
  {#if found}
    {#if !found.complete}<p class="muted small">{t("Recherche arrêtée au bout d'une minute : voici ce qui a été trouvé jusque-là.")}</p>{/if}
    {#if found.rows.length === 0}<p class="empty">{t("Aucun doublon exact.")}</p>{:else}
      <h3>{t("Suggestions : {n} en double", { n: pl(copies.length, "fichier") })} · {t("{s} récupérables (contenu identique octet par octet)", { s: formatSize(wasted) })}</h3>
      <SelectAll selected={copies.length} total={allCopies.length} onall={() => kept.clear()} onnone={selectNone} disabled={busy} />
      <ul class="cards">
        {#each found.rows as g (g.keep)}
          <li class="card">
            <div class="what">
              <p class="small">{t("On garde")} <span class="mono strong"><PathLink path={g.keep} root={found.root} /></span> {t("(le plus ancien)")}</p>
              {#each g.copies as c (c)}
                {#if Object.hasOwn(protectedCopies, c)}
                  <label class="small mono copy">
                    <input type="checkbox" checked={false} disabled aria-label={t("Copie protégée : {p}", { p: c })} />
                    <span class="muted">{t("gardé :")}</span> <PathLink path={c} root={found.root} /> <span class="muted">- {tb(protectedCopies[c] ?? "")}</span>
                  </label>
                {:else}
                  <label class="small mono copy">
                    <input type="checkbox" checked={!kept.has(c)} onchange={() => flip(c)} aria-label={t("Mettre {p} à la corbeille", { p: c })} />
                    <span class:danger-text={!kept.has(c)}>{t("corbeille :")}</span> <PathLink path={c} root={found.root} />
                  </label>
                {/if}
              {/each}
            </div>
            <span class="muted small">{formatSize(g.size)}</span>
          </li>
        {/each}
      </ul>
      <ConfirmTrash label={t("Mettre les copies à la corbeille")} count={copies.length} disabled={busy} onconfirm={() => run(false)} />
      <p class="muted small">{t("Les politiques s'appliquent : rien de récent, aucune photo, aucun papier administratif.")}</p>
    {/if}
  {/if}
</div>

<style>
  .what {
    display: grid;
    gap: 0.25rem;
    min-width: 0;
    flex: 1;
  }
  .what p {
    margin: 0;
  }
  .copy {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    flex-wrap: wrap;
  }
</style>
