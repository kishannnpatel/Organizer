<script lang="ts">
  /* Hallmark · pre-emit critique: P4 H4 E4 S4 R5 V4
     Assistant, dans le panneau latéral ouvert par la bulle (⌘K) : une conversation. On lui
     demande où est un fichier, quel fichier contient une phrase, où sont ses applications.
     Il ne fait que chercher et lire ; Claude n'est appelé qu'avec la clé et l'accord de
     l'utilisateur. Les questions et les réponses ne sont gardées que le temps de la session. */
  import { tick } from "svelte";
  import { t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import { tilde } from "../lib/places.svelte";
  import {
    ask,
    assistantConfigure,
    assistantForgetKey,
    assistantSettings,
    reveal,
    type Answer,
    type AssistantSettings,
  } from "../lib/api";

  let { root }: { root: string } = $props();

  const EXAMPLES = [
    "Où est ma facture EDF ?",
    "Quel fichier contient « code wifi » ?",
    "Où sont mes applications ?",
    "Où est passé contrat.docx ?",
    "Le PDF téléchargé sur le site de la CAF",
    "Sur quel disque est mon projet 2023 ?",
  ];
  const SOURCES: Record<string, string> = {
    folder: "dossier choisi",
    content: "contenu",
    history: "historique",
    left_in_place: "laissé en place",
    spotlight: "Spotlight",
    disk: "disque externe",
  };

  /** Un échange : la question, puis la réponse (ou l'erreur) quand elle arrive. */
  interface Turn {
    id: number;
    question: string;
    answer: Answer | null;
    error: string;
  }

  let question = $state("");
  let turns = $state<Turn[]>([]);
  let nextId = 0;
  let busy = $state(false);
  let error = $state("");
  let settings = $state<AssistantSettings | null>(null);
  let showSettings = $state(false);
  let key = $state("");
  let model = $state("");
  let consent = $state(false);
  let saved = $state("");
  let thread = $state<HTMLElement | null>(null);
  let field = $state<HTMLInputElement | null>(null);

  assistantSettings().then((r) => {
    if (r.ok && r.value) load(r.value);
  });

  function load(value: AssistantSettings) {
    settings = value;
    model = value.model;
    consent = value.consent;
  }

  const claudeReady = $derived(!!settings?.key_hint && !!settings?.consent);

  /** Fait défiler le fil jusqu'à la question `id` : la réponse se lit depuis son début. */
  async function showTurn(id: number) {
    await tick();
    const asked = thread?.querySelector<HTMLElement>(`[data-turn="${id}"]`);
    if (thread && asked) thread.scrollTop = Math.max(0, asked.offsetTop - 12);
  }

  async function run(text = question) {
    const asked = text.trim();
    if (!asked || busy) return;
    const turn: Turn = { id: nextId++, question: asked, answer: null, error: "" };
    turns = [...turns, turn];
    question = "";
    busy = true;
    showTurn(turn.id);
    const r = await ask(root, asked);
    busy = false;
    turns = turns.map((x) => (x.id === turn.id ? { ...x, answer: r.ok ? r.value : null, error: r.ok ? "" : r.error } : x));
    await showTurn(turn.id);
    field?.focus();
  }

  async function save() {
    error = "";
    saved = "";
    const r = await assistantConfigure(model, consent, key);
    if (r.ok) {
      load(r.value);
      key = "";
      saved = t("Réglages enregistrés.");
    } else error = r.error;
  }

  async function forget() {
    const r = await assistantForgetKey();
    if (r.ok) {
      load(r.value);
      saved = t("Clé oubliée.");
    } else error = r.error;
  }

  async function show(path: string) {
    const r = await reveal(path);
    if (!r.ok) error = r.error;
  }
</script>

<div class="assistant">
  <div class="thread" bind:this={thread}>
    {#if turns.length === 0}
      <p class="intro">{t("Demande-moi où est un fichier, quel fichier contient une phrase, ou où sont tes applications.")}</p>
      <div class="examples" aria-label={t("Exemples de questions")}>
        {#each EXAMPLES as example (example)}
          <button class="chip" onclick={() => run(t(example))} disabled={busy}>{t(example)}</button>
        {/each}
      </div>
    {/if}
    {#each turns as turn (turn.id)}
      <p class="asked" data-turn={turn.id}>{turn.question}</p>
      {#if turn.error}
        <p class="notice" role="alert">{tb(turn.error)}</p>
      {:else if turn.answer}
        {@const answer = turn.answer}
        <section class="answer" aria-live="polite">
          <p class="muted small">{answer.engine === "local" ? t("moteur local") : answer.engine}</p>
          {#if answer.note}<p class="danger-text small">{tb(answer.note)}</p>{/if}
          <p class="reply">{answer.engine === "local" ? tb(answer.text) : answer.text}</p>
          {#if answer.findings.length > 0}
            <ul class="findings">
              {#each answer.findings as f (f.path)}
                <li>
                  <div class="what">
                    <span class="strong">{f.name}</span>
                    <span class="mono muted">{#if f.path.startsWith("/")}<PathLink path={f.path} />{:else}{f.path}{/if}</span>
                    <span class="small">{tb(f.detail)} <span class="pill">{t(SOURCES[f.source] ?? f.source)}</span></span>
                  </div>
                  {#if !f.detail.includes("à la corbeille") && f.path.startsWith("/")}
                    <button class="ghost" onclick={() => show(f.path)}>{t("Montrer")}</button>
                  {/if}
                </li>
              {/each}
            </ul>
          {/if}
        </section>
      {:else}
        <p class="muted small" role="status">{t("Je cherche…")}</p>
      {/if}
    {/each}
  </div>

  <div class="composer">
    <div class="row">
      <input
        class="path"
        type="search"
        bind:this={field}
        placeholder={t("Pose ta question")}
        bind:value={question}
        onkeydown={(e) => e.key === "Enter" && run()}
        aria-label={t("Question à l'assistant")}
      />
      <button class="primary" onclick={() => run()} disabled={busy || question.trim() === ""}>
        {busy ? t("Je cherche…") : t("Demander")}
      </button>
    </div>
    <p class="muted small">
      {root.trim() ? t("Cherche dans {d}, puis dans l'historique.", { d: tilde(root.trim()) }) : t("Cherche dans tes dossiers habituels et dans l'historique.")}
      {#if turns.length > 0}<button class="link" onclick={() => (turns = [])}>{t("Effacer la conversation")}</button>{/if}
    </p>
    <p class="muted small">
      {#if claudeReady}
        {t("Moteur :")} <strong>Claude ({settings?.model})</strong> {t("- ta question et des chemins de fichiers sont envoyés à Anthropic, jamais leur contenu. Il ne peut rien déplacer ni supprimer.")}
      {:else}
        {t("Moteur :")} <strong>{t("local")}</strong> {t("- rien ne sort de ton ordinateur. Branche Claude avec ta propre clé pour des questions plus libres.")}
      {/if}
      <button class="link" onclick={() => (showSettings = !showSettings)} aria-expanded={showSettings}>
        {showSettings ? t("Fermer les réglages") : t("Réglages de l'IA")}
      </button>
    </p>

    {#if showSettings && settings}
      <section class="settings" aria-label={t("Réglages de l'assistant")}>
        <h3>{t("Brancher Claude (facultatif)")}</h3>
        <p class="muted small">
          {t("Chaque personne qui installe Organizer utilise sa propre clé, créée sur console.anthropic.com. Elle reste sur cet ordinateur, rangée dans : {l}.", { l: tb(settings.key_location) })}
          {#if settings.key_hint}{t("Clé actuelle : {k}", { k: settings.key_hint })}{settings.key_from_env ? ` (${t("lue dans ANTHROPIC_API_KEY")})` : ""}{/if}
        </p>
        <div class="row">
          <input class="path" type="password" autocomplete="off" placeholder="sk-ant-…" bind:value={key} aria-label={t("Clé d'API Anthropic")} />
          <label class="check">{t("Modèle")}
            <select bind:value={model}>{#each settings.models as m (m)}<option value={m}>{m}</option>{/each}</select>
          </label>
        </div>
        <label class="check consent">
          <input type="checkbox" bind:checked={consent} />
          {t("J'accepte que ma question et les chemins des fichiers trouvés soient envoyés à Anthropic pour répondre (jamais leur contenu).")}
        </label>
        <div class="row">
          <button class="primary" onclick={save}>{t("Enregistrer")}</button>
          {#if settings.key_hint && !settings.key_from_env}<button class="ghost" onclick={forget}>{t("Oublier la clé")}</button>{/if}
          {#if saved}<span class="muted small" role="status">{saved}</span>{/if}
        </div>
      </section>
    {/if}
    {#if error}<p class="notice" role="alert">{tb(error)}</p>{/if}
  </div>
</div>

<style>
  /* Conversation dans le panneau : le fil défile, la zone de saisie reste en bas. */
  .assistant {
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto;
    height: 100%;
    min-height: 0;
  }
  .thread {
    position: relative;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    padding: 1rem 1.1rem;
  }
  .intro {
    margin: 0;
    color: var(--color-ink-2);
  }
  .examples {
    display: flex;
    gap: 0.4rem;
    flex-wrap: wrap;
  }
  .chip {
    background: var(--color-paper-2);
    border: 1px solid var(--color-rule);
    color: var(--color-ink-2);
    border-radius: 999px;
    padding: 0.3rem 0.75rem;
    font: inherit;
    font-size: 0.8125rem;
    text-align: left;
    white-space: normal;
    cursor: pointer;
  }
  .chip:hover {
    border-color: var(--color-accent);
  }
  .asked {
    align-self: flex-end;
    max-width: 85%;
    margin: 0.4rem 0 0;
    padding: 0.5rem 0.75rem;
    border-radius: var(--radius);
    background: var(--color-accent);
    color: var(--color-accent-ink);
    overflow-wrap: anywhere;
  }
  .answer {
    display: grid;
    gap: 0.4rem;
  }
  .answer p {
    margin: 0;
  }
  .reply {
    color: var(--color-ink);
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .findings {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.4rem;
  }
  .findings li {
    display: flex;
    gap: 0.6rem;
    align-items: center;
    padding: 0.55rem 0.65rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
  }
  .what {
    display: grid;
    gap: 0.15rem;
    min-width: 0;
    flex: 1;
    overflow-wrap: anywhere;
  }
  .composer {
    display: grid;
    gap: 0.4rem;
    padding: 0.75rem 1.1rem 1rem;
    border-top: 1px solid var(--color-rule);
    background: var(--color-paper);
  }
  .composer p {
    margin: 0;
  }
  .row {
    display: flex;
    gap: 0.5rem;
    flex-wrap: wrap;
    align-items: center;
  }
  .path {
    flex: 1 1 12rem;
    min-width: 0;
    padding: 0.55rem 0.7rem;
    border: 1px solid var(--color-rule-2);
    border-radius: var(--radius);
    background: var(--color-paper-2);
    color: var(--color-ink);
    font: inherit;
  }
  button {
    font: inherit;
    font-size: 0.875rem;
    border-radius: var(--radius);
    padding: 0.5rem 0.85rem;
    cursor: pointer;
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
  .link {
    background: none;
    border: none;
    color: var(--color-accent);
    padding: 0 0 0 0.3rem;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
  .settings {
    display: grid;
    gap: 0.6rem;
    padding: 0.85rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
  }
  .settings p,
  .settings h3 {
    margin: 0;
  }
  .settings h3 {
    font-family: var(--font-display);
    font-weight: 500;
    font-size: 0.9375rem;
    color: var(--color-ink);
  }
  .check {
    display: inline-flex;
    gap: 0.4rem;
    align-items: center;
    font-size: 0.8125rem;
  }
  .consent {
    align-items: flex-start;
  }
  select {
    font: inherit;
    padding: 0.3rem;
    border-radius: var(--radius);
    border: 1px solid var(--color-rule-2);
    background: var(--color-paper-2);
    color: var(--color-ink);
  }
  .pill {
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    border: 1px solid var(--color-rule-2);
    border-radius: 999px;
    padding: 0.05rem 0.45rem;
    margin-left: 0.3rem;
  }
  .notice {
    margin: 0;
    padding: 0.6rem 0.8rem;
    border: 1px solid var(--color-danger);
    color: var(--color-danger);
    border-radius: var(--radius);
  }
  .mono {
    font-family: var(--font-mono);
    font-size: 0.75rem;
  }
  .strong {
    color: var(--color-ink);
    font-weight: 500;
  }
  .small {
    font-size: 0.8125rem;
  }
  .muted {
    color: var(--color-muted);
  }
  .danger-text {
    color: var(--color-danger);
  }
</style>
