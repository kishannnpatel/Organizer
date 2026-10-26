<script lang="ts">
  /* Hallmark · pre-emit critique: P4 H4 E4 S4 R5 V4
     Constituer un dossier : les pièces d'une démarche (dossier de location…), retrouvées sur
     le Mac d'après le nom des fichiers, choisies une par une, puis copiées dans un dossier
     neuf sur le Bureau, prêt à envoyer. Les originaux ne bougent pas ; « Annuler » retire les
     copies. Rien ne quitte l'ordinateur. */
  import { SvelteSet } from "svelte/reactivity";
  import { kitBuild, kitFind, reveal, type KitBuilt, type KitFound, type KitPiece } from "../lib/api";
  import { formatSize } from "../lib/format";
  import { pl, t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import ActOutcome from "./ActOutcome.svelte";

  /** Au-delà, les candidats suivants sont repliés. */
  const SHOWN = 5;

  let kit = $state("location");
  let found = $state<KitFound | null>(null);
  /** Documents choisis, notés « pièce|chemin ». */
  const picked = new SvelteSet<string>();
  let error = $state("");
  let busy = $state(false);
  let built = $state<KitBuilt | null>(null);
  /** Filigrane sur chaque PDF et image copiés, avec ce texte. */
  let stamp = $state(true);
  let stampText = $state("");

  const key = (piece: KitPiece, path: string) => `${piece.id}|${path}`;
  const chosen = (piece: KitPiece) => piece.candidates.filter((c) => picked.has(key(piece, c.path)));
  const total = $derived(found ? found.pieces.reduce((s, p) => s + chosen(p).length, 0) : 0);
  const missing = $derived(found ? found.pieces.filter((p) => p.candidates.length === 0).length : 0);
  /** Complète : autant de documents joints que la pièce en demande. */
  const complete = $derived(found ? found.pieces.filter((p) => chosen(p).length >= p.wanted).length : 0);
  const partial = $derived(found ? found.pieces.length - complete - missing : 0);

  async function load(id = kit) {
    kit = id;
    error = "";
    busy = true;
    const r = await kitFind(id);
    busy = false;
    if (!r.ok) {
      error = r.error;
      return;
    }
    found = r.value;
    stampText = `${t(r.value.title)} - ${new Date().toLocaleDateString("fr-FR")}`;
    picked.clear();
    // D'office : les plus récents, autant que la pièce en demande.
    for (const piece of r.value.pieces) for (const c of piece.candidates.slice(0, piece.wanted)) picked.add(key(piece, c.path));
  }
  load();

  async function build() {
    if (!found || total === 0) return;
    error = "";
    busy = true;
    const r = await kitBuild(
      found.id,
      found.pieces.map((p) => [p.id, chosen(p).map((c) => c.path)] as [string, string[]]),
      stamp && stampText.trim() ? stampText.trim() : null,
    );
    busy = false;
    if (r.ok) built = r.value;
    else error = r.error;
  }

  async function show(path: string) {
    const r = await reveal(path);
    if (!r.ok) error = r.error;
  }

  function flip(piece: KitPiece, path: string) {
    const k = key(piece, path);
    if (picked.has(k)) picked.delete(k);
    else picked.add(k);
  }

  function status(piece: KitPiece): string {
    const n = chosen(piece).length;
    if (piece.candidates.length === 0) return t("introuvable");
    if (n === 0) return t("non jointe");
    if (n < piece.wanted) return t("{n} sur {w}", { n, w: piece.wanted });
    return t("complète");
  }
</script>

<div class="tab">
  {#if found}
    <div class="kits" role="radiogroup" aria-label={t("Démarche")}>
      {#each found.kits as k (k.id)}
        <button class="kit" class:selected={k.id === kit} role="radio" aria-checked={k.id === kit} disabled={busy} onclick={() => load(k.id)}>{t(k.title)}</button>
      {/each}
    </div>
    <p class="muted small">{t(found.source)}</p>
  {/if}
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if busy && !found}<p class="muted" role="status">{t("Recherche des pièces sur ton Mac…")}</p>{/if}
  {#if busy && found}<p class="muted" role="status">{t("Je prépare les copies…")}</p>{/if}

  {#if built}
    <section class="outcome-head" aria-label={t("Dossier créé")}>
      <p><span class="strong">{t("Dossier créé :")}</span> <PathLink path={built.folder} /></p>
      <button class="ghost" onclick={() => built && show(built.folder)}>{t("Montrer dans le Finder")}</button>
    </section>
    <ActOutcome result={built.result} onundone={() => load()} />
  {/if}

  {#if found}
    <h3>
      {t("{r} sur {n} complètes", { r: pl(complete, "pièce"), n: found.pieces.length })}{partial > 0 ? ` · ${t("{n} à compléter", { n: partial })}` : ""}{missing > 0 ? ` · ${pl(missing, "introuvable", "introuvables")}` : ""}
    </h3>
    <ol class="pieces">
      {#each found.pieces as piece, i (piece.id)}
        <li class="piece" class:missing={piece.candidates.length === 0}>
          <div class="piece-head">
            <span class="number mono">{String(i + 1).padStart(2, "0")}</span>
            <div class="what">
              <span class="strong">{t(piece.label)}</span>
              <span class="muted small">{t(piece.hint)}</span>
            </div>
            <span class="pill">{status(piece)}</span>
          </div>
          {#if piece.candidates.length === 0}
            <p class="small hint">{t("Introuvable sur ce Mac : scanne-le ou télécharge-le, puis « Chercher à nouveau ».")}</p>
          {:else}
            <ul class="candidates">
              {#each piece.candidates.slice(0, SHOWN) as c (c.path)}
                <li>
                  <label class="check">
                    <input type="checkbox" checked={picked.has(key(piece, c.path))} disabled={busy} onchange={() => flip(piece, c.path)} aria-label={t("Joindre {p}", { p: c.path })} />
                  </label>
                  <span class="mono"><PathLink path={c.path} root={found.root} /></span>
                  <span class="muted small">{c.modified} · {formatSize(c.size)}</span>
                </li>
              {/each}
            </ul>
            {#if piece.candidates.length > SHOWN}
              <details>
                <summary class="small">{pl(piece.candidates.length - SHOWN, "autre document", "autres documents")}</summary>
                <ul class="candidates">
                  {#each piece.candidates.slice(SHOWN) as c (c.path)}
                    <li>
                      <label class="check">
                        <input type="checkbox" checked={picked.has(key(piece, c.path))} disabled={busy} onchange={() => flip(piece, c.path)} aria-label={t("Joindre {p}", { p: c.path })} />
                      </label>
                      <span class="mono"><PathLink path={c.path} root={found.root} /></span>
                      <span class="muted small">{c.modified} · {formatSize(c.size)}</span>
                    </li>
                  {/each}
                </ul>
              </details>
            {/if}
          {/if}
        </li>
      {/each}
    </ol>
    <fieldset class="stamp">
      <label class="check"><input type="checkbox" bind:checked={stamp} disabled={busy} /> {t("Filigrane sur chaque PDF et image")}</label>
      {#if stamp}
        <input class="path" type="text" bind:value={stampText} maxlength="120" disabled={busy} aria-label={t("Texte du filigrane")} />
        <p class="muted small">{t("Comme filigrane.beta.gouv.fr, mais sur ton Mac : le texte est incrusté dans l'image de chaque page, il ne s'enlève pas, et chaque copie devient un PDF. Écris à qui le dossier est destiné (« pour l'agence Martin ») : une copie volée ne servira à rien d'autre.")}</p>
      {/if}
    </fieldset>
    <div class="row">
      <button class="primary" onclick={build} disabled={busy || total === 0 || (stamp && stampText.trim() === "")}>{t("Créer le dossier sur le Bureau ({n})", { n: total })}</button>
      <button class="ghost" onclick={() => load()} disabled={busy}>{t("Chercher à nouveau")}</button>
    </div>
    <p class="muted small">{t("Des copies, numérotées et nommées d'après la pièce : tes fichiers ne bougent pas. Tout reste sur ton Mac ; « Annuler » retire les copies.")}</p>
  {/if}
</div>

<style>
  .stamp {
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    padding: 0.75rem;
    margin: 0;
    display: grid;
    gap: 0.5rem;
  }
  .kits {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .kit {
    background: var(--color-paper-2);
    border: 1px solid var(--color-rule-2);
    color: var(--color-ink);
  }
  .kit.selected {
    border-color: var(--color-accent);
    box-shadow: inset 0 0 0 1px var(--color-accent);
    font-weight: 500;
  }
  .pieces {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.6rem;
  }
  .piece {
    padding: 0.75rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
    display: grid;
    gap: 0.5rem;
  }
  .piece.missing {
    border-style: dashed;
    border-color: var(--color-rule-2);
  }
  .piece-head {
    display: flex;
    align-items: flex-start;
    gap: 0.75rem;
  }
  .number {
    color: var(--color-accent);
    font-weight: 600;
    padding-top: 0.1rem;
  }
  .what {
    display: grid;
    gap: 0.1rem;
    min-width: 0;
    flex: 1;
  }
  .pill {
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    border: 1px solid var(--color-rule-2);
    border-radius: 999px;
    padding: 0.05rem 0.5rem;
    color: var(--color-ink-2);
    white-space: nowrap;
  }
  .missing .pill {
    color: var(--color-danger);
    border-color: var(--color-danger);
  }
  .hint {
    margin: 0;
    color: var(--color-ink-2);
  }
  .candidates {
    list-style: none;
    margin: 0;
    padding: 0 0 0 2.1rem;
    display: grid;
    gap: 0.25rem;
  }
  .candidates li {
    display: flex;
    align-items: baseline;
    gap: 0.5rem;
    flex-wrap: wrap;
    min-width: 0;
  }
  details {
    padding-left: 2.1rem;
  }
  details summary {
    cursor: pointer;
    color: var(--color-ink-2);
  }
  details .candidates {
    padding-left: 0;
  }
  .outcome-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.75rem;
  }
  .outcome-head p {
    margin: 0;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
