<script lang="ts">
  import AccountPicker from "../lib/components/AccountPicker.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import { api, type Rule } from "../lib/api";
  import { app, attempt, toast } from "../lib/store.svelte";
  import { label } from "../lib/accounts";

  let rules: Rule[] = $state([]);
  let editing: Rule | null = $state(null);
  let filter = $state("");

  async function load() {
    rules = await api.listRules();
  }
  $effect(() => {
    load();
  });

  const mine = $derived(rules.filter((r) => !r.learned));
  const learned = $derived(rules.filter((r) => r.learned && (!filter || `${r.pattern} ${r.payee_name}`.toLowerCase().includes(filter.toLowerCase()))));

  const blank = (): Rule => ({ id: null, matcher: "contains", pattern: "", account_id: null, kind: null, payee_name: "", class_id: null, priority: 0, learned: false, hits: 0 });

  async function save() {
    if (editing && (await attempt("Saving rule…", () => api.saveRule(editing!)))) {
      editing = null;
      toast("Rule saved; the inbox was re-guessed.", "good");
      load();
    }
  }
  async function del(id: number) {
    if (await attempt("Deleting…", () => api.deleteRule(id))) load();
  }
  /** Turns a learned rule into an explicit one you control. */
  function promote(r: Rule) {
    editing = { ...r, matcher: "payee", learned: false };
  }
</script>

<section class="view">
  <div class="view-head">
    <h1>Rules</h1>
    <span class="spacer"></span>
    <button class="primary" onclick={() => (editing = blank())}>+ New rule</button>
  </div>
  <p class="muted intro">
    Every approval teaches Fahrenhyper which account a payee belongs to. Your own rules below take priority, for example <i>contains "ADOBE" → Subscription Software</i>.
  </p>

  <div class="card">
    <table class="grid">
      <thead><tr><th>When the bank text</th><th>Pattern</th><th>Then use account</th><th>Type</th><th>Payee name</th><th class="num">Priority</th><th></th></tr></thead>
      <tbody>
        {#each mine as r (r.id)}
          <tr>
            <td>{{ contains: "contains", regex: "matches pattern", payee: "is payee" }[r.matcher]}</td>
            <td><code>{r.pattern}</code></td>
            <td>{label(app.byId[r.account_id ?? -1])}</td>
            <td>{r.kind ?? "auto"}</td>
            <td>{r.payee_name}</td>
            <td class="num">{r.priority}</td>
            <td class="num"><button class="ghost" onclick={() => (editing = { ...r })}>Edit</button><button class="ghost danger" onclick={() => del(r.id!)}>Delete</button></td>
          </tr>
        {:else}
          <tr><td colspan="7" class="faint">No rules of your own yet.</td></tr>
        {/each}
      </tbody>
    </table>
  </div>

  <div class="row">
    <h2>Learned from approvals</h2>
    <span class="pill">{rules.filter((r) => r.learned).length}</span>
    <span class="spacer"></span>
    <input placeholder="Filter" bind:value={filter} />
  </div>
  <div class="card">
    <table class="grid">
      <thead><tr><th>Payee (as the bank writes it)</th><th>Account</th><th>Type</th><th>Shown as</th><th class="num">Approvals</th><th></th></tr></thead>
      <tbody>
        {#each learned as r (r.id)}
          <tr>
            <td><code>{r.pattern}</code></td>
            <td>{label(app.byId[r.account_id ?? -1])}</td>
            <td>{r.kind ?? "auto"}</td>
            <td>{r.payee_name}</td>
            <td class="num">{r.hits}</td>
            <td class="num"><button class="ghost" title="Make this a rule you control" onclick={() => promote(r)}>Pin</button><button class="ghost danger" onclick={() => del(r.id!)}>Forget</button></td>
          </tr>
        {:else}
          <tr><td colspan="6" class="faint">Nothing learned yet. Approve a few transactions in the Inbox.</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>

{#if editing}
  <Modal title={editing.id && !editing.learned ? "Edit rule" : "New rule"} onclose={() => (editing = null)} width={540}>
    <div class="row two">
      <label
        >When the bank text
        <select bind:value={editing.matcher}>
          <option value="contains">contains</option>
          <option value="payee">is payee (fuzzy)</option>
          <option value="regex">matches pattern (regex)</option>
        </select>
      </label>
      <label class="grow">Pattern <input bind:value={editing.pattern} placeholder="e.g. ADOBE" /></label>
    </div>
    <label>Then use account <AccountPicker bind:value={editing.account_id} /></label>
    <div class="row two">
      <label
        >Type
        <select bind:value={editing.kind}>
          <option value={null}>Automatic (by sign)</option>
          <option value="transfer">Transfer</option>
          <option value="journal">Journal entry</option>
        </select>
      </label>
      <label class="grow">Show payee as <input bind:value={editing.payee_name} placeholder="Optional, e.g. Adobe" /></label>
      <label>Priority <input type="number" bind:value={editing.priority} style="width: 80px" /></label>
    </div>
    {#snippet footer()}
      <button onclick={() => (editing = null)}>Cancel</button>
      <button class="primary" disabled={!editing?.pattern.trim() || editing?.account_id == null} onclick={save}>Save rule</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .intro {
    margin: 0;
    max-width: 760px;
  }
  code {
    font-size: 12px;
    background: var(--surface-2);
    padding: 1px 5px;
    border-radius: 4px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-2);
  }
  .grow {
    flex: 1;
  }
</style>
