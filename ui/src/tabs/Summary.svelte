<script lang="ts">
  import { t, tb } from "../lib/i18n.svelte";
  import { summary, type Month } from "../lib/api";

  let months = $state<Month[] | null>(null);
  let error = $state("");

  summary().then((r) => {
    if (r.ok) months = r.value;
    else error = r.error;
  });
</script>

<div class="tab">
  <p class="muted small">{t("Chiffres calculés à partir du journal des actions, jamais estimés.")}</p>
  {#if error}<p class="notice danger" role="alert">{tb(error)}</p>{/if}
  {#if months}
    {#if months.length === 0}<p class="empty">{t("Rien n'a encore été rangé.")}</p>{/if}
    <ul class="cards">
      {#each months as m (m.month)}
        <li class="card">
          <span class="mono strong">{m.month}</span>
          <span class="small">{t("{a} rangés · {b} archivés · {c} mis à la corbeille · {d} annulés", { a: m.moved, b: m.archived, c: m.trashed, d: m.undone })}</span>
        </li>
      {/each}
    </ul>
  {/if}
</div>
