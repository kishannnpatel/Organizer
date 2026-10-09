<script lang="ts">
  /* Mettre à la corbeille un dossier choisi à la main. Mêmes garde-fous que le reste :
     confirmation, politiques (rien de récent sauf un dossier vide, rien de protégé, jamais
     le dossier personnel ni Bureau/Documents…), et « Annuler » sur place. */
  import { act, pickFolder, type ActResult } from "../lib/api";
  import { t, tb } from "../lib/i18n.svelte";
  import { tilde } from "../lib/places.svelte";
  import ActOutcome from "./ActOutcome.svelte";

  let { ondone }: { ondone?: () => void } = $props();
  let picked = $state<string | null>(null);
  let result = $state<ActResult | null>(null);
  let error = $state("");
  let busy = $state(false);

  async function choose() {
    error = "";
    result = null;
    const r = await pickFolder(t("Dossier à mettre à la corbeille"));
    if (!r.ok) error = r.error;
    else if (r.value) picked = r.value;
  }

  /** Parent et nom. `\` n'est un séparateur que pour un chemin Windows (C:\…, \\serveur) :
   *  sous macOS et Linux, c'est un caractère permis dans un nom. */
  function split(path: string): [string, string] {
    const windows = /^([A-Za-z]:\\|\\\\)/.test(path);
    const cut = windows ? Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) : path.lastIndexOf("/");
    const root = windows ? path.slice(0, 3) : "/";
    const parent = path.slice(0, cut);
    return [parent.length < root.length ? root : parent, path.slice(cut + 1)];
  }

  let pending: [string, string] | null = null;

  async function send(parent: string, name: string, twice: boolean) {
    busy = true;
    const r = await act(parent, [{ kind: "trash", path: name }], twice);
    busy = false;
    picked = null;
    if (r.ok) {
      result = r.value;
      ondone?.();
    } else error = r.error;
  }

  async function confirm() {
    if (!picked) return;
    pending = split(picked);
    await send(pending[0], pending[1], false);
  }
</script>

<div class="manual">
  {#if picked}
    <div class="confirm" role="alertdialog" aria-label={t("Confirmation")}>
      <span>{t("Mettre « {p} » à la corbeille ? Tout reste restaurable avec « Annuler ».", { p: tilde(picked) })}</span>
      <button class="primary" onclick={confirm} disabled={busy}>{t("Oui, à la corbeille")}</button>
      <button class="ghost" onclick={() => (picked = null)} disabled={busy}>{t("Non")}</button>
    </div>
  {:else}
    <button class="ghost" onclick={choose}>{t("Mettre un dossier de mon choix à la corbeille…")}</button>
  {/if}
  {#if error}<p class="danger-text small" role="alert">{tb(error)}</p>{/if}
  {#if result}<ActOutcome {result} onconfirm={() => pending && send(pending[0], pending[1], true)} onundone={() => ondone?.()} />{/if}
</div>

<style>
  .manual {
    display: grid;
    gap: 0.5rem;
    justify-items: start;
  }
  .confirm {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
    align-items: center;
    padding: 0.6rem 0.75rem;
    border: 1px solid var(--color-danger);
    border-radius: var(--radius);
    background: var(--color-paper-2);
    color: var(--color-ink);
    font-size: 0.875rem;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
</style>
