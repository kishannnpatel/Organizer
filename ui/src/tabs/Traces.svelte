<script lang="ts">
  /* Envoyer sans traces : avant d'envoyer une photo ou un document, voir ce qu'il dit de toi
     sans qu'on le voie (lieu où la photo a été prise, appareil, auteur, société…), puis en
     faire des copies qui ne le disent plus, dans un dossier neuf sur le Bureau. Le contenu
     visible ne change pas ; les originaux ne bougent pas ; « Annuler » retire les copies. */
  import { pickFiles, reveal, tracesClean, tracesInspect, type Cleaned, type Trace } from "../lib/api";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import ActOutcome from "./ActOutcome.svelte";

  let files = $state<Trace[]>([]);
  let error = $state("");
  let busy = $state(false);
  let made = $state<Cleaned | null>(null);

  const ready = $derived(files.filter((f) => f.error === null));
  const name = (path: string) => path.slice(path.lastIndexOf("/") + 1);

  async function choose() {
    error = "";
    const picked = await pickFiles(t("Fichiers à envoyer"));
    if (!picked.ok) {
      error = picked.error;
      return;
    }
    if (picked.value.length === 0) return;
    busy = true;
    made = null;
    const r = await tracesInspect(picked.value);
    busy = false;
    if (r.ok) files = r.value;
    else error = r.error;
  }

  async function make() {
    if (ready.length === 0) return;
    error = "";
    busy = true;
    const r = await tracesClean(ready.map((f) => f.path));
    busy = false;
    if (r.ok) made = r.value;
    else error = r.error;
  }

  async function show(path: string) {
    const r = await reveal(path);
    if (!r.ok) error = r.error;
  }
</script>

<div class="tab">
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  <div class="row">
    <button class="primary" onclick={choose} disabled={busy}>{t("Choisir des fichiers…")}</button>
    {#if busy}<span class="muted" role="status">{t("Je regarde…")}</span>{/if}
  </div>
  <p class="muted small">{t("Photos JPEG, PNG et HEIC, PDF, Word, Excel et PowerPoint. Rien ne part sur le réseau.")}</p>

  {#if made}
    <ActOutcome result={made.result} />
    {#if made.result.done.length > 0}<button class="ghost" onclick={() => made && show(made.folder)}>{t("Montrer le dossier")}</button>{/if}
  {:else if files.length > 0}
    <ul class="cards">
      {#each files as file (file.path)}
        <li class="card trace">
          <div class="what">
            <span class="strong mono"><PathLink path={file.path} label={name(file.shown)} /></span>
            {#if file.error}
              <span class="muted">{tb(file.error)}</span>
            {:else if file.found.length === 0}
              <span class="muted">{t("Aucune trace trouvée : la copie sera identique à l'image ou au texte, sans dates ni propriétés.")}</span>
            {:else}
              <ul class="found">
                {#each file.found as line, i (i)}<li class:gps={line.startsWith("position GPS")}>{tb(line)}</li>{/each}
              </ul>
            {/if}
          </div>
        </li>
      {/each}
    </ul>
    <div class="row">
      <button class="primary" onclick={make} disabled={busy || ready.length === 0}>{t("Créer les copies sans traces sur le Bureau ({n})", { n: ready.length })}</button>
    </div>
    <p class="muted small">{t("Le contenu visible ne change pas : mêmes pixels, même texte, mêmes pages. Une photo HEIC devient un JPEG. Les commentaires de relecture d'un document Word sont gardés : relis-les avant d'envoyer.")}</p>
    {#if files.length > ready.length}<p class="muted small">{t("{n} non pris en charge : pas de copie.", { n: pl(files.length - ready.length, "fichier") })}</p>{/if}
  {/if}
</div>

<style>
  .what {
    display: grid;
    gap: 0.3rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .found {
    margin: 0;
    padding-left: 1.1rem;
    display: grid;
    gap: 0.15rem;
    font-size: 0.875rem;
  }
  .found .gps {
    color: var(--color-danger);
    font-weight: 500;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
