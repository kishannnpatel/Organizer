<script lang="ts">
  import { exampleRemove, learningGet, ruleAdd, ruleRemove, type Learning } from "../lib/api";
  import { plural } from "../lib/format";

  let learning = $state<Learning | null>(null);
  let error = $state("");
  let word = $state("");
  let extension = $state("");
  let folder = $state("");

  async function load() {
    const r = await learningGet();
    if (r.ok) learning = r.value;
    else error = r.error;
  }
  load();

  async function update(promise: ReturnType<typeof learningGet>) {
    error = "";
    const r = await promise;
    if (r.ok) learning = r.value;
    else error = r.error;
  }

  async function add() {
    await update(ruleAdd(word, extension, folder));
    if (!error) {
      word = "";
      extension = "";
      folder = "";
    }
  }
</script>

<div class="tab">
  <h3>Mes règles</h3>
  <p class="muted small">Elles passent avant tout le reste. Teste-les avec « Aperçu du rangement » : rien ne bouge sans validation.</p>
  <div class="row">
    <input class="path" placeholder="si le nom contient… (ex. cours)" bind:value={word} aria-label="Mot du nom" />
    <input class="path" placeholder="et l'extension est… (ex. pdf)" bind:value={extension} aria-label="Extension" />
    <input class="path" placeholder="alors ranger dans… (ex. Cours IUT)" bind:value={folder} aria-label="Dossier" />
    <button class="primary" onclick={add} disabled={folder.trim() === ""}>Ajouter la règle</button>
  </div>
  {#if error}<p class="notice danger" role="alert">{error}</p>{/if}
  {#if learning}
    {#if learning.rules.length === 0}<p class="empty">Aucune règle pour l'instant.</p>{/if}
    <ul class="cards">
      {#each learning.rules as [w, e, f], i (i)}
        <li class="card">
          <span class="mono">{w ? `nom contient « ${w} »` : ""}{w && e ? " et " : ""}{e ? `extension .${e}` : ""} → <span class="strong">{f}/</span></span>
          <button onclick={() => update(ruleRemove(i))}>Retirer</button>
        </li>
      {/each}
    </ul>
    <h3>Ce que j'ai appris de tes corrections ({plural(learning.examples.length, "exemple")})</h3>
    <p class="muted small">Quand tu corriges une destination, le fichier devient un exemple. Les fichiers qui lui ressemblent (mêmes mots dans le nom) iront au même endroit. Aucune IA, aucun réentraînement : tout reste ici, consultable et effaçable.</p>
    <ul class="cards">
      {#each learning.examples as [name, f], i (name)}
        <li class="card">
          <span class="mono">{name} → <span class="strong">{f}/</span></span>
          <button onclick={() => update(exampleRemove(i))}>Oublier</button>
        </li>
      {/each}
    </ul>
  {/if}
</div>
