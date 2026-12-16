<script lang="ts">
  import { untrack } from "svelte";
  import AccountPicker from "../lib/components/AccountPicker.svelte";
  import { api, type Kind, type Split, type Txn } from "../lib/api";
  import { app, attempt, profileName } from "../lib/store.svelte";
  import { money } from "../lib/format";

  let { txn, onsaved, onclose }: { txn: Txn; onsaved: () => void; onclose: () => void } = $props();

  // Local editable copy (the component is re-created per transaction); nothing is written until Save.
  const initial = untrack(() => txn);
  let date = $state(initial.date);
  let payee = $state(initial.payee);
  let memo = $state(initial.memo);
  let kind: Kind = $state(initial.kind);
  let classId: number | null = $state(initial.class_id);
  let allowDup = $state(initial.allow_dup);
  let splits: Split[] = $state(initial.splits.map((s) => ({ ...s })));

  const total = $derived(Math.abs(txn.amount));
  const assigned = $derived(Math.round(splits.reduce((s, x) => s + (Number(x.amount) || 0), 0) * 100) / 100);
  const remaining = $derived(Math.round((total - assigned) * 100) / 100);
  const bankAcct = $derived(app.profiles.find((p) => p.id === txn.profile_id)?.account_id ?? -1);
  const editable = $derived(txn.status !== "posted");

  function addSplit() {
    splits.push({ account_id: null, amount: Math.max(remaining, 0), memo: "" });
  }

  async function save() {
    const ok = await attempt("Saving…", () =>
      api.updateTxn({ id: txn.id, date, payee, memo, kind, class_id: classId, allow_dup: allowDup, splits: splits.map((s) => ({ ...s, amount: Number(s.amount) })) }),
    );
    if (ok) onsaved();
  }
</script>

<aside class="drawer card">
  <header class="row">
    <h2>Transaction</h2>
    <span class="spacer"></span>
    <button class="ghost" aria-label="Close" onclick={onclose}>✕</button>
  </header>
  <div class="body">
    <div class="amount" class:pos={txn.amount > 0}>{money(txn.amount)}</div>
    <div class="raw" title="Bank description">{txn.raw_desc}</div>
    <div class="faint small">
      {profileName(txn.profile_id)}{txn.bank_category ? ` · bank category "${txn.bank_category}"` : ""}{txn.reference ? ` · ref ${txn.reference}` : ""}
    </div>
    {#if txn.guess_source}<div class="small"><span class="pill">{txn.guess_source}</span></div>{/if}
    {#if txn.error}<div class="pill bad wrap">{txn.error}</div>{/if}
    {#if txn.note}<div class="pill warn wrap">{txn.note}</div>{/if}

    <fieldset disabled={!editable}>
      <label>Payee <input bind:value={payee} /></label>
      <div class="row two">
        <label>Date <input type="date" bind:value={date} /></label>
        <label
          >Type
          <select bind:value={kind}>
            <option value="expense">Expense (check / charge)</option>
            <option value="income">Income (received)</option>
            <option value="transfer">Transfer between accounts</option>
            <option value="journal">Journal entry</option>
          </select>
        </label>
      </div>

      <div class="splits">
        <div class="row">
          <h3>{kind === "transfer" ? "Transfer to / from" : splits.length > 1 ? "Split between accounts" : "Account"}</h3>
          <span class="spacer"></span>
          {#if kind !== "transfer"}<button class="ghost" onclick={addSplit}>+ Split</button>{/if}
        </div>
        {#each splits as s, i}
          <div class="split row">
            <div class="grow"><AccountPicker bind:value={s.account_id} exclude={[bankAcct]} /></div>
            {#if splits.length > 1}
              <input class="amt" type="number" step="0.01" bind:value={s.amount} />
              <button class="ghost" aria-label="Remove split" onclick={() => splits.splice(i, 1)}>✕</button>
            {/if}
          </div>
        {/each}
        {#if splits.length > 1 && Math.abs(remaining) >= 0.005}
          <div class="pill warn">{remaining > 0 ? `${money(remaining)} left to assign` : `${money(-remaining)} over the bank amount`}</div>
        {/if}
      </div>

      <label>Memo <input bind:value={memo} placeholder="Optional" /></label>
      {#if app.classes.length}
        <label
          >Class
          <select bind:value={classId}>
            <option value={null}>—</option>
            {#each app.classes as [id, name]}<option value={id}>{name}</option>{/each}
          </select>
        </label>
      {/if}
      <label class="check"><input type="checkbox" bind:checked={allowDup} /> Post anyway if Fahrenheit has the same date and amount</label>
    </fieldset>
  </div>
  {#if editable}
    <footer class="row">
      <span class="faint small">Edits are remembered for similar payees when you approve.</span>
      <span class="spacer"></span>
      <button class="primary" disabled={splits.length > 1 && Math.abs(remaining) >= 0.005} onclick={save}>Save</button>
    </footer>
  {/if}
</aside>

<style>
  .drawer {
    width: 400px;
    flex-shrink: 0;
    display: flex;
    flex-direction: column;
    max-height: 100%;
  }
  header {
    padding: 14px 16px 6px;
  }
  .body {
    padding: 0 16px 16px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .amount {
    font-size: 24px;
    font-weight: 600;
  }
  .raw {
    font-family: ui-monospace, Consolas, monospace;
    font-size: 12px;
    background: var(--surface-2);
    padding: 6px 8px;
    border-radius: 6px;
    word-break: break-word;
  }
  .small {
    font-size: 12px;
  }
  .wrap {
    white-space: normal;
    border-radius: 6px;
    padding: 6px 8px;
  }
  fieldset {
    border: none;
    padding: 0;
    margin: 8px 0 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-2);
  }
  label.check {
    flex-direction: row;
    align-items: center;
  }
  .two > label {
    flex: 1;
  }
  .splits {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .amt {
    width: 96px;
    text-align: right;
  }
  footer {
    padding: 12px 16px;
    border-top: 1px solid var(--border);
  }
</style>
