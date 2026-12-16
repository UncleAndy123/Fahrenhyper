<script lang="ts">
  import { api, TABLE_NAMES, type Txn } from "../lib/api";
  import { app, attempt, loadCounts, profileName, run, toast } from "../lib/store.svelte";
  import { label } from "../lib/accounts";
  import { money, shortDate } from "../lib/format";
  import TxnDetail from "./TxnDetail.svelte";

  let ready: Txn[] = $state([]);
  let posted: Txn[] = $state([]);
  let detail: Txn | null = $state(null);

  const totalOut = $derived(ready.filter((t) => t.amount < 0).reduce((s, t) => s + t.amount, 0));
  const totalIn = $derived(ready.filter((t) => t.amount > 0).reduce((s, t) => s + t.amount, 0));

  async function load() {
    [ready, posted] = await Promise.all([api.listTxns("approved"), api.listTxns("posted")]);
    if (detail) detail = ready.find((t) => t.id === detail!.id) ?? null;
    await loadCounts();
  }
  $effect(() => {
    load();
  });

  async function post() {
    const r = await run(`Posting ${ready.length} to Fahrenheit…`, () => api.postReady());
    if (r) {
      toast(r.failed ? `Posted ${r.posted}; ${r.failed} need attention (see below).` : `Posted ${r.posted} to Fahrenheit.`, r.failed ? "bad" : "good");
      await load();
    }
  }

  async function sendBack(ids: number[]) {
    if (await attempt("Updating…", () => api.setStatus(ids, "pending"))) await load();
  }

  const accountsOf = (t: Txn) => t.splits.map((s) => label(app.byId[s.account_id ?? -1])).join(", ");
</script>

<div class="layout">
  <section class="view">
    <div class="view-head">
      <h1>Ready to post</h1>
      <span class="pill">{ready.length}</span>
      <span class="spacer"></span>
      {#if ready.length}
        <span class="muted">Out {money(totalOut)} · In {money(totalIn)}</span>
        <button class="primary big" onclick={post}>Post {ready.length} to Fahrenheit</button>
      {/if}
    </div>
    <p class="muted intro">
      Approved lines wait here until you post them. Posting checks that the open books are <b>{app.settings.company || "(set in Settings)"}</b>, skips anything that looks
      already entered, and reads every saved record back to confirm the amount.
    </p>

    {#if ready.length}
      <div class="card">
        <table class="grid">
          <thead><tr><th>Date</th><th>Payee</th><th>Account</th><th>Posts as</th><th class="num">Amount</th><th></th></tr></thead>
          <tbody>
            {#each ready as t (t.id)}
              <tr class:err={t.error}>
                <td class="nowrap">{shortDate(t.date)}</td>
                <td>{t.payee}<div class="faint small">{profileName(t.profile_id)}</div></td>
                <td>{accountsOf(t)}</td>
                <td>{({ expense: "Check", income: "Received check", transfer: "Transfer", journal: "Journal entry" } as Record<string, string>)[t.kind]}</td>
                <td class="num" class:pos={t.amount > 0}>{money(t.amount)}</td>
                <td class="actions">
                  <button class="ghost" title="Edit" onclick={() => (detail = t)}>✎</button>
                  <button class="ghost" title="Send back to the inbox" onclick={() => sendBack([t.id])}>↩</button>
                </td>
              </tr>
              {#if t.error}
                <tr class="errrow"><td></td><td colspan="5"><span class="pill bad wrap">{t.error}</span></td></tr>
              {/if}
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <div class="empty card">Nothing approved yet. Approve lines in the Inbox and they collect here.</div>
    {/if}

    <h2>Recently posted</h2>
    {#if posted.length}
      <div class="card">
        <table class="grid">
          <thead><tr><th>Date</th><th>Payee</th><th>Account</th><th>Fahrenheit record</th><th class="num">Amount</th><th>Posted</th></tr></thead>
          <tbody>
            {#each posted.slice(0, 200) as t (t.id)}
              <tr>
                <td class="nowrap">{shortDate(t.date)}</td>
                <td>{t.payee}</td>
                <td>{accountsOf(t)}</td>
                <td>{TABLE_NAMES[t.posted_table ?? 0] ?? "Record"} #{t.posted_id}</td>
                <td class="num" class:pos={t.amount > 0}>{money(t.amount)}</td>
                <td class="faint nowrap">{t.posted_at}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {:else}
      <p class="faint">Nothing posted yet.</p>
    {/if}
  </section>
  {#if detail}
    {#key detail.id}<TxnDetail txn={detail} onclose={() => (detail = null)} onsaved={load} />{/key}
  {/if}
</div>

<style>
  .layout {
    display: flex;
    height: 100%;
  }
  .layout > .view {
    flex: 1;
    min-width: 0;
    overflow: auto;
  }
  .layout > :global(.drawer) {
    margin: 20px 20px 20px 0;
  }
  .intro {
    margin: 0;
    max-width: 760px;
  }
  .big {
    padding: 8px 18px;
    font-weight: 600;
  }
  .nowrap {
    white-space: nowrap;
  }
  .small {
    font-size: 11px;
  }
  .actions {
    text-align: right;
    white-space: nowrap;
  }
  tr.err td {
    border-bottom: none;
  }
  .errrow td {
    padding-top: 0;
  }
  .wrap {
    white-space: normal;
    border-radius: 6px;
    padding: 4px 8px;
  }
  h2 {
    margin-top: 8px;
  }
</style>
