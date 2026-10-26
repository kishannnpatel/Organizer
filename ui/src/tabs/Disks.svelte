<script lang="ts">
  /* Mes disques : une fois débranché, un disque externe ne dit plus ce qu'il contient.
     Organizer note, à la demande, le nom, la taille et la date de chaque fichier (jamais leur
     contenu) et cherche ensuite dans ces catalogues, disque branché ou non. Rien n'est écrit
     sur les disques. */
  import { diskCatalog, diskForget, diskSearch, disksStatus, reveal, type DiskHit, type DisksStatus } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { i18n, pl, t, tb } from "../lib/i18n.svelte";

  let data = $state<DisksStatus | null>(null);
  let error = $state("");
  let busy = $state(false);
  /** Disque en cours de catalogue. */
  let working = $state<string | null>(null);
  let query = $state("");
  let hits = $state<DiskHit[] | null>(null);

  async function load() {
    error = "";
    busy = true;
    const r = await disksStatus();
    busy = false;
    if (r.ok) data = r.value;
    else error = r.error;
  }
  load();

  async function catalog(uuid: string) {
    error = "";
    busy = true;
    working = uuid;
    const r = await diskCatalog(uuid);
    busy = false;
    working = null;
    if (r.ok) {
      data = r.value;
      if (query.trim()) await find();
    } else error = r.error;
  }

  async function forget(uuid: string) {
    error = "";
    busy = true;
    const r = await diskForget(uuid);
    busy = false;
    if (r.ok) {
      data = r.value;
      hits = hits?.filter((h) => h.uuid !== uuid) ?? null;
    } else error = r.error;
  }

  async function find() {
    if (!query.trim()) return;
    error = "";
    busy = true;
    const r = await diskSearch(query);
    busy = false;
    if (r.ok) hits = r.value;
    else error = r.error;
  }

  async function show(path: string) {
    const r = await reveal(path);
    if (!r.ok) error = r.error;
  }

  const locale = $derived(i18n.lang === "en" ? "en-GB" : "fr-FR");
  const date = (s: number) => new Date(s * 1000).toLocaleDateString(locale, { day: "numeric", month: "long", year: "numeric" });
  const workingName = $derived(data?.plugged.find((d) => d.uuid === working)?.name ?? "");
  const name = (path: string) => path.slice(path.lastIndexOf("/") + 1);
  const folder = (path: string) => (path.includes("/") ? path.slice(0, path.lastIndexOf("/")) : "");
</script>

<div class="tab">
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if busy && !data}<p class="muted" role="status">{t("Je regarde les disques branchés…")}</p>{/if}
  {#if data}
    <section aria-label={t("Disques branchés")}>
      <h3>{t("Branchés maintenant")}</h3>
      {#if data.plugged.length === 0}
        <p class="empty">{t("Aucun disque externe branché. Branche un disque ou une clé USB pour le cataloguer.")}</p>
      {:else}
        <ul class="cards">
          {#each data.plugged as disk (disk.uuid)}
            <li class="card">
              <span class="who">
                <span class="strong">{disk.name}</span>
                <span class="muted small">{disk.protocol}{disk.total ? ` · ${formatSize(disk.total)}` : ""} · {disk.catalogued ? t("catalogué le {d}", { d: date(disk.catalogued) }) : t("jamais catalogué")}</span>
              </span>
              <button class="primary" onclick={() => catalog(disk.uuid)} disabled={busy}>
                {working === disk.uuid ? t("Je note…") : disk.catalogued ? t("Mettre à jour") : t("Cataloguer")}
              </button>
            </li>
          {/each}
        </ul>
        {#if working}<p class="muted small" role="status">{t("Je note les fichiers de « {d} » (une minute au plus)…", { d: workingName })}</p>{/if}
      {/if}
      <p class="muted small">{t("Seuls les noms, tailles et dates des fichiers sont notés, jamais leur contenu. Rien n'est écrit sur le disque ; le catalogue reste sur ce Mac.")}</p>
    </section>

    {#if data.catalogs.length > 0}
      <section aria-label={t("Chercher sur mes disques")}>
        <h3>{t("Sur quel disque est…")}</h3>
        <div class="row">
          <input class="path" type="search" placeholder={t("projet 2023, photos Italie…")} bind:value={query} onkeydown={(e) => e.key === "Enter" && !busy && find()} aria-label={t("Chercher sur mes disques")} />
          <button class="primary" onclick={find} disabled={busy || query.trim() === ""}>{t("Chercher")}</button>
        </div>
        {#if hits}
          {#if hits.length === 0}
            <p class="empty">{t("Rien trouvé sur les disques catalogués.")}</p>
          {:else}
            <ul class="cards">
              {#each hits as hit (hit.uuid + hit.path)}
                <li class="card">
                  <span class="who">
                    <span class="mono strong">{name(hit.path)}</span>
                    <span class="muted small"><span class="disk">{hit.disk}</span>{folder(hit.path) ? ` › ${folder(hit.path)}` : ""} · {date(hit.modified)} · {formatSize(hit.size)}</span>
                  </span>
                  {#if hit.full}<button class="ghost" onclick={() => hit.full && show(hit.full)}>{t("Montrer")}</button>{:else}<span class="muted small">{t("disque débranché")}</span>{/if}
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
      </section>

      <section aria-label={t("Disques catalogués")}>
        <h3>{t("Disques catalogués")}</h3>
        <ul class="cards">
          {#each data.catalogs as c (c.uuid)}
            <li class="card">
              <span class="who">
                <span class="strong">{c.name}</span>
                <span class="muted small">{pl(c.count, "fichier")} · {formatSize(c.bytes)} · {t("catalogué le {d}", { d: date(c.at_unix) })} · {c.plugged ? t("branché") : t("débranché")}</span>
                {#if !c.complete}<span class="muted small">{t("Catalogue partiel : arrêté au bout d'une minute ou de 200 000 fichiers.")}</span>{/if}
              </span>
              <button class="ghost" onclick={() => forget(c.uuid)} disabled={busy} aria-label={t("Oublier le catalogue de {d}", { d: c.name })}>{t("Oublier")}</button>
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    <button class="ghost" onclick={load} disabled={busy}>{t("Vérifier à nouveau")}</button>
  {/if}
</div>

<style>
  h3 {
    margin-top: 0.5rem;
  }
  .who {
    display: grid;
    gap: 0.15rem;
    flex: 1 1 18rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .disk {
    color: var(--color-accent);
    font-weight: 500;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
