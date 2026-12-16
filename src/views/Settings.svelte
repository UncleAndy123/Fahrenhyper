<script lang="ts">
  import AccountPicker from "../lib/components/AccountPicker.svelte";
  import { api, type Profile } from "../lib/api";
  import { app, attempt, loadRefs, run, toast } from "../lib/store.svelte";

  let url = $state(app.settings.api_url);
  let company = $state(app.settings.company);
  let profiles: Profile[] = $state(app.profiles.map((p) => ({ ...p })));

  $effect(() => {
    profiles = app.profiles.map((p) => ({ ...p }));
  });

  async function saveConn() {
    if (await attempt("Saving…", () => api.saveSettings(url, company))) {
      await loadRefs();
      toast("Saved.", "good");
    }
  }
  async function test() {
    await saveConn();
    const r = await run("Checking Fahrenheit…", () => api.testConnection());
    if (r) toast(r, "good");
  }
  async function saveProfile(p: Profile) {
    if (await attempt("Saving…", () => api.saveProfile(p))) {
      await loadRefs();
      toast(`Saved ${p.name}.`, "good");
    }
  }
  async function del(p: Profile) {
    if (await attempt("Deleting…", () => api.deleteProfile(p.id!))) await loadRefs();
  }
</script>

<section class="view">
  <div class="view-head"><h1>Settings</h1></div>

  <div class="card pad">
    <h2>Fahrenheit connection</h2>
    <p class="muted">
      In Fahrenheit, open your books and choose <b>Server › Start API Server</b>. Fahrenhyper only talks to this local address and has no internet access.
    </p>
    <div class="row two">
      <label>API address <input bind:value={url} placeholder="http://localhost:8088" /></label>
      <label class="grow"
        >Company name of the books <input bind:value={company} placeholder="Exactly as in Fahrenheit › Company Information" />
      </label>
    </div>
    <p class="faint small">
      Safety check: before every sync, post or account change, Fahrenhyper confirms the open books carry this exact company name. If a different file is open, nothing is read or
      written.
    </p>
    <div class="row">
      <button onclick={saveConn}>Save</button>
      <button class="primary" onclick={test}>Save and test</button>
    </div>
  </div>

  <div class="card pad">
    <h2>Bank accounts</h2>
    <p class="muted">Each bank CSV source posts to one Fahrenheit account. Card numbers seen in files are remembered so imports pick the right one.</p>
    <table class="grid">
      <thead><tr><th>Name</th><th>Fahrenheit account</th><th>Card</th><th title="Tick if the CSV shows charges as positive numbers">Flip signs</th><th title="Counts toward cash on hand and the forecast">Cash</th><th></th></tr></thead>
      <tbody>
        {#each profiles as p (p.id)}
          <tr>
            <td><input bind:value={p.name} /></td>
            <td class="acct"><AccountPicker bind:value={p.account_id} kinds={["Assets", "Liabilities"]} /></td>
            <td><input bind:value={p.card_hint} placeholder="last 4" style="width: 70px" /></td>
            <td><input type="checkbox" bind:checked={p.invert_sign} /></td>
            <td><input type="checkbox" bind:checked={p.is_cash} /></td>
            <td class="num"><button onclick={() => saveProfile(p)}>Save</button><button class="ghost danger" onclick={() => del(p)}>Delete</button></td>
          </tr>
        {:else}
          <tr><td colspan="6" class="faint">Added automatically the first time you import a CSV.</td></tr>
        {/each}
      </tbody>
    </table>
    <div>
      <button onclick={() => profiles.push({ id: null, name: "New account", account_id: null, card_hint: "", invert_sign: false, is_cash: true })}>+ Add bank account</button>
    </div>
  </div>

  <div class="card pad">
    <h2>Privacy</h2>
    <ul class="muted small">
      <li>No internet: the app's only connection is to Fahrenheit on this computer (loopback address). Any other address is refused.</li>
      <li>Your imports, rules and report cache live in a local database in your user app-data folder.</li>
      <li>Fahrenhyper never edits Fahrenheit's files directly; every change goes through Fahrenheit's own API so its posting rules run.</li>
    </ul>
  </div>
</section>

<style>
  .pad {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  p {
    margin: 0;
  }
  .small {
    font-size: 12px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-2);
  }
  .two label:first-child {
    width: 240px;
  }
  .grow {
    flex: 1;
  }
  td.acct {
    width: 320px;
  }
  ul {
    margin: 0;
    padding-left: 18px;
  }
</style>
