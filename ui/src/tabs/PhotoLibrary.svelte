<script lang="ts">
  /* Espace Photographe, P4 : une séance s'affiche vite grâce à l'aperçu JPEG intégré aux RAW
     (lu par macOS, mis en cache chiffré dans le coffre, jamais en clair sur le disque), avec
     ce que l'appareil a noté à la prise de vue. Le tri au clavier arrive en P5. */
  import { SvelteMap } from "svelte/reactivity";
  import { photoInfo, photoLibrary, photoPreview, photoRecent, pickFolder, type Library, type PhotoInfo } from "../lib/api";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import { tilde } from "../lib/places.svelte";

  let recent = $state<string[]>([]);
  let library = $state<Library | null>(null);
  let selected = $state<string | null>(null);
  let info = $state<PhotoInfo | null>(null);
  let error = $state("");
  let loading = $state(false);
  const thumbs = new SvelteMap<string, string>();
  let generation = 0;

  photoRecent().then((r) => {
    if (r.ok) recent = r.value ?? [];
  });

  /** Charge les miniatures dans l'ordre, trois à la fois ; s'arrête si une autre séance s'ouvre. */
  async function loadThumbs(paths: string[], mine: number) {
    let next = 0;
    async function worker() {
      while (next < paths.length && mine === generation) {
        const path = paths[next++];
        if (!path || thumbs.has(path)) continue;
        const r = await photoPreview(path, "mini");
        if (r.ok && mine === generation) thumbs.set(path, r.value);
      }
    }
    await Promise.all([worker(), worker(), worker()]);
  }

  async function open(folder: string) {
    error = "";
    loading = true;
    generation += 1;
    const mine = generation;
    const r = await photoLibrary(folder);
    loading = false;
    if (!r.ok) return void (error = r.error);
    library = r.value;
    selected = null;
    info = null;
    if (!recent.includes(folder)) recent = [folder, ...recent];
    loadThumbs(
      r.value.items.filter((i) => i.kind !== "Video").map((i) => i.path),
      mine,
    );
  }

  async function choose() {
    const r = await pickFolder(t("Séance à ouvrir"));
    if (!r.ok) error = r.error;
    else if (r.value) await open(r.value);
  }

  async function select(path: string) {
    selected = path;
    info = null;
    const r = await photoInfo(path);
    if (r.ok && selected === path) info = r.value;
  }

  const name = (folder: string) => folder.split(/[\\/]/).filter(Boolean).pop() ?? folder;
  const settings = (i: PhotoInfo) =>
    [
      i.exposure,
      i.f_number ? `f/${i.f_number}` : null,
      i.iso ? `ISO ${i.iso}` : null,
      i.focal_mm ? `${i.focal_mm} mm` : null,
    ]
      .filter(Boolean)
      .join(" · ");
</script>

<section class="library" aria-label={t("Séances")}>
  <div class="sessions">
    {#each recent as folder (folder)}
      <button class="chip" class:active={library?.folder === folder} onclick={() => open(folder)} title={tilde(folder)}>{name(folder)}</button>
    {/each}
    <button class="ghost" onclick={choose}>{t("Ouvrir une séance…")}</button>
  </div>

  {#if error}<p class="notice" role="alert">{tb(error)}</p>{/if}
  {#if loading}<p class="muted small" role="status">{t("Lecture de la séance…")}</p>{/if}

  {#if library}
    <p class="muted small">{tilde(library.folder)} · {pl(library.items.length, "fichier")}</p>
    {#if library.items.length === 0}
      <p class="empty">{t("Aucune photo ni vidéo dans ce dossier.")}</p>
    {:else}
      <ul class="grid" aria-label={t("Photos de la séance")}>
        {#each library.items as item (item.path)}
          <li>
            <button class="tile" class:selected={selected === item.path} onclick={() => select(item.path)} aria-pressed={selected === item.path}>
              {#if item.kind === "Video"}
                <span class="placeholder">{t("vidéo")}</span>
              {:else if thumbs.get(item.path)}
                <img src={thumbs.get(item.path)} alt={item.name} loading="lazy" />
              {:else}
                <span class="placeholder">…</span>
              {/if}
              <span class="name mono">{item.name}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#if selected && info}
      <div class="info" role="status">
        <span class="strong">{info.camera ?? t("Appareil inconnu")}</span>
        {#if info.lens}<span class="muted">{info.lens}</span>{/if}
        {#if settings(info)}<span>{settings(info)}</span>{/if}
        {#if info.taken}<span class="muted">{info.taken}</span>{/if}
        {#if info.width && info.height}<span class="muted">{info.width} × {info.height}</span>{/if}
      </div>
    {/if}
  {:else if recent.length === 0}
    <p class="muted small">{t("Importe une carte, ou ouvre un dossier de photos pour commencer.")}</p>
  {/if}
</section>

<style>
  .library {
    display: grid;
    gap: 0.6rem;
  }
  .library p {
    margin: 0;
  }
  .sessions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem;
  }
  .chip {
    background: var(--color-paper);
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
    padding: 0.35rem 0.7rem;
  }
  .chip.active {
    border-color: var(--color-accent);
    color: var(--color-accent);
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
  .grid {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr));
    gap: 0.5rem;
  }
  .tile {
    width: 100%;
    display: grid;
    gap: 0.25rem;
    padding: 0.3rem;
    background: var(--color-paper);
    border: 2px solid transparent;
    border-radius: var(--radius);
    color: var(--color-ink-2);
  }
  .tile.selected {
    border-color: var(--color-accent);
  }
  .tile img,
  .placeholder {
    width: 100%;
    aspect-ratio: 3 / 2;
    object-fit: contain;
    background: var(--color-paper-3);
    border-radius: calc(var(--radius) - 2px);
  }
  .placeholder {
    display: grid;
    place-items: center;
    color: var(--color-muted);
    font-size: 0.8rem;
  }
  .name {
    font-size: 0.72rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .info {
    display: flex;
    flex-wrap: wrap;
    gap: 0.3rem 0.9rem;
    padding: 0.6rem 0.8rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper);
    font-size: 0.85rem;
  }
</style>
