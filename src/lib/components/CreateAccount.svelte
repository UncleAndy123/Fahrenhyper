<script lang="ts">
  import { untrack } from "svelte";
  import Modal from "./Modal.svelte";
  import AccountPicker from "./AccountPicker.svelte";
  import { api } from "../api";
  import { app, loadRefs, run, toast } from "../store.svelte";

  let { initialName = "", initialKind = "Expenses", onclose, oncreated }: { initialName?: string; initialKind?: string; onclose: () => void; oncreated: (id: number) => void } = $props();

  let name = $state(untrack(() => initialName));
  let number = $state("");
  let kind = $state(untrack(() => initialKind));
  let parent: number | null = $state(null);

  // Default the parent to the top-level account of the chosen type.
  $effect(() => {
    if (parent == null || app.byId[parent]?.kind !== kind) {
      parent = app.accounts.find((a) => a.kind === kind && a.parent === -1)?.id ?? null;
    }
  });

  async function save() {
    const id = await run("Creating account in Fahrenheit…", () => api.createAccount(name, number, kind, parent ?? -1));
    if (id != null) {
      await loadRefs();
      toast(`Created "${name}" in Fahrenheit`, "good");
      oncreated(id);
    }
  }
</script>

<Modal title="New account in Fahrenheit" {onclose}>
  <label>Name <input bind:value={name} placeholder="e.g. Subscription Software" /></label>
  <div class="row two">
    <label>Number <input bind:value={number} placeholder="e.g. 50210" /></label>
    <label
      >Type
      <select bind:value={kind}>
        {#each ["Expenses", "Revenue", "Assets", "Liabilities", "Equity"] as k}<option>{k}</option>{/each}
      </select>
    </label>
  </div>
  <label>Parent account <AccountPicker bind:value={parent} kinds={[kind]} allowCreate={false} /></label>
  <p class="faint">Creates the account in the open Fahrenheit books after checking the company name.</p>
  {#snippet footer()}
    <button onclick={onclose}>Cancel</button>
    <button class="primary" disabled={!name.trim()} onclick={save}>Create</button>
  {/snippet}
</Modal>

<style>
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-2);
  }
  .two > label {
    flex: 1;
  }
  p {
    margin: 0;
    font-size: 12px;
  }
</style>
