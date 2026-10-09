<script lang="ts">
  import { t, tb } from "../lib/i18n.svelte";
  /* Ventilateur : automatique (le Mac décide) ou manuel (tu fixes la vitesse).
     Le mode manuel passe par un helper root : mot de passe administrateur demandé par macOS. */
  import { listen } from "@tauri-apps/api/event";
  import { onDestroy } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { fansAuto, fansRead, fansSet, type Fans } from "../lib/api";

  let data = $state<Fans | null>(null);
  let error = $state("");
  let info = $state("");
  let busy = $state(false);
  let mode = $state<"auto" | "manuel">("auto");
  const wanted = new SvelteMap<number, number>();
  let wasManual = false;

  async function refresh() {
    if (busy) return;
    const r = await fansRead();
    if (r.ok) {
      data = r.value;
      // Manuel perdu (helper arrêté, garde-fou déclenché) : l'affichage revient en automatique.
      // Le helper peut rester connecté en automatique : c'est l'état des ventilateurs qui compte.
      if (r.value.session && r.value.manual) {
        mode = "manuel";
        wasManual = true;
      } else if (wasManual) {
        wasManual = false;
        mode = "auto";
      }
      for (const fan of r.value.fans) {
        if (!wanted.has(fan.id)) wanted.set(fan.id, Math.round(fan.target ?? fan.actual));
      }
    } else error = r.error;
  }
  refresh();
  const timer = setInterval(refresh, 2000);
  const unlisten = listen<string>("ventilateur", (event) => {
    info = event.payload;
    mode = "auto";
    refresh();
  });
  onDestroy(() => {
    clearInterval(timer);
    unlisten.then((stop) => stop()).catch(() => undefined);
  });

  async function applyManual() {
    if (!data) return;
    error = "";
    info = "";
    busy = true;
    for (const fan of data.fans) {
      const r = await fansSet(fan.id, wanted.get(fan.id) ?? fan.min);
      if (!r.ok) {
        error = r.error;
        busy = false;
        mode = "auto";
        return refresh();
      }
      data = r.value;
    }
    busy = false;
    info = t("Vitesse appliquée. Le Mac reprend la main dès que tu quittes l'application.");
  }

  async function backToAuto() {
    error = "";
    busy = true;
    const r = await fansAuto();
    busy = false;
    mode = "auto";
    if (r.ok) {
      data = r.value;
      info = t("Mode automatique : le Mac gère le ventilateur.");
    } else error = r.error;
  }

  function choose(next: "auto" | "manuel") {
    mode = next;
    if (next === "auto" && data?.session) backToAuto();
  }

  const pct = (rpm: number, min: number, max: number) =>
    max > min ? Math.max(0, Math.min(100, ((rpm - min) / (max - min)) * 100)) : 0;
</script>

<div class="tab">
  {#if error}<p class="notice" role="alert">{tb(error)}</p>{/if}
  {#if info}<p class="muted small" role="status">{tb(info)}</p>{/if}
  {#if !data}
    <p class="muted">{t("Lecture des ventilateurs…")}</p>
  {:else if data.fans.length === 0}
    <p class="empty">{tb(data.reason) || t("Ce Mac n'a pas de ventilateur.")} {t("Les températures sont dans la partie Santé.")}</p>
  {:else}
    <fieldset class="modes" disabled={busy || !data.controllable}>
      <legend class="muted small">{t("Mode")}</legend>
      <label class="check"><input type="radio" name="mode" checked={mode === "auto"} onchange={() => choose("auto")} /> {t("Automatique")} <span class="muted small">{t("(le Mac décide)")}</span></label>
      <label class="check"><input type="radio" name="mode" checked={mode === "manuel"} onchange={() => choose("manuel")} /> {t("Manuel")} <span class="muted small">{t("(tu fixes la vitesse)")}</span></label>
    </fieldset>
    <p class="muted small">{tb(data.reason)}</p>

    <ul class="fans">
      {#each data.fans as fan (fan.id)}
        <li class="fan">
          <div class="head">
            <span class="strong">{t("Ventilateur {n}", { n: fan.id + 1 })}</span>
            <span class="pill">{fan.manual ? t("manuel") : t("automatique")}</span>
          </div>
          <p class="speed"><span class="big">{Math.round(fan.actual)}</span> {t("tr/min")}</p>
          <span class="bar"><span style:width="{pct(fan.actual, fan.min, fan.max)}%"></span></span>
          <p class="muted small">{t("minimum {a} · maximum {b}", { a: Math.round(fan.min), b: Math.round(fan.max) })}{fan.target !== null ? t(" · consigne {c}", { c: Math.round(fan.target) }) : ""}</p>
          {#if mode === "manuel"}
            <label class="slider small">
              {t("Vitesse voulue :")} <strong>{wanted.get(fan.id) ?? Math.round(fan.min)} {t("tr/min")}</strong>
              <input
                type="range"
                min={Math.round(fan.min)}
                max={Math.round(fan.max)}
                step="100"
                value={wanted.get(fan.id) ?? Math.round(fan.min)}
                oninput={(e) => wanted.set(fan.id, Number(e.currentTarget.value))}
                aria-label={t("Vitesse du ventilateur {n}", { n: fan.id + 1 })}
              />
            </label>
          {/if}
        </li>
      {/each}
    </ul>

    {#if mode === "manuel"}
      <div class="row">
        <button class="primary" onclick={applyManual} disabled={busy || data.conflicts.length > 0}>
          {busy ? t("En attente du mot de passe…") : t("Appliquer cette vitesse")}
        </button>
        {#if data.session}<button class="ghost" onclick={backToAuto} disabled={busy}>{t("Rendre la main au Mac")}</button>{/if}
      </div>
      <p class="muted small">
        {t("Garde-fous : la vitesse reste entre le minimum et le maximum du constructeur ; retour automatique à la fermeture de l'app, si elle plante ou se fige, et au-delà de 95 °C.")}
      </p>
    {/if}
  {/if}
</div>

<style>
  .modes {
    display: flex;
    gap: 1.5rem;
    flex-wrap: wrap;
    border: none;
    margin: 0;
    padding: 0;
  }
  .modes legend {
    float: left;
    margin-right: 0.5rem;
  }
  .check {
    gap: 0.4rem;
  }
  .fans {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.75rem;
    grid-template-columns: repeat(auto-fit, minmax(16rem, 1fr));
  }
  .fan {
    display: grid;
    gap: 0.4rem;
    padding: 1rem;
    border: 1px solid var(--color-rule);
    border-radius: var(--radius);
    background: var(--color-paper-2);
  }
  .fan p {
    margin: 0;
  }
  .head {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  .speed {
    color: var(--color-ink-2);
  }
  .big {
    font-family: var(--font-display);
    font-size: 2rem;
    color: var(--color-ink);
    letter-spacing: var(--tracking-tight);
  }
  .bar {
    display: block;
    height: 0.5rem;
    background: var(--color-paper-3);
    border-radius: 999px;
    overflow: hidden;
  }
  .bar > span {
    display: block;
    height: 100%;
    background: var(--color-accent);
  }
  .slider {
    display: grid;
    gap: 0.3rem;
  }
  .slider input {
    accent-color: var(--color-accent);
    width: 100%;
  }
  .ghost {
    background: transparent;
    color: var(--color-ink);
    border: 1px solid var(--color-rule-2);
  }
  .pill {
    font-family: var(--font-mono);
    font-size: 0.6875rem;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    border: 1px solid var(--color-rule-2);
    border-radius: 999px;
    padding: 0.05rem 0.45rem;
    color: var(--color-muted);
  }
</style>
