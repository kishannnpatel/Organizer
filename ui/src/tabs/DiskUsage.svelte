<script lang="ts">
  import PathLink from "../lib/PathLink.svelte";
  import { disk, type Disk } from "../lib/api";
  import { formatSize, plural } from "../lib/format";

  let { root }: { root: string } = $props();
  let usage = $state<Disk | null>(null);
  let error = $state("");
  let busy = $state(false);

  async function analyse() {
    error = "";
    busy = true;
    const r = await disk(root);
    busy = false;
    if (r.ok) usage = r.value;
    else error = r.error;
  }

  const share = (bytes: number) => (usage && usage.total > 0 ? Math.max(1, Math.round((bytes / usage.total) * 100)) : 0);
</script>

<div class="tab">
  <button class="primary" onclick={analyse} disabled={busy || root.trim() === ""}>Mesurer l'espace</button>
  {#if error}<p class="notice danger" role="alert">{error}</p>{/if}
  {#if usage}
    <p class="muted">{formatSize(usage.total)} mesurés · {plural(usage.files, "fichier")}</p>
    <h3>Par type</h3>
    <ul class="bars">
      {#each usage.by_type as [name, bytes] (name)}
        <li><span>{name}</span><span class="bar"><span style:width="{share(bytes)}%"></span></span><span class="mono small">{formatSize(bytes)}</span></li>
      {/each}
    </ul>
    <h3>Plus gros dossiers</h3>
    <ul class="bars">
      {#each usage.largest_folders as [name, bytes] (name)}
        <li><span class="mono"><PathLink path={name} {root} label={`${name}/`} /></span><span class="bar"><span style:width="{share(bytes)}%"></span></span><span class="mono small">{formatSize(bytes)}</span></li>
      {/each}
    </ul>
    <h3>Plus gros fichiers</h3>
    <ul class="bars">
      {#each usage.largest_files as [name, bytes] (name)}
        <li><span class="mono"><PathLink path={name} {root} /></span><span class="bar"><span style:width="{share(bytes)}%"></span></span><span class="mono small">{formatSize(bytes)}</span></li>
      {/each}
    </ul>
  {/if}
</div>
