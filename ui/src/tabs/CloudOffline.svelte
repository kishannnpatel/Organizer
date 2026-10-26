<script lang="ts">
  /* Hallmark · pre-emit critique: P4 H4 E4 S4 R5 V4
     iCloud sur ce Mac : les fichiers restés dans le cloud (« Optimiser le stockage »), qui ne
     s'ouvrent pas sans réseau. On coche ce dont on aura besoin, Organizer demande à iCloud de
     les télécharger. Rien n'est retiré, ni du Mac ni du cloud. */
  import { SvelteSet } from "svelte/reactivity";
  import { icloudDownload, icloudStatus, type CloudStatus, type DownloadResult } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { folderLabel, pl, t, tb } from "../lib/i18n.svelte";
  import SelectAll from "./SelectAll.svelte";

  let data = $state<CloudStatus | null>(null);
  const picked = new SvelteSet<string>();
  let error = $state("");
  let busy = $state(false);
  let result = $state<DownloadResult | null>(null);

  const chosen = $derived(data ? data.files.filter((f) => picked.has(f.path)) : []);
  const chosenBytes = $derived(chosen.reduce((s, f) => s + f.size, 0));
  /** Fichiers groupés par dossier affiché (« iCloud Drive/Cours »). */
  const groups = $derived.by(() => {
    const out: { folder: string; files: CloudStatus["files"] }[] = [];
    for (const file of data?.files ?? []) {
      const folder = file.shown.includes("/") ? file.shown.slice(0, file.shown.lastIndexOf("/")) : "";
      const last = out[out.length - 1];
      if (last && last.folder === folder) last.files.push(file);
      else out.push({ folder, files: [file] });
    }
    return out;
  });

  async function load() {
    error = "";
    busy = true;
    const r = await icloudStatus();
    busy = false;
    if (r.ok) {
      data = r.value;
      picked.clear();
    } else error = r.error;
  }
  load();

  async function download() {
    if (chosen.length === 0) return;
    error = "";
    busy = true;
    const r = await icloudDownload(chosen.map((f) => f.path));
    busy = false;
    if (r.ok) {
      result = r.value;
      picked.clear();
    } else error = r.error;
  }

  function flip(path: string) {
    if (picked.has(path)) picked.delete(path);
    else picked.add(path);
  }
  const name = (shown: string) => shown.slice(shown.lastIndexOf("/") + 1);
  const place = (folder: string) => {
    const [first, ...rest] = folder.split("/");
    return [folderLabel(first ?? ""), ...rest].join("/");
  };
</script>

<div class="tab">
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if busy && !data}<p class="muted" role="status">{t("Je regarde ce qui n'est que dans iCloud…")}</p>{/if}
  {#if result}
    <section class="outcome" role="status">
      <h3>{t("Téléchargement demandé pour {n}", { n: pl(result.started.length, "fichier") })}</h3>
      <p class="muted small">{t("Il continue en tâche de fond, comme depuis le Finder. Pour libérer la place ensuite : clic droit dans le Finder › Supprimer le téléchargement.")}</p>
      {#if result.failed.length > 0}
        <ul>{#each result.failed as f, i (i)}<li><span class="mono">{f.path}</span> <span class="danger-text">- {tb(f.detail)}</span></li>{/each}</ul>
      {/if}
    </section>
  {/if}
  {#if data}
    {#if data.places.length === 0}
      <p class="empty">{t("iCloud Drive n'est pas activé sur ce Mac.")}</p>
    {:else if data.files.length === 0}
      <p class="empty">{t("Tout est sur ce Mac : rien ne reste seulement dans iCloud ({d}).", { d: data.places.map(folderLabel).join(", ") })}</p>
    {:else}
      <h3>{t("{n} ({s}) ne sont que dans iCloud : sans réseau, ils ne s'ouvrent pas.", { n: pl(data.files.length, "fichier"), s: formatSize(data.bytes) })}</h3>
      <p class="muted small">{t("Avant un trajet sans réseau, coche ce dont tu auras besoin. Dans {d}.", { d: data.places.map(folderLabel).join(", ") })}</p>
      {#if !data.complete}<p class="muted small">{t("Recherche arrêtée au bout d'une minute : voici ce qui a été trouvé jusque-là.")}</p>{/if}
      <SelectAll selected={chosen.length} total={data.files.length} onall={() => data?.files.forEach((f) => picked.add(f.path))} onnone={() => picked.clear()} disabled={busy} />
      {#each groups as group (group.folder)}
        <section class="group" aria-label={place(group.folder)}>
          <h4 class="mono">{place(group.folder)}/</h4>
          <ul class="files">
            {#each group.files as file (file.path)}
              <li>
                <label class="check">
                  <input type="checkbox" checked={picked.has(file.path)} disabled={busy} onchange={() => flip(file.path)} aria-label={t("Télécharger {p}", { p: file.shown })} />
                  <span class="mono">{name(file.shown)}</span>
                </label>
                <span class="muted small">{formatSize(file.size)}</span>
              </li>
            {/each}
          </ul>
        </section>
      {/each}
      <div class="row">
        <button class="primary" onclick={download} disabled={busy || chosen.length === 0}>
          {t("Télécharger sur ce Mac ({n} · {s})", { n: chosen.length, s: formatSize(chosenBytes) })}
        </button>
        <button class="ghost" onclick={load} disabled={busy}>{t("Vérifier à nouveau")}</button>
      </div>
    {/if}
  {/if}
</div>

<style>
  .group h4 {
    font-size: 0.8125rem;
    font-weight: 600;
    color: var(--color-accent);
    margin: 0.75rem 0 0.3rem;
    overflow-wrap: anywhere;
  }
  .files {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.2rem;
  }
  .files li {
    display: flex;
    justify-content: space-between;
    gap: 0.75rem;
    align-items: baseline;
    padding: 0.2rem 0.4rem;
    border-radius: var(--radius);
  }
  .files li:hover {
    background: var(--color-paper-2);
  }
  .files .check {
    gap: 0.5rem;
    min-width: 0;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
