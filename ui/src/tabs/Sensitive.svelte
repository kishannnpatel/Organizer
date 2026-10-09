<script lang="ts">
  import { t, tb } from "../lib/i18n.svelte";
  import PathLink from "../lib/PathLink.svelte";
  import { act, sensitive, type ActResult, type Item } from "../lib/api";
  import ActOutcome from "./ActOutcome.svelte";

  let { root }: { root: string } = $props();
  let found = $state<Item[] | null>(null);
  let error = $state("");
  let busy = $state(false);
  let result = $state<ActResult | null>(null);

  async function analyse() {
    error = "";
    result = null;
    busy = true;
    const r = await sensitive(root);
    busy = false;
    if (r.ok) found = r.value;
    else error = r.error;
  }

  async function protect() {
    if (!found) return;
    const actions = found.map((f) => ({
      kind: "move" as const,
      path: f.path,
      to: `Documents sensibles/${f.path.split("/").pop() ?? f.path}`,
    }));
    busy = true;
    const r = await act(root, actions, false);
    busy = false;
    if (r.ok) {
      result = r.value;
      found = null;
    } else error = r.error;
  }
</script>

<div class="tab">
  <button class="primary" onclick={analyse} disabled={busy || root.trim() === ""}>{t("Chercher les documents sensibles")}</button>
  <p class="muted small">{t("Détection 100 % locale : IBAN (clé de contrôle), cartes (Luhn), mots de passe et clés d'API. Rien ne quitte la machine.")}</p>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if found}
    {#if found.length === 0}<p class="empty">{t("Aucun document sensible qui traîne.")}</p>{:else}
      <ul class="cards">
        {#each found as f (f.path)}
          <li class="card"><span class="mono strong"><PathLink path={f.path} {root} /></span><span class="danger-text small">{tb(f.detail)}</span></li>
        {/each}
      </ul>
      <button class="primary" onclick={protect} disabled={busy}>{t("Ranger dans « Documents sensibles »")}</button>
    {/if}
  {/if}
  {#if result}<ActOutcome {result} />{/if}
</div>
