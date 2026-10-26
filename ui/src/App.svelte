<script lang="ts">
  /* Hallmark · pre-emit critique: P4 H5 E4 S4 R5 V4
     Genre modern-minimal, base Cobalt, variante graphite pour le thème sombre.
     Parti pris : l'aperçu se lit comme un diff du disque (avant → après).
     Deux espaces bien séparés : les fichiers (menu à gauche, rangé par intention) et le Mac
     (coin en haut à droite, toujours visible, avec la température et le ventilateur en direct). */
  import { onDestroy, tick } from "svelte";
  import { folderLabel, i18n, pl, setLang, t, tb } from "./lib/i18n.svelte";
  import {
    apply,
    createDemo,
    macGlance,
    papersStatus,
    pickFolder,
    preview,
    reveal,
    startup,
    tidySuggestions,
    undo,
    type Glance,
    type Item,
    type Outcome,
    type Preview,
    type Startup,
    type TidyRow,
  } from "./lib/api";
  import { SvelteMap, SvelteSet } from "svelte/reactivity";
  import { formatSize, groupBy } from "./lib/format";
  import { undoneSummary } from "./lib/outcome";
  import { dueCount } from "./lib/papers";
  import AppearanceTab from "./tabs/AppearanceTab.svelte";
  import Backup from "./tabs/Backup.svelte";
  import BuildKit from "./tabs/BuildKit.svelte";
  import CloudOffline from "./tabs/CloudOffline.svelte";
  import PrivacyTab from "./tabs/PrivacyTab.svelte";
  import Assistant from "./tabs/Assistant.svelte";
  import DiskUsage from "./tabs/DiskUsage.svelte";
  import Disks from "./tabs/Disks.svelte";
  import Papers from "./tabs/Papers.svelte";
  import Traces from "./tabs/Traces.svelte";
  import EmptyFolders from "./tabs/EmptyFolders.svelte";
  import Logo from "./lib/Logo.svelte";
  import { loadPlaces } from "./lib/places.svelte";
  import PathLink from "./lib/PathLink.svelte";
  import HistoryTab from "./tabs/HistoryTab.svelte";
  import Duplicates from "./tabs/Duplicates.svelte";
  import Forgotten from "./tabs/Forgotten.svelte";
  import MacControl from "./tabs/MacControl.svelte";
  import NewFiles from "./tabs/NewFiles.svelte";
  import OldDownloads from "./tabs/OldDownloads.svelte";
  import Rules from "./tabs/Rules.svelte";
  import Summary from "./tabs/Summary.svelte";
  import Search from "./tabs/Search.svelte";
  import Sensitive from "./tabs/Sensitive.svelte";
  import WorkSessions from "./tabs/WorkSessions.svelte";

  type PageId =
    | "ranger"
    | "nouveaux"
    | "constituer"
    | "travail"
    | "historique"
    | "recherche"
    | "doublons"
    | "telechargements"
    | "oublies"
    | "vides"
    | "sensibles"
    | "disque"
    | "regles"
    | "bilan"
    | "sauvegardes"
    | "icloud"
    | "disques"
    | "papiers"
    | "traces"
    | "apparence"
    | "confidentialite"
    | "mac";

  /** Chaque page : titre, phrase qui dit à quoi elle sert, et si elle travaille sur le dossier choisi. */
  const PAGES: Record<PageId, { title: string; lead: string; folder: boolean }> = {
    ranger: { title: "Ranger un dossier", lead: "Tu vois où chaque fichier irait, tu décoches ce que tu veux garder, tu appliques. Tout s'annule.", folder: true },
    papiers: { title: "Mes papiers", lead: "Carte d'identité, passeport, titre de séjour, permis de conduire : retrouvés sur ton Mac, avec leur date d'expiration, pour ne pas découvrir trop tard qu'ils sont périmés.", folder: false },
    traces: { title: "Envoyer sans traces", lead: "Avant d'envoyer une photo ou un document : ce qu'il dit de toi sans qu'on le voie (lieu de la photo, appareil, auteur, société), puis des copies qui ne le disent plus.", folder: false },
    constituer: { title: "Constituer un dossier", lead: "Les pièces d'une démarche (dossier de location…) retrouvées sur ton Mac, puis copiées dans un dossier prêt à envoyer. Tes fichiers ne bougent pas.", folder: false },
    nouveaux: { title: "Nouveaux fichiers", lead: "Organizer surveille le dossier et te propose de ranger chaque fichier qui arrive.", folder: true },
    travail: { title: "Reprendre mon travail", lead: "Ce sur quoi tu as travaillé ces derniers jours, séance par séance. Un clic rouvre tous les documents d'une séance.", folder: false },
    historique: { title: "Où sont mes fichiers", lead: "La place actuelle de tout ce qu'Organizer a rangé, archivé, mis à la corbeille ou laissé en place.", folder: false },
    recherche: { title: "Recherche", lead: "Par mots et par sens, dans les noms des fichiers de tes dossiers habituels ou d'un dossier choisi.", folder: false },
    doublons: { title: "Doublons", lead: "Les fichiers en double dans tes dossiers, trouvés tout seuls : on garde le plus ancien, les copies vont à la corbeille.", folder: false },
    telechargements: { title: "Vieux téléchargements", lead: "Ce qui traîne dans tes téléchargements sans avoir servi depuis longtemps : installeurs déjà passés, archives déjà ouvertes, téléchargements jamais terminés.", folder: false },
    oublies: { title: "Dossiers oubliés", lead: "Les dossiers que tu n'as pas ouverts depuis longtemps, trouvés tout seuls : garder, archiver en .zip ou mettre à la corbeille.", folder: false },
    vides: { title: "Dossiers vides", lead: "Organizer trouve tout seul, dans tout ton dossier personnel, les dossiers qui ont un nom mais rien dedans.", folder: false },
    sensibles: { title: "Documents sensibles", lead: "RIB, pièces d'identité, impôts, fiches de paie, mots de passe qui traînent, trouvés tout seuls et mis à l'abri d'un clic.", folder: false },
    disque: { title: "Espace disque", lead: "Quels dossiers prennent de la place : mesuré tout seul dans ton dossier personnel ; clique un dossier pour voir ce qu'il contient, ou choisis-en un autre.", folder: false },
    sauvegardes: { title: "Ce que tu perdrais demain", lead: "Les fichiers qui n'existent que sur ce Mac : ni dans iCloud, ni dans une sauvegarde Time Machine. Et ce qu'il faut vérifier avant de vendre, donner ou faire réparer le Mac.", folder: false },
    disques: { title: "Mes disques", lead: "Ce que contiennent tes disques externes et clés USB, même débranchés : Organizer en garde le catalogue (noms seulement) et y cherche.", folder: false },
    icloud: { title: "iCloud sur ce Mac", lead: "Ce qui n'est que dans iCloud et ne s'ouvre pas sans réseau. Coche ce dont tu auras besoin, Organizer le télécharge sur ce Mac.", folder: false },
    regles: { title: "Règles et apprentissage", lead: "Tes règles « si … alors ranger dans … » et ce qu'Organizer a appris de tes corrections.", folder: false },
    bilan: { title: "Bilan", lead: "Ce qui a été rangé, archivé, mis à la corbeille ou annulé, mois par mois.", folder: false },
    apparence: { title: "Apparence", lead: "Thème, couleur principale, police et taille du texte de l'application.", folder: false },
    confidentialite: { title: "Confidentialité", lead: "Ce que l'application garde sur cet ordinateur, et comment tout effacer.", folder: false },
    mac: { title: "Contrôle du Mac", lead: "Ventilateur, températures, processeur, mémoire, batterie et disques - séparé du rangement.", folder: false },
  };

  /** Menu des fichiers, rangé par intention. */
  const MENU: { label: string; pages: [PageId, string][] }[] = [
    { label: "Ranger", pages: [["ranger", "Ranger un dossier"], ["nouveaux", "Nouveaux fichiers"], ["constituer", "Constituer un dossier"], ["papiers", "Mes papiers"], ["traces", "Envoyer sans traces"]] },
    { label: "Retrouver", pages: [["travail", "Reprendre mon travail"], ["historique", "Où sont mes fichiers"], ["recherche", "Recherche"]] },
    { label: "Faire le ménage", pages: [["doublons", "Doublons"], ["telechargements", "Vieux téléchargements"], ["oublies", "Dossiers oubliés"], ["vides", "Dossiers vides"], ["sensibles", "Documents sensibles"], ["disque", "Espace disque"]] },
    { label: "Sauvegarde", pages: [["sauvegardes", "Ce que tu perdrais"], ["icloud", "iCloud sur ce Mac"], ["disques", "Mes disques"]] },
    { label: "Réglages", pages: [["apparence", "Apparence"], ["regles", "Règles et apprentissage"], ["bilan", "Bilan"], ["confidentialite", "Confidentialité"]] },
  ];

  let tab = $state<PageId>("ranger");
  const page = $derived(PAGES[tab]);

  // Coin « Mon Mac » : toujours visible, rafraîchi toutes les 5 secondes, en lecture seule.
  let glance = $state<Glance | null>(null);
  async function refreshGlance() {
    const r = await macGlance();
    if (r.ok && r.value) glance = r.value;
  }
  refreshGlance();
  const glanceTimer = setInterval(refreshGlance, 5000);
  onDestroy(() => clearInterval(glanceTimer));
  const fanText = $derived.by(() => {
    const fan = glance?.fans[0];
    if (!glance) return "-";
    if (!fan) return t("aucun");
    return `${Math.round(fan.actual).toLocaleString(i18n.lang === "en" ? "en-US" : "fr-FR")} ${t("tr/min")}`;
  });

  let root = $state("");
  let recursive = $state(false);
  let busy = $state<"" | "analyse" | "apply" | "undo" | "demo">("");
  let error = $state("");
  let current = $state<Preview | null>(null);
  const unchecked = new SvelteSet<number>();
  let outcome = $state<{ kind: "apply" | "undo"; data: Outcome } | null>(null);
  const opened = new SvelteSet<number>();
  const overrides = new SvelteMap<number, string>();
  const knownFolders = $derived(current ? [...new Set(current.moves.map((m) => m.folder))] : []);
  let boot = $state<Startup | null>(null);

  const selected = $derived(current ? current.moves.filter((m) => !unchecked.has(m.index)) : []);
  const selectedBytes = $derived(selected.reduce((sum, m) => sum + m.size, 0));
  const groups = $derived(current ? groupBy(current.moves, (m) => m.folder) : []);
  const notProposed = $derived<Item[]>(current ? [...current.blocked, ...current.skipped] : []);

  // Suggestions de rangement : les dossiers habituels qui ont des fichiers en vrac.
  let tidy = $state<TidyRow[]>([]);
  tidySuggestions().then((r) => {
    if (r.ok && Array.isArray(r.value)) tidy = r.value;
  });

  async function tidyUp(path: string) {
    root = path;
    await analyse();
  }

  loadPlaces();

  // Papiers expirés ou qui expirent dans moins de six mois : un nombre à côté de « Mes
  // papiers », d'après la dernière recherche (rien n'est relu au démarrage).
  let papersDue = $state(0);
  papersStatus().then((r) => {
    if (r.ok && r.value) papersDue = dueCount(r.value.papers);
  });

  startup().then((result) => {
    if (result.ok) boot = result.value;
    else error = result.error;
  });

  async function choose() {
    error = "";
    const result = await pickFolder();
    if (!result.ok) error = result.error;
    else if (result.value) {
      root = result.value;
      if (tab === "ranger") await analyse();
    }
  }

  async function demo() {
    error = "";
    busy = "demo";
    const result = await createDemo();
    busy = "";
    if (!result.ok) {
      error = result.error;
      return;
    }
    root = result.value;
    if (tab === "ranger") await analyse();
  }

  async function analyse() {
    error = "";
    outcome = null;
    busy = "analyse";
    const result = await preview(root, recursive);
    busy = "";
    if (result.ok) {
      current = result.value;
      unchecked.clear();
      opened.clear();
      overrides.clear();
    } else {
      current = null;
      error = result.error;
    }
  }

  async function confirmApply() {
    if (!current || selected.length === 0) return;
    error = "";
    busy = "apply";
    const result = await apply(
      current.id,
      selected.map((m) => m.index),
      [...overrides.entries()],
    );
    busy = "";
    if (result.ok) {
      outcome = { kind: "apply", data: result.value };
      current = null;
    } else {
      error = result.error;
    }
  }

  async function undoLast() {
    error = "";
    busy = "undo";
    const result = await undo();
    busy = "";
    if (result.ok) {
      outcome = { kind: "undo", data: result.value };
      current = null;
    } else {
      outcome = null;
      error = result.error;
    }
  }

  async function show(path: string) {
    const r = await reveal(path);
    if (!r.ok) error = r.error;
  }

  const join = (base: string, rel: string) => (base ? `${base.replace(/\/$/, "")}/${rel}` : rel);
  const folderOf = (rel: string) => (rel.includes("/") ? rel.slice(0, rel.lastIndexOf("/")) : "");
  const movedGroups = $derived(outcome ? groupBy(outcome.data.moved, (m) => folderOf(m.detail)) : []);
  const leftApps = $derived(outcome ? outcome.data.left.filter((l) => l.path.toLowerCase().endsWith(".app")) : []);
  const leftOthers = $derived(outcome ? outcome.data.left.filter((l) => !l.path.toLowerCase().endsWith(".app")) : []);

  // « Demander à l'IA » : une bulle en bas à droite, sur toutes les pages, qui ouvre un panneau
  // latéral (⌘K). Le panneau reste monté une fois fermé : la conversation est gardée.
  let askOpen = $state(false);
  async function openAsk(open: boolean) {
    askOpen = open;
    if (open) {
      await tick();
      document.querySelector<HTMLInputElement>("#assistant-panel input[type='search']")?.focus();
    }
  }
  function onKey(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      openAsk(!askOpen);
    } else if (e.key === "Escape" && askOpen) {
      openAsk(false);
    }
  }

  function flip(set: SvelteSet<number>, index: number) {
    if (set.has(index)) set.delete(index);
    else set.add(index);
  }

  function toggleGroup(indexes: number[], on: boolean) {
    for (const index of indexes) {
      if (on) unchecked.delete(index);
      else unchecked.add(index);
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="shell">
  <header class="topbar">
    <div class="brand">
      <Logo size={40} />
      <span class="mark">Organizer</span>
    </div>
    <div class="corner">
    <div class="lang" role="group" aria-label={t("Langue")}>
      <button class:active={i18n.lang === "fr"} aria-pressed={i18n.lang === "fr"} onclick={() => setLang("fr")}>FR</button>
      <button class:active={i18n.lang === "en"} aria-pressed={i18n.lang === "en"} onclick={() => setLang("en")}>EN</button>
    </div>
    <button
      class="mac-corner"
      class:active={tab === "mac"}
      onclick={() => (tab = "mac")}
      aria-current={tab === "mac" ? "page" : undefined}
      aria-label={t("Contrôle du Mac : ventilateur et santé")}
    >
      <span class="mac-label">{t("Mon Mac")}</span>
      <span class="mac-values">
        <span><span class="muted">{t("Temp.")}</span> {glance && glance.celsius !== null ? `${Math.round(glance.celsius)} °C` : "-"}</span>
        <span><span class="muted">{t("Ventilateur")}</span> {fanText}{glance?.manual ? t(" · manuel") : ""}</span>
        {#if glance && glance.battery !== null}<span><span class="muted">{t("Batterie")}</span> {Math.round(glance.battery)} %</span>{/if}
      </span>
    </button>
    </div>
  </header>

  {#if boot?.journal_error}
    <p class="notice danger" role="alert">{t("Journal indisponible : {e}", { e: tb(boot.journal_error) })}</p>
  {/if}
  {#if boot && boot.recovered.length + boot.attention.length > 0}
    <section class="notice" aria-label={t("Reprise après interruption")}>
      <strong>{t("Un rangement avait été interrompu.")}</strong>
      {#if boot.recovered.length > 0}
        {pl(boot.recovered.length, "déplacement terminé", "déplacements terminés")} {t("proprement")}.
      {/if}
      {#each boot.attention as item, i (i)}
        <p class="mono small">{item.path} - {tb(item.detail)}</p>
      {/each}
    </section>
  {/if}

  <div class="layout">
    <nav class="side" aria-label={t("Fichiers")}>
      {#each MENU as section (section.label)}
        <p class="side-label">{t(section.label)}</p>
        <ul>
          {#each section.pages as [id, label] (id)}
            <li>
              <button class:active={tab === id} onclick={() => (tab = id)} aria-current={tab === id ? "page" : undefined}
                >{t(label)}{#if id === "papiers" && papersDue > 0}<span class="due" title={t("{n} à renouveler", { n: pl(papersDue, "papier") })}>{papersDue}</span>{/if}</button
              >
            </li>
          {/each}
        </ul>
      {/each}
    </nav>

    <main class="main">
      <div class="page-head">
        <div>
          <h1>{t(page.title)}</h1>
          <p class="lead">{t(page.lead)}</p>
        </div>
        {#if tab === "ranger"}
          <button class="ghost" onclick={undoLast} disabled={busy !== ""}>
            {busy === "undo" ? t("Annulation…") : t("Annuler le dernier rangement")}
          </button>
        {/if}
      </div>

      {#if page.folder}
        <section class="pick" aria-label={t("Dossier")}>
          <div class="row">
            <input
              class="path mono"
              type="text"
              placeholder={t("Dossier, par exemple /Users/toi/Bureau")}
              bind:value={root}
              onkeydown={(e) => e.key === "Enter" && busy === "" && tab === "ranger" && analyse()}
              aria-label={t("Chemin du dossier")}
            />
            <button class="ghost" onclick={choose} disabled={busy !== ""}>{t("Choisir…")}</button>
            {#if tab === "ranger"}
              <button class="primary" onclick={analyse} disabled={busy !== "" || root.trim() === ""}>
                {busy === "analyse" ? t("Analyse…") : t("Aperçu du rangement")}
              </button>
            {/if}
          </div>
          <div class="row options">
            {#if tab === "ranger"}
              <label class="check"><input type="checkbox" bind:checked={recursive} /> {t("Inclure les sous-dossiers")}</label>
            {:else}
              <span class="muted small">{t("Le même dossier sert à toutes les pages.")}</span>
            {/if}
            <button class="link" onclick={demo} disabled={busy !== ""}>
              {busy === "demo" ? t("Création…") : t("Pas d'idée ? Créer un dossier de démo en désordre")}
            </button>
          </div>
        </section>
      {/if}

      {#if tab === "ranger" && !current && !outcome && tidy.length > 0}
        <section class="suggestions" aria-label={t("Suggestions")}>
          <h3>{t("Suggestions")}</h3>
          <div class="chips">
            {#each tidy as s (s.path)}
              <button class="chip" onclick={() => tidyUp(s.path)} disabled={busy !== ""}>
                {t("Ranger {d}", { d: folderLabel(s.name) })} <span class="muted">· {pl(s.files, "fichier en vrac", "fichiers en vrac")}</span>
              </button>
            {/each}
          </div>
        </section>
      {/if}

      {#if error}
        <p class="notice danger" role="alert">{tb(error)}</p>
      {/if}

      {#if tab === "constituer"}
        <BuildKit />
      {:else if tab === "travail"}
        <WorkSessions />
      {:else if tab === "historique"}
        <HistoryTab />
      {:else if tab === "mac"}
        <MacControl />
      {:else if tab === "nouveaux"}
        <NewFiles {root} />
      {:else if tab === "oublies"}
        <Forgotten />
      {:else if tab === "telechargements"}
        <OldDownloads />
      {:else if tab === "vides"}
        <EmptyFolders />
      {:else if tab === "doublons"}
        <Duplicates />
      {:else if tab === "sensibles"}
        <Sensitive />
      {:else if tab === "disque"}
        <DiskUsage />
      {:else if tab === "recherche"}
        <Search />
      {:else if tab === "sauvegardes"}
        <Backup ongo={(p) => (tab = p as PageId)} />
      {:else if tab === "icloud"}
        <CloudOffline />
      {:else if tab === "disques"}
        <Disks />
      {:else if tab === "traces"}
        <Traces />
      {:else if tab === "papiers"}
        <Papers onupdate={(n) => (papersDue = n)} />
      {:else if tab === "regles"}
        <Rules />
      {:else if tab === "bilan"}
        <Summary />
      {:else if tab === "apparence"}
        <AppearanceTab />
      {:else if tab === "confidentialite"}
        <PrivacyTab />
      {/if}

  {#if tab === "ranger" && current}
    <section class="preview" aria-label={t("Aperçu du rangement")}>
      <div class="summary">
        <h2>{t("Aperçu")}</h2>
        <p class="muted">
          {t("{a} à ranger · {b} en place ·", { a: pl(current.moves.length, "fichier"), b: pl(notProposed.length, "élément laissé", "éléments laissés") })}
          <span class="mono">{current.root}</span>
        </p>
      </div>

      {#if current.moves.length === 0}
        <p class="empty">{t("Rien à ranger ici : tout est déjà à sa place, ou protégé.")}</p>
      {/if}

      {#each groups as [folder, rows] (folder)}
        {@const indexes = rows.map((r) => r.index)}
        {@const allOn = indexes.every((i) => !unchecked.has(i))}
        <div class="group">
          <label class="group-head">
            <input type="checkbox" checked={allOn} onchange={(e) => toggleGroup(indexes, e.currentTarget.checked)} />
            <span class="folder">{folder}/</span>
            <span class="muted small">{pl(rows.length, "fichier")}</span>
          </label>
          <ul>
            {#each rows as row (row.index)}
              <li class:off={unchecked.has(row.index)}>
                <input
                  type="checkbox"
                  checked={!unchecked.has(row.index)}
                  onchange={() => flip(unchecked, row.index)}
                  aria-label={t("Ranger {f}", { f: row.from })}
                />
                <span class="before mono"><PathLink path={row.from} root={current.root} /></span>
                <span class="arrow" aria-hidden="true">→</span>
                <span class="after mono">
                  {#if overrides.has(row.index)}{overrides.get(row.index)}/{row.from.split("/").pop()} <span class="pill">{t("corrigé")}</span>{:else}{row.to}{/if}
                </span>
                <button class="why" onclick={() => flip(opened, row.index)} aria-expanded={opened.has(row.index)}>
                  {t("Pourquoi ?")}
                </button>
                {#if opened.has(row.index)}
                  <p class="explain small">
                    <span class="pill">{tb(row.stage)}</span> {tb(row.why)} · {formatSize(row.size)} · {t("politiques vérifiées")}
                  </p>
                  <label class="explain small">
                    {t("Ranger plutôt dans")}
                    <input
                      class="mono folder-input"
                      list="dossiers-connus"
                      placeholder={row.folder}
                      value={overrides.get(row.index) ?? ""}
                      onchange={(e) => {
                        const v = e.currentTarget.value.trim();
                        if (v) overrides.set(row.index, v);
                        else overrides.delete(row.index);
                      }}
                    />
                    <span class="muted">{t("(retenu comme exemple pour la prochaine fois)")}</span>
                  </label>
                {/if}
              </li>
            {/each}
          </ul>
        </div>
      {/each}

      <datalist id="dossiers-connus">
        {#each knownFolders as f (f)}<option value={f}></option>{/each}
      </datalist>

      {#if notProposed.length > 0}
        <details class="left-alone">
          <summary>{t("Laissés en place ({n}) - et pourquoi", { n: notProposed.length })}</summary>
          <ul>
            {#each notProposed as item, i (i)}
              <li><span class="mono"><PathLink path={item.path} root={current.root} /></span> <span class="muted">- {tb(item.detail)}</span></li>
            {/each}
          </ul>
        </details>
      {/if}
    </section>

    <div class="action-bar">
      <span class="muted">{pl(selected.length, "fichier sélectionné", "fichiers sélectionnés")} · {formatSize(selectedBytes)}</span>
      <button class="primary" onclick={confirmApply} disabled={busy !== "" || selected.length === 0}>
        {busy === "apply" ? t("Rangement…") : t("Appliquer ({n})", { n: selected.length })}
      </button>
    </div>
  {/if}

  {#if tab === "ranger" && outcome}
    <section class="outcome" aria-label={t("Résultat")} role="status">
      <h2>
        {outcome.kind === "apply"
          ? pl(outcome.data.moved.length, "fichier rangé", "fichiers rangés")
          : undoneSummary(outcome.data.moved.length, outcome.data.removed?.length ?? 0)}
      </h2>
      {#if outcome.data.failed.length + outcome.data.refused.length > 0}
        <ul class="failures">
          {#each [...outcome.data.failed, ...outcome.data.refused] as item, i (i)}
            <li><span class="mono"><PathLink path={item.path} root={outcome.data.root} /></span> <span class="danger-text">- {tb(item.detail)}</span></li>
          {/each}
        </ul>
      {/if}
      {#if outcome.kind === "apply" && outcome.data.moved.length > 0}
        <h3>{t("Où sont tes fichiers maintenant")}</h3>
        <p class="muted small mono">{outcome.data.root}</p>
        {#each movedGroups as [folder, items] (folder)}
          <div class="report-group">
            <div class="report-head">
              <span class="folder"><PathLink path={folder} root={outcome.data.root} label={`${folder || t("(racine)")}/`} /></span>
              <span class="muted small">{pl(items.length, "fichier")}</span>
              <button class="link small" onclick={() => show(join(outcome?.data.root ?? "", items[0]?.detail ?? ""))}>{t("Montrer dans le Finder")}</button>
            </div>
            <ul>
              {#each items as item, i (i)}
                <li class="mono small"><PathLink path={item.detail} root={outcome.data.root} label={item.detail.split("/").pop()} /> <span class="muted">← {item.path}</span></li>
              {/each}
            </ul>
          </div>
        {/each}
      {/if}
      {#if leftApps.length > 0}
        <h3>{t("Applications ({n})", { n: leftApps.length })}</h3>
        <p class="muted small">{t("Organizer ne déplace jamais une application : elles sont restées ici.")}</p>
        <ul>
          {#each leftApps as item, i (i)}
            <li class="report-line">
              <span class="mono small"><PathLink path={join(outcome.data.root, item.path)} /></span>
              <button class="link small" onclick={() => show(join(outcome?.data.root ?? "", item.path))}>{t("Montrer")}</button>
            </li>
          {/each}
        </ul>
      {/if}
      {#if leftOthers.length > 0}
        <details class="left-alone">
          <summary>{t("Laissés à leur place ({n}) - et pourquoi", { n: leftOthers.length })}</summary>
          <ul>
            {#each leftOthers as item, i (i)}
              <li><span class="mono"><PathLink path={item.path} root={outcome.data.root} /></span> <span class="muted">- {tb(item.detail)}</span></li>
            {/each}
          </ul>
        </details>
      {/if}
      {#if outcome.data.kept_dirs.length > 0}
        <p class="muted small">{t("Dossiers gardés car non vides : {d}", { d: outcome.data.kept_dirs.join(", ") })}</p>
      {/if}
      {#if outcome.kind === "apply"}
        <p class="muted small">{t("Tout reste retrouvable plus tard dans « Où sont mes fichiers », ou en demandant à l'IA.")}</p>
      {/if}
      {#if outcome.kind === "apply" && outcome.data.moved.length > 0}
        <button class="ghost" onclick={undoLast} disabled={busy !== ""}>{t("Annuler ce rangement")}</button>
      {/if}
    </section>
  {/if}
    </main>
  </div>

  <aside id="assistant-panel" class="ask-panel" class:open={askOpen} aria-label={t("Demander à l'IA")} aria-hidden={!askOpen} inert={!askOpen}>
    <header class="ask-head">
      <h2>{t("Demander à l'IA")}</h2>
      <span class="muted small">⌘K</span>
      <button class="ask-close" onclick={() => openAsk(false)} aria-label={t("Fermer le panneau")}>
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M3 3l10 10M13 3L3 13" /></svg>
      </button>
    </header>
    <Assistant {root} />
  </aside>
  {#if !askOpen}
    <button
      class="ask-bubble"
      class:raised={tab === "ranger" && !!current}
      onclick={() => openAsk(true)}
      aria-controls="assistant-panel"
      aria-expanded="false"
      title={t("Demander à l'IA (⌘K)")}
    >
      <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
        <path d="M4 5.5A2.5 2.5 0 0 1 6.5 3h11A2.5 2.5 0 0 1 20 5.5v8a2.5 2.5 0 0 1-2.5 2.5H10l-4.5 4v-4A2.5 2.5 0 0 1 4 13.5z" />
      </svg>
      <span class="ask-label">{t("Demander à l'IA")}</span>
    </button>
  {/if}
</div>

<style>
  /* Pleine largeur : en plein écran, le menu reste collé à gauche, « Mon Mac » à droite, et
     le contenu prend toute la place (pas de colonne centrée avec des marges vides). */
  .shell {
    width: 100%;
    margin: 0;
    padding: 0 clamp(1rem, 2vw, 2.5rem) 6rem;
    box-sizing: border-box;
  }
  .topbar {
    user-select: none;
    -webkit-user-select: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    flex-wrap: wrap;
    padding: 0.75rem 0;
    border-bottom: 1px solid var(--color-rule);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 0.7rem;
    min-width: 0;
  }
  .corner {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    flex-wrap: wrap;
  }
  .lang {
    display: inline-flex;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    overflow: hidden;
  }
  .lang button {
    background: transparent;
    color: var(--color-muted);
    border: none;
    border-radius: 0;
    padding: 0.35rem 0.6rem;
    font-family: var(--font-mono);
    font-size: 0.75rem;
  }
  .lang button.active {
    background: var(--color-accent);
    color: var(--color-accent-ink);
  }
  /* Coin « Mon Mac » : séparé du rangement, toujours visible. */
  .mac-corner {
    display: flex;
    align-items: center;
    gap: 0.9rem;
    padding: 0.5rem 0.85rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper-2);
    color: var(--color-ink);
    text-align: left;
    white-space: normal;
  }
  .mac-corner:hover,
  .mac-corner.active {
    border-color: var(--color-accent);
  }
  .mac-label {
    font-family: var(--font-display);
    font-weight: 600;
    color: var(--color-accent);
    white-space: nowrap;
  }
  .mac-values {
    display: flex;
    gap: 0.25rem 0.9rem;
    flex-wrap: wrap;
    font-family: var(--font-mono);
    font-size: 0.75rem;
  }
  .mac-values > span {
    white-space: nowrap;
  }
  .layout {
    display: grid;
    grid-template-columns: clamp(12rem, 15vw, 16rem) minmax(0, 1fr);
    gap: clamp(1.25rem, 2.5vw, 3rem);
    align-items: start;
  }
  .side {
    position: sticky;
    top: 0;
    max-height: 100vh;
    overflow-y: auto;
    box-sizing: border-box;
    padding: 1.25rem 0;
  }
  .side-label {
    margin: 1rem 0 0.3rem;
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    color: var(--color-muted);
  }
  .side-label:first-child {
    margin-top: 0;
  }
  .side button {
    display: block;
    width: 100%;
    text-align: left;
    background: none;
    border: none;
    border-left: 2px solid transparent;
    border-radius: 0;
    color: var(--color-ink-2);
    padding: 0.4rem 0.75rem;
  }
  .side button:hover {
    color: var(--color-ink);
    background: var(--color-paper-2);
  }
  .side .due {
    display: inline-block;
    margin-left: 0.4rem;
    min-width: 1.1rem;
    padding: 0 0.3rem;
    border-radius: 999px;
    background: var(--color-danger);
    color: var(--color-paper);
    font-size: 0.6875rem;
    line-height: 1.1rem;
    text-align: center;
  }
  .side button.active {
    color: var(--color-ink);
    font-weight: 500;
    border-left-color: var(--color-accent);
    background: var(--color-paper-2);
  }
  .main {
    min-width: 0;
    padding-top: 1.25rem;
  }
  .page-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 1rem;
    flex-wrap: wrap;
  }
  .page-head > div {
    flex: 1 1 22rem;
    min-width: 0;
  }
  .lead {
    margin: 0.35rem 0 0;
    color: var(--color-ink-2);
    max-width: 60rem;
  }
  .mark {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 1.6rem;
    letter-spacing: var(--tracking-tight);
    color: var(--color-ink);
  }
  h1,
  h2 {
    font-family: var(--font-display);
    font-weight: 500;
    color: var(--color-ink);
    letter-spacing: var(--tracking-tight);
    margin: 0;
  }
  h1 {
    font-size: clamp(1.4rem, 1.5vw + 0.9rem, 1.9rem);
    overflow-wrap: anywhere;
  }
  h2 {
    font-size: 1.25rem;
  }
  .pick {
    padding: 0.5rem 0 0.75rem;
    border-bottom: 1px solid var(--color-rule);
  }
  .suggestions {
    padding: 1rem 0 0.5rem;
  }
  .suggestions h3 {
    font-family: var(--font-display);
    font-weight: 500;
    font-size: 1rem;
    color: var(--color-ink);
    margin: 0 0 0.5rem;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .chip {
    background: var(--color-paper-2);
    border: 1px solid var(--color-rule-2);
    color: var(--color-ink);
    border-radius: 999px;
    padding: 0.45rem 0.9rem;
  }
  .chip:hover {
    border-color: var(--color-accent);
  }
  .row {
    display: flex;
    gap: 0.5rem;
    margin-top: 1rem;
    flex-wrap: wrap;
    align-items: center;
  }
  .options {
    justify-content: space-between;
    margin-top: 0.75rem;
  }
  .path {
    flex: 1 1 18rem;
    min-width: 0;
    padding: 0.6rem 0.75rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper-2);
    color: var(--color-ink);
  }
  button {
    font: inherit;
    font-size: 0.875rem;
    border-radius: var(--radius);
    padding: 0.55rem 0.9rem;
    cursor: pointer;
    white-space: nowrap;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .primary {
    background: var(--color-accent);
    color: var(--color-accent-ink);
    border: 1px solid var(--color-accent);
    font-weight: 500;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
  .link {
    background: none;
    border: none;
    color: var(--color-accent);
    padding: 0;
    white-space: normal;
    text-align: left;
  }
  .check {
    display: inline-flex;
    gap: 0.4rem;
    align-items: center;
    font-size: 0.875rem;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
    min-width: 0;
  }
  .small {
    font-size: 0.8125rem;
  }
  .muted {
    color: var(--color-muted);
  }
  .notice {
    margin: 1rem 0 0;
    padding: 0.75rem 1rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper-2);
  }
  .danger {
    border-color: var(--color-danger);
    color: var(--color-danger);
  }
  .danger-text {
    color: var(--color-danger);
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: 0.25rem 1rem;
    align-items: baseline;
    padding: 1rem 0;
    border-top: 1px solid var(--color-rule);
  }
  .summary p {
    margin: 0;
    min-width: 0;
  }
  .empty {
    padding: 2rem 0;
    color: var(--color-muted);
  }
  .group {
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    margin-bottom: 0.75rem;
    background: var(--color-paper-2);
  }
  .group-head {
    display: flex;
    gap: 0.6rem;
    align-items: center;
    padding: 0.6rem 0.75rem;
    border-bottom: 1px solid var(--color-rule);
  }
  .folder {
    font-family: var(--font-mono);
    font-weight: 500;
    color: var(--color-accent);
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .group li {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto minmax(0, 1fr) auto;
    gap: 0.6rem;
    align-items: center;
    padding: 0.45rem 0.75rem;
    border-bottom: 1px solid var(--color-rule);
  }
  .group li:last-child {
    border-bottom: none;
  }
  .group li.off .before,
  .group li.off .after {
    color: var(--color-muted);
    text-decoration: line-through;
  }
  .before {
    color: var(--color-ink-2);
  }
  .after {
    color: var(--color-ink);
  }
  .arrow {
    color: var(--color-muted);
  }
  .why {
    background: none;
    border: none;
    color: var(--color-muted);
    font-size: 0.75rem;
    padding: 0.2rem 0.3rem;
  }
  .explain {
    grid-column: 2 / -1;
    margin: 0;
    color: var(--color-ink-2);
  }
  .folder-input {
    margin: 0 0.4rem;
    padding: 0.25rem 0.4rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper);
    color: var(--color-ink);
    max-width: 14rem;
  }
  .pill {
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    border: 1px solid var(--color-rule-2);
    border-radius: 999px;
    padding: 0.05rem 0.45rem;
  }
  .left-alone {
    margin: 1rem 0;
    font-size: 0.875rem;
  }
  .left-alone summary {
    cursor: pointer;
    color: var(--color-ink-2);
  }
  .left-alone li {
    padding: 0.25rem 0;
  }
  .action-bar {
    position: fixed;
    bottom: 0;
    left: 0;
    right: 0;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
    padding: 0.75rem 1rem;
    border-top: 1px solid var(--color-rule);
    background: var(--color-paper);
  }
  .outcome {
    margin-top: 1.5rem;
    padding: 1.25rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
  }
  .outcome .failures {
    margin: 0.75rem 0;
    font-size: 0.875rem;
  }
  .outcome button {
    margin-top: 0.75rem;
  }
  .outcome h3 {
    font-family: var(--font-display);
    font-weight: 500;
    color: var(--color-ink);
    margin: 1.25rem 0 0.25rem;
    font-size: 1rem;
  }
  .outcome p {
    margin: 0.25rem 0;
  }
  .outcome .link {
    margin-top: 0;
  }
  .report-group {
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper);
    margin: 0.5rem 0;
  }
  .report-head {
    display: flex;
    gap: 0.75rem;
    align-items: baseline;
    flex-wrap: wrap;
    padding: 0.5rem 0.75rem;
    border-bottom: 1px solid var(--color-rule);
  }
  .report-group li {
    padding: 0.3rem 0.75rem;
  }
  .report-line {
    display: flex;
    gap: 0.75rem;
    align-items: baseline;
    flex-wrap: wrap;
    padding: 0.25rem 0;
  }
  /* Bulle « Demander à l'IA » et son panneau latéral. */
  .ask-bubble {
    position: fixed;
    right: clamp(1rem, 2vw, 2rem);
    bottom: 1.25rem;
    z-index: 30;
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    padding: 0.7rem 1.05rem 0.7rem 0.85rem;
    border: 1px solid var(--color-accent);
    border-radius: 999px;
    background: var(--color-accent);
    color: var(--color-accent-ink);
    font-weight: 500;
  }
  .ask-bubble.raised {
    bottom: 4.75rem;
  }
  .ask-bubble svg {
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linejoin: round;
  }
  .ask-bubble:focus-visible {
    outline: 2px solid var(--color-ink);
    outline-offset: 2px;
  }
  .ask-panel {
    position: fixed;
    top: 0;
    right: 0;
    bottom: 0;
    z-index: 40;
    width: min(26rem, 100vw);
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    background: var(--color-paper);
    border-left: 1px solid var(--color-rule-2);
    transform: translateX(100%);
    visibility: hidden;
    transition:
      transform 160ms ease-out,
      visibility 0s linear 160ms;
  }
  .ask-panel.open {
    transform: none;
    visibility: visible;
    transition: transform 160ms ease-out;
  }
  @media (prefers-reduced-motion: reduce) {
    .ask-panel,
    .ask-panel.open {
      transition: none;
    }
  }
  .ask-head {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    padding: 0.85rem 1.1rem;
    border-bottom: 1px solid var(--color-rule);
  }
  .ask-head h2 {
    font-size: 1.05rem;
    flex: 1;
  }
  .ask-close {
    display: inline-flex;
    padding: 0.4rem;
    background: transparent;
    border: 1px solid var(--color-rule-2);
    color: var(--color-ink);
  }
  .ask-close svg {
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
  }
  @media (max-width: 640px) {
    .ask-label {
      display: none;
    }
    .ask-bubble {
      padding: 0.8rem;
    }
  }
  @media (max-width: 760px) {
    .layout {
      grid-template-columns: minmax(0, 1fr);
      gap: 0;
    }
    .side {
      position: static;
      padding: 0.75rem 0 0;
      display: flex;
      flex-wrap: wrap;
      gap: 0.25rem 0.5rem;
      border-bottom: 1px solid var(--color-rule);
    }
    .side-label {
      display: none;
    }
    .side ul {
      display: contents;
    }
    .side button {
      border-left: none;
      border-bottom: 2px solid transparent;
      padding: 0.4rem 0.5rem;
      white-space: nowrap;
    }
    .side button.active {
      border-bottom-color: var(--color-accent);
    }
  }
  @media (max-width: 640px) {
    .group li {
      grid-template-columns: auto minmax(0, 1fr);
    }
    .arrow {
      display: none;
    }
    .after,
    .why,
    .explain {
      grid-column: 2;
    }
  }
</style>
