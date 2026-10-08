<script lang="ts">
  import { fetchAppInfo } from "./lib/api";

  const info = fetchAppInfo();
</script>

<main>
  <header>
    <h1>Organizer</h1>
  </header>
  <p class="status" role="status">
    {#await info}
      Connexion au cœur…
    {:then result}
      {#if result.ok}
        Cœur {result.value.core_name} {result.value.core_version} — aucun module actif pour l'instant.
      {:else}
        <span class="error">Le cœur ne répond pas : {result.error}</span>
      {/if}
    {/await}
  </p>
</main>

<style>
  main {
    padding: 1.5rem 1rem;
    max-width: 72rem;
    margin: 0 auto;
  }
  header {
    border-bottom: 1px solid var(--color-rule);
    padding-bottom: 0.75rem;
  }
  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-weight: 500;
    font-size: 1.25rem;
    letter-spacing: var(--tracking-tight);
    color: var(--color-ink);
  }
  .status {
    font-family: var(--font-mono);
    font-size: 0.8125rem;
    color: var(--color-muted);
    overflow-wrap: anywhere;
  }
  .error {
    color: var(--color-danger);
  }
</style>
