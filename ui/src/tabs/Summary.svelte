<script lang="ts">
  import { summary, type Month } from "../lib/api";

  let months = $state<Month[] | null>(null);
  let error = $state("");

  summary().then((r) => {
    if (r.ok) months = r.value;
    else error = r.error;
  });
</script>

<div class="tab">
  <p class="muted small">Chiffres calculés à partir du journal des actions, jamais estimés.</p>
  {#if error}<p class="notice danger" role="alert">{error}</p>{/if}
  {#if months}
    {#if months.length === 0}<p class="empty">Rien n'a encore été rangé.</p>{/if}
    <ul class="cards">
      {#each months as m (m.month)}
        <li class="card">
          <span class="mono strong">{m.month}</span>
          <span class="small">{m.moved} rangés · {m.archived} archivés · {m.trashed} mis à la corbeille · {m.undone} annulés</span>
        </li>
      {/each}
    </ul>
  {/if}
</div>
