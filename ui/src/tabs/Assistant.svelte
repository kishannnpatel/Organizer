<script lang="ts">
  import PathLink from "../lib/PathLink.svelte";
  /* Assistant : on lui demande où est un fichier, ou quel fichier contient un texte.
     Il ne fait que chercher et lire ; Claude n'est appelé qu'avec la clé et l'accord de l'utilisateur. */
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
  ];
  const SOURCES: Record<string, string> = {
    folder: "dossier choisi",
    content: "contenu",
    history: "historique",
    left_in_place: "laissé en place",
    spotlight: "Spotlight",
  };

  let question = $state("");
  let answer = $state<Answer | null>(null);
  let asked = $state("");
  let error = $state("");
  let busy = $state(false);
  let settings = $state<AssistantSettings | null>(null);
  let showSettings = $state(false);
  let key = $state("");
  let model = $state("");
  let consent = $state(false);
  let saved = $state("");

  assistantSettings().then((r) => {
    if (r.ok) load(r.value);
  });

  function load(value: AssistantSettings) {
    settings = value;
    model = value.model;
    consent = value.consent;
  }

  const claudeReady = $derived(!!settings?.key_hint && !!settings?.consent);

  async function run(text = question) {
    if (!text.trim() || busy) return;
    question = text;
    error = "";
    busy = true;
    const r = await ask(root, text);
    busy = false;
    if (r.ok) {
      answer = r.value;
      asked = text;
    } else error = r.error;
  }

  async function save() {
    error = "";
    saved = "";
    const r = await assistantConfigure(model, consent, key);
    if (r.ok) {
      load(r.value);
      key = "";
      saved = "Réglages enregistrés.";
    } else error = r.error;
  }

  async function forget() {
    const r = await assistantForgetKey();
    if (r.ok) {
      load(r.value);
      saved = "Clé oubliée.";
    } else error = r.error;
  }

  async function show(path: string) {
    const r = await reveal(path);
    if (!r.ok) error = r.error;
  }
</script>

<div class="tab">
  <div class="row">
    <input
      class="path"
      type="search"
      placeholder="Où est… ? Quel fichier contient « … » ?"
      bind:value={question}
      onkeydown={(e) => e.key === "Enter" && run()}
      aria-label="Question à l'assistant"
    />
    <button class="primary" onclick={() => run()} disabled={busy || question.trim() === ""}>
      {busy ? "Je cherche…" : "Demander"}
    </button>
  </div>
  <div class="examples" aria-label="Exemples de questions">
    {#each EXAMPLES as example (example)}
      <button class="chip" onclick={() => run(example)} disabled={busy}>{example}</button>
    {/each}
  </div>
  <p class="muted small">
    {#if claudeReady}
      Moteur : <strong>Claude ({settings?.model})</strong> — ta question, des chemins et de courts extraits sont envoyés à Anthropic. Il ne peut rien déplacer ni supprimer.
    {:else}
      Moteur : <strong>local</strong> — rien ne sort de ton ordinateur. Branche Claude avec ta propre clé pour des questions plus libres.
    {/if}
    <button class="link" onclick={() => (showSettings = !showSettings)} aria-expanded={showSettings}>
      {showSettings ? "Fermer les réglages" : "Réglages de l'IA"}
    </button>
  </p>

  {#if showSettings && settings}
    <section class="settings" aria-label="Réglages de l'assistant">
      <h3>Brancher Claude (facultatif)</h3>
      <p class="muted small">
        Chaque personne qui installe Organizer utilise sa propre clé, créée sur console.anthropic.com. Elle reste sur cet ordinateur,
        dans un fichier lisible par toi seul{settings.key_hint ? ` (clé actuelle : ${settings.key_hint}${settings.key_from_env ? ", lue dans ANTHROPIC_API_KEY" : ""})` : ""}.
      </p>
      <div class="row">
        <input class="path" type="password" autocomplete="off" placeholder="sk-ant-…" bind:value={key} aria-label="Clé d'API Anthropic" />
        <label class="check">Modèle
          <select bind:value={model}>{#each settings.models as m (m)}<option value={m}>{m}</option>{/each}</select>
        </label>
      </div>
      <label class="check consent">
        <input type="checkbox" bind:checked={consent} />
        J'accepte que ma question, les chemins des fichiers trouvés et de courts extraits soient envoyés à Anthropic pour répondre.
      </label>
      <div class="row">
        <button class="primary" onclick={save}>Enregistrer</button>
        {#if settings.key_hint && !settings.key_from_env}<button class="ghost" onclick={forget}>Oublier la clé</button>{/if}
        {#if saved}<span class="muted small" role="status">{saved}</span>{/if}
      </div>
    </section>
  {/if}

  {#if error}<p class="notice" role="alert">{error}</p>{/if}

  {#if answer}
    <section class="answer" aria-live="polite">
      <p class="muted small">« {asked} » · {answer.engine === "local" ? "moteur local" : answer.engine}</p>
      {#if answer.note}<p class="danger-text small">{answer.note}</p>{/if}
      <p class="reply">{answer.text}</p>
      {#if answer.findings.length > 0}
        <ul class="cards">
          {#each answer.findings as f (f.path)}
            <li class="card">
              <div class="what">
                <span class="strong">{f.name}</span>
                <span class="mono muted"><PathLink path={f.path} /></span>
                <span class="small">{f.detail} <span class="pill">{SOURCES[f.source] ?? f.source}</span></span>
              </div>
              {#if !f.detail.includes("à la corbeille")}
                <button class="ghost" onclick={() => show(f.path)}>Montrer</button>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    </section>
  {/if}
</div>

<style>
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
    font-size: 0.8125rem;
  }
  .link {
    background: none;
    border: none;
    color: var(--color-accent);
    padding: 0 0 0 0.4rem;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
  .settings {
    display: grid;
    gap: 0.6rem;
    padding: 1rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
  }
  .settings p,
  .settings h3 {
    margin: 0;
  }
  .consent {
    gap: 0.5rem;
    align-items: flex-start;
  }
  .answer {
    display: grid;
    gap: 0.5rem;
  }
  .answer p {
    margin: 0;
  }
  .reply {
    font-size: 1.0625rem;
    color: var(--color-ink);
    line-height: 1.5;
  }
  .what {
    display: grid;
    gap: 0.15rem;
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
    padding: 0.05rem 0.45rem;
    margin-left: 0.3rem;
  }
  .notice {
    border-color: var(--color-danger);
  }
</style>
