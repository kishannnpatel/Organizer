<script lang="ts">
  /* Espace Photographe (docs/SPEC-photo.md, PLAN §10).
     P1 : les règles d'utilisation passent avant tout ; refuser ramène à Organizer sans rien créer.
     P2 : mot de passe (12 caractères minimum), déverrouillage, verrouillage automatique,
     délai après plusieurs échecs, réinitialisation qui ne touche aucune photo. La clé ne quitte
     jamais le processus Rust : cette page ne sait que « verrouillé » ou « déverrouillé ». */
  import { onDestroy } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    photoCreate,
    photoLock,
    photoReset,
    photoRulesAccept,
    photoSetAutoLock,
    photoStatus,
    photoTouch,
    photoUnlock,
    type PhotoStatus,
  } from "../lib/api";
  import { t, tb } from "../lib/i18n.svelte";
  import { RULES_VERSION } from "../lib/photoRules";
  import PhotoBackups from "./PhotoBackups.svelte";
  import PhotoImport from "./PhotoImport.svelte";
  import PhotoLibrary from "./PhotoLibrary.svelte";
  import PhotoRules from "./PhotoRules.svelte";

  let { onleave }: { onleave?: () => void } = $props();

  const AUTO_LOCK = [5, 10, 15, 30, 60];

  let status = $state<PhotoStatus | null>(null);
  let error = $state("");
  let info = $state("");
  let busy = $state(false);
  let reading = $state(false);
  let password = $state("");
  let confirm = $state("");
  let resetting = $state(false);
  let wait = $state(0);
  /** Partie de l'espace ouvert : trier les séances, ou importer une carte. */
  let view = $state<"trier" | "importer" | "sauvegardes">("trier");

  const chars = $derived([...password].length);
  const canCreate = $derived(!!status && chars >= status.min_chars && password === confirm && !busy);

  async function load() {
    const r = await photoStatus();
    if (r.ok) {
      status = r.value;
      wait = r.value.wait_secs;
    } else error = r.error;
  }
  load();

  // Décompte du délai après plusieurs échecs.
  const countdown = setInterval(() => {
    if (wait > 0) wait -= 1;
  }, 1000);

  // Verrouillage décidé par Rust (inactivité, mise en veille) : la page se referme.
  const unlisten = listen<string>("photo-verrou", (event) => {
    info = event.payload;
    load();
  });
  onDestroy(() => {
    clearInterval(countdown);
    unlisten.then((stop) => stop()).catch(() => undefined);
  });

  async function run(action: () => Promise<{ ok: true; value: PhotoStatus } | { ok: false; error: string }>) {
    error = "";
    info = "";
    busy = true;
    const r = await action();
    busy = false;
    password = "";
    confirm = "";
    if (r.ok) {
      status = r.value;
      wait = r.value.wait_secs;
    } else {
      error = r.error;
      await load();
    }
  }

  async function accept() {
    error = "";
    busy = true;
    const r = await photoRulesAccept(RULES_VERSION);
    busy = false;
    if (r.ok) await load();
    else error = r.error;
  }

  const create = () => run(() => photoCreate(password, confirm));
  const unlock = () => run(() => photoUnlock(password));
  const lock = () => run(photoLock);
  const reset = () => {
    resetting = false;
    return run(photoReset);
  };

  // Activité dans l'espace ouvert : repousse le verrouillage automatique (au plus toutes les 30 s).
  let lastTouch = 0;
  function activity() {
    if (!status?.unlocked) return;
    const now = Date.now();
    if (now - lastTouch < 30_000) return;
    lastTouch = now;
    photoTouch();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="tab photo" onkeydown={activity} onpointerdown={activity}>
  {#if error}<p class="notice" role="alert">{tb(error)}</p>{/if}
  {#if info}<p class="info" role="status">{tb(info)}</p>{/if}

  {#if status?.rules.needs}
    <PhotoRules mode="accept" {busy} onaccept={accept} onrefuse={() => onleave?.()} />
  {:else if status && !status.has_password}
    <form class="panel" aria-labelledby="photo-create-title" onsubmit={(e) => { e.preventDefault(); if (canCreate) create(); }}>
      <h3 id="photo-create-title">{t("Créer le mot de passe de l'espace")}</h3>
      <p>{t("Au moins {n} caractères. Il chiffre les miniatures, les analyses et tes séances. Il n'existe aucun moyen de le récupérer si tu l'oublies : garde-le dans un endroit sûr.", { n: status.min_chars })}</p>
      <div class="honest">
        <p class="strong">{t("Ce que le mot de passe ne protège pas")}</p>
        <p>{t("Tes photos restent des fichiers normaux dans leurs dossiers : quelqu'un qui utilise ta session macOS peut les ouvrir dans le Finder. La vraie protection, c'est une session macOS à ton nom avec un mot de passe, et FileVault activé.")}</p>
        <p>{t("Les chemins des photos importées ou rejetées restent lisibles dans le journal d'Organizer, qui sert à tout annuler.")}</p>
      </div>
      <label class="field">
        <span>{t("Mot de passe")}</span>
        <input type="password" autocomplete="new-password" bind:value={password} disabled={busy} />
      </label>
      <label class="field">
        <span>{t("Confirme le mot de passe")}</span>
        <input type="password" autocomplete="new-password" bind:value={confirm} disabled={busy} />
      </label>
      <p class="muted small" aria-live="polite">
        {t("{n} / {min} caractères", { n: chars, min: status.min_chars })}
        {#if confirm && password !== confirm} · {t("Les deux mots de passe ne sont pas identiques.")}{/if}
      </p>
      <div class="row">
        <button class="primary" type="submit" disabled={!canCreate}>{busy ? t("Création…") : t("Créer le mot de passe")}</button>
        <button class="link" type="button" onclick={() => (reading = true)}>{t("Règles d'utilisation")}</button>
      </div>
    </form>
  {:else if status && !status.unlocked}
    <form class="panel" aria-labelledby="photo-unlock-title" onsubmit={(e) => { e.preventDefault(); if (password && wait === 0) unlock(); }}>
      <h3 id="photo-unlock-title">{t("Espace verrouillé")}</h3>
      <p>{t("Entre ton mot de passe pour ouvrir l'Espace Photographe.")}</p>
      <label class="field">
        <span>{t("Mot de passe")}</span>
        <input type="password" autocomplete="current-password" bind:value={password} disabled={busy} />
      </label>
      {#if wait > 0}<p class="muted small" role="status">{t("Trop d'essais ratés : réessaie dans {s} s.", { s: wait })}</p>{/if}
      <div class="row">
        <button class="primary" type="submit" disabled={!password || wait > 0 || busy}>{busy ? t("Vérification…") : t("Déverrouiller")}</button>
        <button class="link" type="button" onclick={() => (reading = true)}>{t("Règles d'utilisation")}</button>
        <button class="link" type="button" onclick={() => (resetting = true)}>{t("Mot de passe oublié ?")}</button>
      </div>
      {#if resetting}
        <div class="confirm" role="alertdialog" aria-label={t("Réinitialiser l'espace")}>
          <span>{t("Réinitialiser efface le coffre chiffré de l'espace (réglages, miniatures, analyses). Tes photos ne sont jamais touchées. Tu pourras ensuite créer un nouveau mot de passe.")}</span>
          <button class="danger-button" type="button" onclick={reset} disabled={busy}>{t("Oui, réinitialiser l'espace")}</button>
          <button class="ghost" type="button" onclick={() => (resetting = false)}>{t("Non")}</button>
        </div>
      {/if}
    </form>
  {:else if status}
    <section class="bar" aria-labelledby="photo-open-title">
      <h3 id="photo-open-title">{t("Espace déverrouillé")}</h3>
      <label class="check">
        {t("Verrouillage automatique après")}
        <select value={status.auto_lock_minutes ?? 10} onchange={(e) => run(() => photoSetAutoLock(Number(e.currentTarget.value)))} disabled={busy}>
          {#each AUTO_LOCK as minutes (minutes)}<option value={minutes}>{t("{n} min", { n: minutes })}</option>{/each}
        </select>
      </label>
      <button class="ghost" onclick={lock} disabled={busy}>{t("Verrouiller maintenant")}</button>
      <button class="link" onclick={() => (reading = true)}>{t("Règles d'utilisation")}</button>
      <p class="muted small wide">{t("Il se verrouille aussi à la mise en veille et à la fermeture d'Organizer.")}</p>
    </section>
    <div class="views" role="tablist" aria-label={t("Espace Photographe")}>
      <button role="tab" aria-selected={view === "trier"} class:active={view === "trier"} onclick={() => (view = "trier")}>{t("Trier")}</button>
      <button role="tab" aria-selected={view === "importer"} class:active={view === "importer"} onclick={() => (view = "importer")}>{t("Importer")}</button>
      <button role="tab" aria-selected={view === "sauvegardes"} class:active={view === "sauvegardes"} onclick={() => (view = "sauvegardes")}>{t("Sauvegardes")}</button>
    </div>
    <div class="panel wide-panel" role="tabpanel">
      {#if view === "importer"}<PhotoImport />{:else if view === "sauvegardes"}<PhotoBackups />{:else}<PhotoLibrary />{/if}
    </div>
  {/if}

  {#if reading}<PhotoRules mode="read" onclose={() => (reading = false)} />{/if}
</div>

<style>
  .panel {
    display: grid;
    gap: 0.6rem;
    max-width: 38rem;
    padding: 1.1rem 1.2rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
  }
  .panel h3,
  .panel p {
    margin: 0;
  }
  .views {
    display: flex;
    gap: 0.3rem;
    border-bottom: 1px solid var(--color-rule);
  }
  .views button {
    background: none;
    border: none;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    color: var(--color-muted);
    padding: 0.45rem 0.8rem;
  }
  .views button.active {
    color: var(--color-ink);
    border-bottom-color: var(--color-accent);
  }
  .wide-panel {
    max-width: none;
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 0.9rem;
    align-items: center;
  }
  .bar h3 {
    margin: 0;
  }
  .bar .wide {
    flex-basis: 100%;
    margin: 0;
  }
  .honest {
    display: grid;
    gap: 0.3rem;
    padding: 0.7rem 0.85rem;
    border-left: 3px solid var(--color-accent);
    background: var(--color-paper);
    font-size: 0.875rem;
  }
  .field {
    display: grid;
    gap: 0.25rem;
    font-size: 0.875rem;
    color: var(--color-ink);
  }
  .field input {
    font: inherit;
    padding: 0.55rem 0.7rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper);
    color: var(--color-ink);
    max-width: 24rem;
  }
  .info {
    margin: 0;
    padding: 0.6rem 0.9rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    color: var(--color-ink);
  }
  .check {
    gap: 0.4rem;
  }
  .link {
    background: none;
    border: none;
    padding: 0.55rem 0.2rem;
    color: var(--color-accent);
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
  .confirm {
    display: flex;
    flex-wrap: wrap;
    gap: 0.6rem;
    align-items: center;
    padding: 0.6rem 0.75rem;
    border: 1px solid var(--color-danger);
    border-radius: var(--radius);
    background: var(--color-paper);
    color: var(--color-ink);
    font-size: 0.875rem;
  }
  .danger-button {
    background: transparent;
    color: var(--color-danger);
    border: 1px solid var(--color-danger);
    font-weight: 500;
  }
</style>
