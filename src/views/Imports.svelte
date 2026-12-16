<script lang="ts">
  import { api, type Coverage, type ImportRow } from "../lib/api";
  import { attempt, loadCounts, toast } from "../lib/store.svelte";
  import { money, shortDate, today } from "../lib/format";

  let cov: Coverage[] = $state([]);
  let imports: ImportRow[] = $state([]);

  async function load() {
    [cov, imports] = await Promise.all([api.coverage(), api.listImports()]);
  }
  $effect(() => {
    load();
  });

  // Timeline spans the earliest covered date to today.
  const span = $derived.by(() => {
    const starts = cov.flatMap((c) => c.ranges.map((r) => r[0]));
    const from = starts.length ? starts.sort()[0] : today();
    const a = new Date(from + "T00:00").getTime();
    const b = new Date(today() + "T00:00").getTime();
    return { a, len: Math.max(b - a, 86400000) };
  });
  const pos = (d: string) => ((new Date(d + "T00:00").getTime() - span.a) / span.len) * 100;

  function daysSince(d: string | null) {
    if (!d) return null;
    return Math.round((new Date(today() + "T00:00").getTime() - new Date(d + "T00:00").getTime()) / 86400000);
  }

  async function undo(r: ImportRow) {
    let n = 0;
    if (await attempt("Removing…", async () => (n = await api.undoImport(r.id)))) {
      toast(`Removed ${n} unposted line(s) from ${r.file_name}.`, "good");
      await load();
      await loadCounts();
    }
  }
</script>

<section class="view">
  <div class="view-head"><h1>Imports & coverage</h1></div>

  {#if !cov.length}
    <div class="empty card">No bank accounts yet. Import a CSV from the Inbox to start.</div>
  {/if}

  {#each cov as c (c.profile_id)}
    {@const stale = daysSince(c.last_date)}
    <div class="card acct">
      <div class="row head">
        <h2>{c.profile}</h2>
        {#if c.latest_balance}<span class="muted">Bank balance {money(c.latest_balance[1])} on {shortDate(c.latest_balance[0])}</span>{/if}
        <span class="spacer"></span>
        {#if c.last_date}
          <span class="pill {stale != null && stale > 14 ? 'warn' : 'good'}">Imported through {shortDate(c.last_date)}{stale ? ` · ${stale} days ago` : " · today"}</span>
        {/if}
      </div>
      <div class="timeline" aria-label="Imported date ranges">
        {#each c.ranges as [a, b]}
          <div class="range" style:left="{pos(a)}%" style:width="{Math.max(pos(b) - pos(a), 0.6)}%" title="{shortDate(a)} – {shortDate(b)}"></div>
        {/each}
      </div>
      <div class="row faint small">
        <span>{c.ranges.length ? shortDate(c.ranges[0][0]) : ""}</span><span class="spacer"></span><span>Today</span>
      </div>
      <div class="small">
        {#if c.ranges.length > 1}
          <p class="pill warn wrap">Gap in imported dates: {c.ranges.slice(0, -1).map((r, i) => `${shortDate(r[1])} → ${shortDate(c.ranges[i + 1][0])}`).join(", ")}</p>
        {/if}
        {#each c.gaps as g}
          <p class="pill bad wrap">Balance check: between {shortDate(g.from)} and {shortDate(g.to)} the bank balance changed {money(g.bank_change)}, imported lines differ by {money(g.mismatch)}.</p>
        {:else}
          {#if c.ranges.length}<p class="pill good">Balances reconcile with imported lines</p>{/if}
        {/each}
        {#if c.suggest_from}<p class="muted">Next download: start at <b>{shortDate(c.suggest_from)}</b> (overlap is fine; duplicates are skipped).</p>{/if}
      </div>
    </div>
  {/each}

  {#if imports.length}
    <h2>Import history</h2>
    <div class="card">
      <table class="grid">
        <thead><tr><th>Imported</th><th>Account</th><th>File</th><th>Dates</th><th class="num">New</th><th class="num">Skipped</th><th class="num">Waiting</th><th></th></tr></thead>
        <tbody>
          {#each imports as r (r.id)}
            <tr>
              <td class="faint">{r.imported_at}</td>
              <td>{r.profile}</td>
              <td>{r.file_name}</td>
              <td>{r.date_from ? `${shortDate(r.date_from)} – ${shortDate(r.date_to!)}` : "—"}</td>
              <td class="num">{r.rows_new}</td>
              <td class="num">{r.rows_dup}</td>
              <td class="num">{r.pending}</td>
              <td class="num"><button class="ghost danger" title="Remove this import's unposted lines" onclick={() => undo(r)}>Undo</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</section>

<style>
  .acct {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .head {
    flex-wrap: wrap;
  }
  .timeline {
    position: relative;
    height: 14px;
    background: var(--surface-2);
    border-radius: 7px;
    overflow: hidden;
  }
  .range {
    position: absolute;
    top: 0;
    bottom: 0;
    background: var(--series-1);
    border-radius: 7px;
  }
  .small {
    font-size: 12px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    align-items: flex-start;
  }
  .small p {
    margin: 0;
  }
  .wrap {
    white-space: normal;
    border-radius: 6px;
    padding: 4px 8px;
  }
</style>
