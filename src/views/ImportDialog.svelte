<script lang="ts">
  import Modal from "../lib/components/Modal.svelte";
  import AccountPicker from "../lib/components/AccountPicker.svelte";
  import { api, type FileGuess, type ImportResult } from "../lib/api";
  import { app, loadRefs, run, toast } from "../lib/store.svelte";
  import { shortDate } from "../lib/format";

  let { path, onclose, ondone }: { path: string; onclose: () => void; ondone: (r: ImportResult) => void } = $props();

  let info: FileGuess | null = $state(null);
  let profileId: number | null = $state(null);
  let newName = $state("");
  let newAccount: number | null = $state(null);
  let creating = $derived(app.profiles.length === 0 || profileId === -1);
  const fileName = $derived(path.split(/[\\/]/).pop());

  $effect(() => {
    api
      .inspectCsv(path)
      .then((g) => {
        info = g;
        profileId = g.profile_id ?? app.profiles[0]?.id ?? -1;
      })
      .catch((e) => {
        toast(String(e), "bad");
        onclose();
      });
  });

  async function go() {
    let pid = profileId;
    if (creating) {
      pid = await api.saveProfile({ id: null, name: newName.trim(), account_id: newAccount, card_hint: info?.card_hint ?? "", invert_sign: false, is_cash: true });
      await loadRefs();
    }
    const r = await run("Importing…", () => api.importCsv(pid!, path));
    if (r) ondone(r);
  }
</script>

<Modal title="Import {fileName}" {onclose} width={520}>
  {#if !info}
    <p class="muted">Reading file…</p>
  {:else}
    <div class="facts">
      <div><span class="faint">Transactions</span><b>{info.rows}</b></div>
      <div><span class="faint">From</span><b>{info.date_from ? shortDate(info.date_from) : "—"}</b></div>
      <div><span class="faint">To</span><b>{info.date_to ? shortDate(info.date_to) : "—"}</b></div>
      {#if info.card_hint}<div><span class="faint">Card</span><b>…{info.card_hint}</b></div>{/if}
    </div>
    {#if app.profiles.length}
      <label
        >Bank account this file belongs to
        <select bind:value={profileId}>
          {#each app.profiles as p}<option value={p.id}>{p.name}{p.card_hint ? ` (…${p.card_hint})` : ""}</option>{/each}
          <option value={-1}>+ New bank account…</option>
        </select>
      </label>
      {#if info.profile_id && info.profile_id === profileId}<p class="pill good">Matched by card number</p>{/if}
    {/if}
    {#if creating}
      <label>Name <input bind:value={newName} placeholder="e.g. ENB Checking" /></label>
      <label
        >Fahrenheit account it posts to
        <AccountPicker bind:value={newAccount} kinds={["Assets", "Liabilities"]} />
      </label>
      <p class="faint">Card numbers and file dates are remembered, so next time the right account is picked for you.</p>
    {/if}
    <p class="faint">Lines already imported are skipped automatically, so overlapping date ranges are safe.</p>
  {/if}
  {#snippet footer()}
    <button onclick={onclose}>Cancel</button>
    <button class="primary" disabled={!info || (creating && (!newName.trim() || newAccount == null))} onclick={go}>Import</button>
  {/snippet}
</Modal>

<style>
  .facts {
    display: flex;
    gap: 20px;
    padding: 10px 12px;
    background: var(--surface-2);
    border-radius: 6px;
  }
  .facts div {
    display: flex;
    flex-direction: column;
    font-size: 12px;
  }
  .facts b {
    font-size: 15px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-2);
  }
  p {
    margin: 0;
    font-size: 12px;
    align-self: flex-start;
  }
</style>
