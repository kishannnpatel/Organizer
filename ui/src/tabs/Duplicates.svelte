<script lang="ts">
  /* Hallmark · pre-emit critique: P4 H4 E4 S4 R5 V4
     Doublons : dès l'ouverture, les fichiers en double dans tous les dossiers habituels à la
     fois ; on garde le plus ancien, les copies cochées vont à la corbeille (annulable).
     En dessous, les versions d'un même fichier (« devis.pdf », « devis (1).pdf ») au contenu
     différent : on garde la plus récente, les anciennes ne partent que cochées à la main. */
  import { SvelteSet } from "svelte/reactivity";
  import { act, duplicates, versions, type ActResult, type DuplicateRow, type Found, type VersionRow } from "../lib/api";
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

  let older = $state<Found<VersionRow> | null>(null);
  /** Anciennes versions cochées : aucune d'office (leur contenu diffère de la plus récente). */
  const picked = new SvelteSet<string>();
  const pickedVersions = $derived(older ? older.rows.flatMap((g) => g.older.filter((v) => !v.refused && picked.has(v.path))) : []);
  /** Ce que la seconde confirmation d'un gros lot doit relancer. */
  let lastRun: "copies" | "versions" = "copies";

  async function analyse(root: string | null = chosen) {
    chosen = root;
    error = "";
    busy = true;
    const [r, v] = await Promise.all([duplicates(root), versions(root)]);
    busy = false;
    if (r.ok) {
      found = r.value;
      kept.clear();
    } else error = r.error;
    if (v.ok) {
      older = v.value;
      picked.clear();
    } else if (r.ok) error = v.error;
  }
  analyse(null);

  async function trash(paths: string[], twice: boolean, what: "copies" | "versions") {
    if (!found || paths.length === 0) return;
    lastRun = what;
    busy = true;
    const r = await act(found.root, paths.map((path) => ({ kind: "trash" as const, path })), twice);
    busy = false;
    if (!r.ok) {
      error = r.error;
      return;
    }
    if (!r.value.needs_second_confirmation) await analyse();
    result = r.value;
  }

  const run = (twice: boolean) => trash(copies, twice, "copies");
  const runVersions = (twice: boolean) =>
    trash(
      pickedVersions.map((v) => v.path),
      twice,
      "versions",
    );

  function pick(path: string) {
    if (picked.has(path)) picked.delete(path);
    else picked.add(path);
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
  {#if result}<ActOutcome {result} onconfirm={() => (lastRun === "versions" ? runVersions(true) : run(true))} onundone={() => analyse()} />{/if}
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
  {#if found && older && older.rows.length > 0}
    <section class="versions" aria-label={t("Versions d'un même fichier")}>
      <h3>{t("Versions d'un même fichier : {n}", { n: pl(older.rows.length, "fichier") })}</h3>
      <p class="muted small">
        {t("Même nom à une marque de copie près (« (1) », « copie »), mais contenu différent : on garde la plus récente. Rien n'est coché d'office : coche les anciennes versions dont tu n'as plus besoin.")}
      </p>
      <ul class="cards">
        {#each older.rows as g (g.newest.path)}
          <li class="card">
            <div class="what">
              <p class="small">{t("On garde")} <span class="mono strong"><PathLink path={g.newest.path} root={older.root} /></span> {t("(la plus récente, {d})", { d: g.newest.modified })}</p>
              {#each g.older as v (v.path)}
                <label class="small mono copy">
                  <input
                    type="checkbox"
                    checked={!v.refused && picked.has(v.path)}
                    disabled={!!v.refused || busy}
                    onchange={() => pick(v.path)}
                    aria-label={t("Mettre {p} à la corbeille", { p: v.path })}
                  />
                  <span class:muted={!!v.refused} class:danger-text={!v.refused && picked.has(v.path)}>{v.refused ? t("gardé :") : t("ancienne :")}</span>
                  <PathLink path={v.path} root={older.root} />
                  <span class="muted">· {v.modified} · {formatSize(v.size)}{v.refused ? ` - ${tb(v.refused)}` : ""}</span>
                </label>
              {/each}
            </div>
          </li>
        {/each}
      </ul>
      <ConfirmTrash label={t("Mettre les anciennes versions à la corbeille")} count={pickedVersions.length} disabled={busy} onconfirm={() => runVersions(false)} />
    </section>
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
  .versions {
    margin-top: 1rem;
    padding-top: 0.5rem;
    border-top: 1px solid var(--color-rule);
  }
  .copy {
    display: flex;
    gap: 0.4rem;
    align-items: center;
    flex-wrap: wrap;
  }
</style>
