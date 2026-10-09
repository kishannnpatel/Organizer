<script lang="ts">
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy } from "svelte";
  import { act, watchStart, watchStop, type ActResult, type NewFile } from "../lib/api";
  import ActOutcome from "./ActOutcome.svelte";

  let { root }: { root: string } = $props();
  let watching = $state(false);
  let arrived = $state<NewFile[]>([]);
  let error = $state("");
  let result = $state<ActResult | null>(null);
  let watchedRoot = $state("");

  const unlisten = listen<NewFile[]>("nouveaux-fichiers", (event) => {
    const known = new Set(arrived.map((f) => f.path));
    arrived = [...arrived, ...event.payload.filter((f) => !known.has(f.path))];
  });
  onDestroy(() => {
    unlisten.then((stop) => stop()).catch(() => undefined);
  });

  async function toggle() {
    error = "";
    if (watching) {
      await watchStop();
      watching = false;
      return;
    }
    const r = await watchStart(root);
    if (r.ok) {
      watching = true;
      watchedRoot = root;
      arrived = [];
    } else error = r.error;
  }

  async function file(items: NewFile[]) {
    const r = await act(
      watchedRoot,
      items.map((f) => ({ kind: "move" as const, path: f.path, to: f.to })),
      false,
    );
    if (r.ok) {
      result = r.value;
      const done = new Set(items.map((f) => f.path));
      arrived = arrived.filter((f) => !done.has(f.path));
    } else error = r.error;
  }

  function leave(item: NewFile) {
    arrived = arrived.filter((f) => f.path !== item.path);
  }
</script>

<div class="tab">
  <div class="row">
    <button class="primary" onclick={toggle} disabled={!watching && root.trim() === ""}>
      {watching ? t("Arrêter la surveillance") : t("Surveiller ce dossier")}
    </button>
    <span class="muted small">
      {watching ? t("Surveillance active : {r}", { r: watchedRoot }) : t("Chaque nouveau fichier (téléchargement, capture…) est signalé avec sa destination.")}
    </span>
  </div>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if arrived.length > 0}
    <h3>{pl(arrived.length, "nouveau fichier", "nouveaux fichiers")}</h3>
    <ul class="cards">
      {#each arrived as item (item.path)}
        <li class="card">
          <span class="mono"><span class="strong"><PathLink path={item.path} root={watchedRoot} /></span> → {item.to}</span>
          <span class="choices">
            <button class="primary" onclick={() => file([item])}>{t("Ranger")}</button>
            <button onclick={() => leave(item)}>{t("Laisser")}</button>
          </span>
        </li>
      {/each}
    </ul>
    {#if arrived.length > 1}<button class="primary" onclick={() => file(arrived)}>{t("Tout ranger")}</button>{/if}
  {:else if watching}
    <p class="empty">{t("En attente de nouveaux fichiers…")}</p>
  {/if}
  {#if result}<ActOutcome {result} />{/if}
</div>
