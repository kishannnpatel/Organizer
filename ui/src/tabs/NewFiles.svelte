<script lang="ts">
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import { act, watchStart, watchStop, type ActResult, type NewFile } from "../lib/api";
  import { listenForNewFiles, watching } from "../lib/newfiles.svelte";
  import ActOutcome from "./ActOutcome.svelte";

  import { places } from "../lib/places.svelte";

  let { root }: { root: string } = $props();
  /** Sans dossier choisi : les téléchargements, là où arrivent la plupart des fichiers. */
  const target = $derived(root.trim() || places.downloads || "");
  let error = $state("");
  let result = $state<ActResult | null>(null);
  let busy = $state(false);

  listenForNewFiles();

  async function toggle() {
    error = "";
    if (watching.active) {
      const r = await watchStop();
      if (!r.ok) {
        error = r.error;
        return;
      }
      watching.active = false;
      return;
    }
    const r = await watchStart(target);
    if (r.ok) {
      watching.active = true;
      watching.root = target;
      watching.arrived = [];
    } else error = r.error;
  }

  async function file(items: NewFile[]) {
    error = "";
    busy = true;
    const r = await act(
      watching.root,
      items.map((f) => ({ kind: "move" as const, path: f.path, to: f.to })),
      false,
    );
    busy = false;
    if (r.ok) {
      result = r.value;
      const done = new Set(items.map((f) => f.path));
      watching.arrived = watching.arrived.filter((f) => !done.has(f.path));
    } else error = r.error;
  }

  function leave(item: NewFile) {
    watching.arrived = watching.arrived.filter((f) => f.path !== item.path);
  }
</script>

<div class="tab">
  <div class="row">
    <button class="primary" onclick={toggle} disabled={!watching.active && target === ""}>
      {watching.active ? t("Arrêter la surveillance") : root.trim() ? t("Surveiller ce dossier") : t("Surveiller les Téléchargements")}
    </button>
    <span class="muted small">
      {watching.active ? t("Surveillance active : {r}", { r: watching.root }) : t("Chaque nouveau fichier (téléchargement, capture…) est signalé avec sa destination.")}
    </span>
  </div>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if watching.arrived.length > 0}
    <h3>{pl(watching.arrived.length, "nouveau fichier", "nouveaux fichiers")}</h3>
    <ul class="cards">
      {#each watching.arrived as item (item.path)}
        <li class="card">
          <span class="mono"><span class="strong"><PathLink path={item.path} root={watching.root} /></span> → {item.to}</span>
          <span class="choices">
            <button class="primary" onclick={() => file([item])} disabled={busy}>{t("Ranger")}</button>
            <button onclick={() => leave(item)} disabled={busy}>{t("Laisser")}</button>
          </span>
        </li>
      {/each}
    </ul>
    {#if watching.arrived.length > 1}<button class="primary" onclick={() => file(watching.arrived)} disabled={busy}>{t("Tout ranger")}</button>{/if}
  {:else if watching.active}
    <p class="empty">{t("En attente de nouveaux fichiers…")}</p>
  {/if}
  {#if result}<ActOutcome {result} />{/if}
</div>
