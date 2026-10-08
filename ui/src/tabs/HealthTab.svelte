<script lang="ts">
  import { health, type Health } from "../lib/api";
  import { formatSize } from "../lib/format";

  let data = $state<Health | null>(null);
  let error = $state("");
  let busy = $state(false);
  let threshold = $state(90);

  async function measure() {
    error = "";
    busy = true;
    const r = await health();
    busy = false;
    if (r.ok) data = r.value;
    else error = r.error;
  }

  const hot = $derived(data ? data.sensors.filter(([, c]) => c >= threshold) : []);
  const pct = (part: number, whole: number) => (whole > 0 ? Math.round((part / whole) * 100) : 0);
</script>

<div class="tab">
  <div class="row">
    <button class="primary" onclick={measure} disabled={busy}>{busy ? "Mesure…" : "Mesurer maintenant"}</button>
    <label class="check">Alerte au-delà de
      <select bind:value={threshold}>{#each [70, 80, 90, 95] as t (t)}<option value={t}>{t} °C</option>{/each}</select>
    </label>
  </div>
  <p class="muted small">Lecture seule : rien n'est écrit dans le matériel. Pilotage des ventilateurs : non proposé dans cette version.</p>
  {#if error}<p class="notice danger" role="alert">{error}</p>{/if}
  {#if data}
    {#if hot.length > 0}
      <p class="notice danger" role="alert">
        {hot.length} capteur{hot.length > 1 ? "s" : ""} au-dessus de {threshold} °C. Applications les plus gourmandes :
        {data.top_processes.map(([n, c]) => `${n} (${c.toFixed(0)} %)`).join(", ")}
      </p>
    {/if}
    <h3>Charge</h3>
    <ul class="bars">
      <li><span>Processeur</span><span class="bar"><span style:width="{Math.min(100, data.cpu_percent)}%"></span></span><span class="mono small">{data.cpu_percent.toFixed(0)} %</span></li>
      <li><span>Mémoire</span><span class="bar"><span style:width="{pct(data.memory_used, data.memory_total)}%"></span></span><span class="mono small">{pct(data.memory_used, data.memory_total)} %</span></li>
    </ul>
    {#if data.batteries.length > 0}
      <h3>Batterie</h3>
      {#each data.batteries as [charge, healthPct, cycles], i (i)}
        <p class="mono">charge {charge.toFixed(0)} % · santé {healthPct.toFixed(0)} % de la capacité d'origine · {cycles ?? "—"} cycles</p>
      {/each}
    {/if}
    <h3>Températures ({data.sensors.length} capteurs)</h3>
    {#if data.sensors.length === 0}<p class="empty">Ce système n'expose aucun capteur de température.</p>{/if}
    <ul class="bars">
      {#each data.sensors.slice(0, 12) as [label, celsius] (label)}
        <li><span class="mono">{label}</span><span class="bar"><span style:width="{Math.min(100, celsius)}%"></span></span><span class="mono small">{celsius.toFixed(1)} °C</span></li>
      {/each}
    </ul>
    <h3>Disques</h3>
    <ul class="bars">
      {#each data.disks as [name, free, total] (name + total)}
        <li><span class="mono">{name}</span><span class="bar"><span style:width="{pct(total - free, total)}%"></span></span><span class="mono small">{formatSize(free)} libres</span></li>
      {/each}
    </ul>
  {/if}
</div>
