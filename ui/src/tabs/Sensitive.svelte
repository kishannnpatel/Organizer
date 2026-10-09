<script lang="ts">
  /* Documents sensibles : dès l'ouverture, ce qui traîne dans les dossiers habituels (RIB,
     pièces d'identité, impôts, fiches de paie, mots de passe, IBAN et cartes vérifiés). */
  import { SvelteSet } from "svelte/reactivity";
  import { act, sensitive, type ActResult, type Found, type Item } from "../lib/api";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import ActOutcome from "./ActOutcome.svelte";
  import ScopeBar from "./ScopeBar.svelte";

  let found = $state<Found<Item> | null>(null);
  let chosen = $state<string | null>(null);
  const unchecked = new SvelteSet<string>();
  let error = $state("");
  let busy = $state(false);
  let result = $state<ActResult | null>(null);
  const selected = $derived(found ? found.rows.filter((f) => !unchecked.has(f.path)) : []);
  /** Avec un dossier choisi : rangés dans ce dossier ; sinon dans Documents. */
  const target = $derived(chosen ? "Documents sensibles" : "Documents/Documents sensibles");

  async function analyse(root: string | null = chosen) {
    chosen = root;
    error = "";
    busy = true;
    const r = await sensitive(root);
    busy = false;
    if (r.ok) {
      found = r.value;
      unchecked.clear();
    } else error = r.error;
  }
  analyse(null);

  async function protect() {
    if (!found || selected.length === 0) return;
    const actions = selected.map((f) => ({
      kind: "move" as const,
      path: f.path,
      to: `${target}/${f.path.split("/").pop() ?? f.path}`,
    }));
    busy = true;
    const r = await act(found.root, actions, false);
    busy = false;
    if (!r.ok) {
      error = r.error;
      return;
    }
    await analyse();
    result = r.value;
  }

  function flip(path: string) {
    if (unchecked.has(path)) unchecked.delete(path);
    else unchecked.add(path);
  }
</script>

<div class="tab">
  <ScopeBar scope={found?.scope ?? []} {chosen} {busy} onchange={(root) => analyse(root)} />
  <p class="muted small">{t("Détection 100 % locale : IBAN (clé de contrôle), cartes (Luhn), mots de passe et clés d'API, et les noms qui trahissent un RIB, une pièce d'identité, des impôts ou une fiche de paie. Rien ne quitte la machine.")}</p>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if result}<ActOutcome {result} onundone={() => analyse()} />{/if}
  {#if busy && !found}<p class="muted" role="status">{t("Recherche des documents sensibles…")}</p>{/if}
  {#if found}
    {#if !found.complete}<p class="muted small">{t("Recherche arrêtée au bout d'une minute : voici ce qui a été trouvé jusque-là.")}</p>{/if}
    {#if found.rows.length === 0}<p class="empty">{t("Aucun document sensible qui traîne.")}</p>{:else}
      <h3>{t("Suggestions : {n} à mettre à l'abri", { n: pl(found.rows.length, "document") })}</h3>
      <ul class="cards">
        {#each found.rows as f (f.path)}
          <li class="card">
            <label class="check row-check">
              <input type="checkbox" checked={!unchecked.has(f.path)} onchange={() => flip(f.path)} aria-label={t("Ranger {f}", { f: f.path })} />
              <span class="mono strong"><PathLink path={f.path} root={found.root} /></span>
            </label>
            <span class="danger-text small">{tb(f.detail)}</span>
          </li>
        {/each}
      </ul>
      <button class="primary" onclick={protect} disabled={busy || selected.length === 0}>
        {t("Ranger dans « {d} »", { d: target })} ({selected.length})
      </button>
    {/if}
  {/if}
</div>

<style>
  .row-check {
    gap: 0.5rem;
    min-width: 0;
  }
</style>
