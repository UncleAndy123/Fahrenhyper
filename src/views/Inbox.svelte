<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import AccountPicker from "../lib/components/AccountPicker.svelte";
  import ImportDialog from "./ImportDialog.svelte";
  import TxnDetail from "./TxnDetail.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import { api, type ImportResult, type Kind, type Txn } from "../lib/api";
  import { app, attempt, loadCounts, profileName, toast } from "../lib/store.svelte";
  import { money, shortDate } from "../lib/format";

  let { show }: { show: "pending" | "ignored" } = $props();

  let txns: Txn[] = $state([]);
  let selected = $state(new Set<number>());
  let focus = $state(0);
  let detail: Txn | null = $state(null);
  let importPath: string | null = $state(null);
  let report: ImportResult | null = $state(null);
  let search = $state("");
  let profileFilter: number | null = $state(null);
  let threshold = $state(0.8);

  const visible = $derived(
    txns.filter(
      (t) =>
        (profileFilter == null || t.profile_id === profileFilter) &&
        (!search || `${t.payee} ${t.raw_desc} ${t.amount}`.toLowerCase().includes(search.toLowerCase())),
    ),
  );
  const confident = $derived(visible.filter((t) => t.confidence >= threshold && t.splits.every((s) => s.account_id != null)));

  async function load() {
    txns = await api.listTxns(show);
    selected = new Set([...selected].filter((id) => txns.some((t) => t.id === id)));
    focus = Math.min(focus, Math.max(visible.length - 1, 0));
    if (detail) detail = txns.find((t) => t.id === detail!.id) ?? null;
    await loadCounts();
  }

  $effect(() => {
    void show;
    load();
  });

  async function pickFile() {
    const p = await open({ multiple: false, directory: false, filters: [{ name: "Bank CSV", extensions: ["csv", "CSV"] }] });
    if (typeof p === "string") importPath = p;
  }

  function edit(t: Txn, patch: Partial<{ payee: string; kind: Kind; account: number | null }>) {
    const splits = patch.account !== undefined ? [{ account_id: patch.account, amount: Math.abs(t.amount), memo: "" }] : t.splits;
    return attempt("Saving…", () =>
      api.updateTxn({
        id: t.id,
        date: t.date,
        payee: patch.payee ?? t.payee,
        memo: t.memo,
        kind: patch.kind ?? t.kind,
        class_id: t.class_id,
        allow_dup: t.allow_dup,
        splits,
      }),
    ).then(load);
  }

  async function approve(ids: number[]) {
    const ready = ids.filter((id) => txns.find((t) => t.id === id)?.splits.every((s) => s.account_id != null));
    if (ready.length < ids.length) toast(`${ids.length - ready.length} line(s) skipped: choose an account first.`, "bad");
    if (!ready.length) return;
    let n = 0;
    if (await attempt("Approving…", async () => (n = await api.approve(ready)))) {
      toast(`Approved ${n}. Similar lines were re-guessed from your choices.`, "good");
      selected = new Set();
      await load();
    }
  }

  async function setStatus(ids: number[], status: "pending" | "ignored") {
    if (await attempt("Updating…", () => api.setStatus(ids, status))) {
      selected = new Set();
      await load();
    }
  }

  function toggle(id: number) {
    const s = new Set(selected);
    s.has(id) ? s.delete(id) : s.add(id);
    selected = s;
  }

  function key(e: KeyboardEvent) {
    const tag = (e.target as HTMLElement).tagName;
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA" || detail || importPath) return;
    const t = visible[focus];
    if (e.key === "ArrowDown" || e.key === "j") focus = Math.min(focus + 1, visible.length - 1);
    else if (e.key === "ArrowUp" || e.key === "k") focus = Math.max(focus - 1, 0);
    else if (e.key === " " && t) toggle(t.id);
    else if ((e.key === "Enter" || e.key === "a") && t && show === "pending") approve(selected.size ? [...selected] : [t.id]);
    else if (e.key === "x" && t) setStatus(selected.size ? [...selected] : [t.id], show === "pending" ? "ignored" : "pending");
    else if (e.key === "e" && t) detail = t;
    else return;
    e.preventDefault();
    document.getElementById(`row-${visible[focus]?.id}`)?.scrollIntoView({ block: "nearest" });
  }

  function confTone(c: number) {
    return c >= 0.8 ? "good" : c >= 0.5 ? "accent" : c > 0 ? "warn" : "";
  }
</script>

<svelte:window onkeydown={key} />

<div class="layout">
  <section class="view">
    <div class="view-head">
      <h1>{show === "pending" ? "Inbox" : "Ignored"}</h1>
      <span class="pill">{visible.length}</span>
      <span class="spacer"></span>
      <input class="search" placeholder="Search payee, text, amount" bind:value={search} />
      {#if app.profiles.length > 1}
        <select bind:value={profileFilter}>
          <option value={null}>All accounts</option>
          {#each app.profiles as p}<option value={p.id}>{p.name}</option>{/each}
        </select>
      {/if}
      {#if show === "pending"}<button class="primary" onclick={pickFile}>Import CSV…</button>{/if}
    </div>

    {#if show === "pending" && visible.length}
      <div class="bar row">
        {#if selected.size}
          <b>{selected.size} selected</b>
          <button class="primary" onclick={() => approve([...selected])}>Approve</button>
          <button onclick={() => setStatus([...selected], "ignored")}>Ignore</button>
          <button class="ghost" onclick={() => (selected = new Set())}>Clear</button>
        {:else}
          <span class="muted">{confident.length} of {visible.length} are guessed with confidence ≥</span>
          <select bind:value={threshold} class="thin">
            <option value={0.95}>95%</option>
            <option value={0.8}>80%</option>
            <option value={0.6}>60%</option>
          </select>
          <button disabled={!confident.length} onclick={() => approve(confident.map((t) => t.id))}>Approve those {confident.length}</button>
        {/if}
        <span class="spacer"></span>
        <span class="faint keys"><span class="kbd">↑↓</span> move <span class="kbd">Enter</span> approve <span class="kbd">Space</span> select <span class="kbd">E</span> details <span class="kbd">X</span> ignore</span>
      </div>
    {/if}

    {#if !txns.length}
      <div class="empty card">
        {#if show === "pending"}
          <h2>Nothing to review</h2>
          <p>Download a CSV from your bank and import it. Lines you have already imported are skipped automatically.</p>
          <button class="primary" onclick={pickFile}>Import CSV…</button>
        {:else}
          <p>No ignored transactions.</p>
        {/if}
      </div>
    {:else}
      <div class="card tablewrap">
        <table class="grid">
          <thead>
            <tr>
              <th class="cb"><input type="checkbox" aria-label="Select all" checked={selected.size > 0 && selected.size === visible.length} onchange={(e) => (selected = e.currentTarget.checked ? new Set(visible.map((t) => t.id)) : new Set())} /></th>
              <th>Date</th>
              <th>Payee</th>
              <th>Account</th>
              <th>Type</th>
              <th class="num">Amount</th>
              <th>Guess</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each visible as t, i (t.id)}
              <tr id="row-{t.id}" class:focus={i === focus} class:sel={selected.has(t.id)} onclick={() => (focus = i)}>
                <td class="cb"><input type="checkbox" aria-label="Select" checked={selected.has(t.id)} onchange={() => toggle(t.id)} /></td>
                <td class="date">{shortDate(t.date)}</td>
                <td class="payee">
                  <input class="inline" value={t.payee} title={t.raw_desc} onchange={(e) => edit(t, { payee: e.currentTarget.value })} />
                  <div class="sub faint" title={t.raw_desc}>{profileName(t.profile_id)} · {t.raw_desc}</div>
                </td>
                <td class="acct">
                  {#if t.splits.length > 1}
                    <button class="ghost" onclick={() => (detail = t)}>Split · {t.splits.length} accounts</button>
                  {:else}
                    <AccountPicker
                      value={t.splits[0]?.account_id ?? null}
                      exclude={[app.profiles.find((p) => p.id === t.profile_id)?.account_id ?? -1]}
                      onchange={(id) => edit(t, { account: id })}
                    />
                  {/if}
                </td>
                <td>
                  <select class="thin" value={t.kind} onchange={(e) => edit(t, { kind: e.currentTarget.value as Kind })}>
                    <option value="expense">Expense</option>
                    <option value="income">Income</option>
                    <option value="transfer">Transfer</option>
                    <option value="journal">Journal</option>
                  </select>
                </td>
                <td class="num amount" class:pos={t.amount > 0}>{money(t.amount)}</td>
                <td>
                  {#if t.guess_source === "manual"}
                    <span class="pill accent">Edited</span>
                  {:else if t.confidence > 0}
                    <span class="pill {confTone(t.confidence)}" title={t.guess_source}>{Math.round(t.confidence * 100)}%</span>
                  {:else}
                    <span class="pill" title={t.guess_source}>New</span>
                  {/if}
                  {#if t.note}<span class="pill warn" title={t.note}>!</span>{/if}
                </td>
                <td class="actions">
                  <button class="ghost" title="Details and splits (E)" onclick={() => (detail = t)}>✎</button>
                  {#if show === "pending"}
                    <button class="ghost" title="Ignore (X)" onclick={() => setStatus([t.id], "ignored")}>✕</button>
                    <button class="ok" title="Approve (Enter)" disabled={t.splits.some((s) => s.account_id == null)} onclick={() => approve([t.id])}>✓</button>
                  {:else}
                    <button title="Back to inbox" onclick={() => setStatus([t.id], "pending")}>Restore</button>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>

  {#if detail}
    {#key detail.id}
      <TxnDetail txn={detail} onclose={() => (detail = null)} onsaved={load} />
    {/key}
  {/if}
</div>

{#if importPath}
  <ImportDialog
    path={importPath}
    onclose={() => (importPath = null)}
    ondone={async (r) => {
      importPath = null;
      report = r;
      await load();
    }}
  />
{/if}

{#if report}
  <Modal title="Import finished" onclose={() => (report = null)}>
    <p><b>{report.rows_new}</b> new transaction{report.rows_new === 1 ? "" : "s"}, <b>{report.rows_dup}</b> already imported.</p>
    {#if report.date_from}<p class="muted">File covers {shortDate(report.date_from)} – {shortDate(report.date_to!)}.</p>{/if}
    {#each report.warnings as w}<p class="pill warn wrap">{w}</p>{/each}
    {#snippet footer()}<button class="primary" onclick={() => (report = null)}>Review</button>{/snippet}
  </Modal>
{/if}

<style>
  .layout {
    display: flex;
    height: 100%;
    gap: 0;
  }
  .layout > .view {
    flex: 1;
    min-width: 0;
    overflow: auto;
  }
  .layout > :global(.drawer) {
    margin: 20px 20px 20px 0;
  }
  .search {
    width: 240px;
  }
  .bar {
    flex-wrap: wrap;
    font-size: 13px;
  }
  .keys {
    font-size: 12px;
  }
  .thin {
    padding: 3px 6px;
  }
  .tablewrap {
    overflow: visible;
  }
  td.cb,
  th.cb {
    width: 32px;
  }
  td.date {
    white-space: nowrap;
    color: var(--text-2);
    width: 110px;
  }
  td.payee {
    max-width: 320px;
  }
  .inline {
    border-color: transparent;
    background: transparent;
    width: 100%;
    font-weight: 500;
    padding: 3px 6px;
    margin-left: -6px;
  }
  .inline:hover {
    border-color: var(--border);
  }
  .sub {
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  td.acct {
    width: 280px;
    max-width: 280px;
  }
  td.amount {
    font-weight: 600;
    width: 110px;
  }
  td.actions {
    white-space: nowrap;
    text-align: right;
    width: 130px;
  }
  td.actions button {
    padding: 4px 9px;
  }
  .ok {
    color: var(--good);
    font-weight: 700;
  }
  tr.focus td {
    background: var(--accent-soft) !important;
  }
  tr.focus td:first-child {
    box-shadow: inset 3px 0 0 var(--accent);
  }
  tr.sel td {
    background: var(--surface-2);
  }
  .wrap {
    white-space: normal;
    border-radius: 6px;
    padding: 6px 8px;
    margin: 0;
  }
  .empty p {
    max-width: 440px;
    margin: 8px auto 16px;
  }
</style>
