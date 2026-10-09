<script lang="ts">
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import { act, duplicates, type ActResult, type DuplicateRow } from "../lib/api";
  import { formatSize } from "../lib/format";
  import ActOutcome from "./ActOutcome.svelte";

  let { root }: { root: string } = $props();
  let groups = $state<DuplicateRow[] | null>(null);
  let error = $state("");
  let busy = $state(false);
  let result = $state<ActResult | null>(null);
  const wasted = $derived(groups ? groups.reduce((s, g) => s + g.size * g.copies.length, 0) : 0);

  async function analyse() {
    error = "";
    result = null;
    busy = true;
    const r = await duplicates(root);
    busy = false;
    if (r.ok) groups = r.value;
    else error = r.error;
  }

  async function run(twice: boolean) {
    if (!groups) return;
    const actions = groups.flatMap((g) => g.copies.map((path) => ({ kind: "trash" as const, path })));
    busy = true;
    const r = await act(root, actions, twice);
    busy = false;
    if (r.ok) result = r.value;
    else error = r.error;
  }
</script>

<div class="tab">
  <button class="primary" onclick={analyse} disabled={busy || root.trim() === ""}>{t("Chercher les doublons")}</button>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if groups}
    {#if groups.length === 0}<p class="empty">{t("Aucun doublon exact.")}</p>{:else}
      <p class="muted">{pl(groups.length, "groupe")} · {t("{s} récupérables (contenu identique octet par octet)", { s: formatSize(wasted) })}</p>
      <ul class="cards">
        {#each groups as g (g.keep)}
          <li class="card">
            <div>
              <p class="small">{t("On garde")} <span class="mono strong"><PathLink path={g.keep} {root} /></span> {t("(le plus ancien)")}</p>
              {#each g.copies as c (c)}<p class="small mono danger-text">{t("corbeille :")} <PathLink path={c} {root} /></p>{/each}
            </div>
            <span class="muted small">{formatSize(g.size)}</span>
          </li>
        {/each}
      </ul>
      <button class="primary" onclick={() => run(false)} disabled={busy}>{t("Mettre les copies à la corbeille")}</button>
      <p class="muted small">{t("Les politiques s'appliquent : rien de récent, aucune photo, aucun papier administratif.")}</p>
    {/if}
  {/if}
  {#if result}<ActOutcome {result} onconfirm={() => run(true)} />{/if}
</div>
