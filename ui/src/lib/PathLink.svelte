<script lang="ts">
  import { t, tb } from "./i18n.svelte";
  /* Un chemin cliquable : ouvre le dossier dans le Finder ou le document avec son
     application habituelle (un programme ou un installeur est seulement montré). */
  import { openPath } from "./api";
  import { tilde } from "./places.svelte";

  let { path, root = "", label = "" }: { path: string; root?: string; label?: string } = $props();
  let error = $state("");

  const absolute = $derived(
    path.startsWith("/") || /^[A-Za-z]:[\\/]/.test(path) || !root ? path : `${root.replace(/[\\/]$/, "")}/${path}`,
  );

  async function open() {
    error = "";
    const r = await openPath(absolute);
    if (!r.ok) error = r.error;
  }
</script>

<button class="path-link" type="button" onclick={open} title={t("Ouvrir {p}", { p: absolute })}>{(label || tilde(path)).normalize("NFC")}</button>{#if error}<span class="path-error" role="alert"> — {tb(error)}</span>{/if}

<style>
  .path-link {
    font: inherit;
    font-family: var(--font-mono);
    font-size: inherit;
    color: inherit;
    background: none;
    border: none;
    padding: 0;
    margin: 0;
    text-align: left;
    cursor: pointer;
    overflow-wrap: anywhere;
    white-space: normal;
    text-decoration: underline;
    text-decoration-color: var(--color-muted);
    text-underline-offset: 0.2em;
  }
  .path-link:hover {
    color: var(--color-accent);
    text-decoration-color: var(--color-accent);
  }
  .path-error {
    color: var(--color-danger);
    font-size: 0.8125rem;
  }
</style>
