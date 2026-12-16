<script lang="ts">
  import Chart, { type Theme } from "../lib/components/Chart.svelte";
  import AccountPicker from "../lib/components/AccountPicker.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import { api, type Forecast, type Plan, type Recurring } from "../lib/api";
  import { app, attempt } from "../lib/store.svelte";
  import { money, money0, shortDate, today } from "../lib/format";

  let days = $state(90);
  let includeBudgets = $state(false);
  let excluded: string[] = $state([]);
  let recurring: Recurring[] = $state([]);
  let plans: Plan[] = $state([]);
  let fc: Forecast | null = $state(null);
  let editing: Plan | null = $state(null);
  let prefsLoaded = $state(false);

  $effect(() => {
    Promise.all([api.getPref("plan.excluded"), api.getPref("plan.budgets"), api.getPref("plan.days")]).then(([ex, b, d]) => {
      excluded = ex ? JSON.parse(ex) : [];
      includeBudgets = b === "1";
      days = d ? Number(d) : 90;
      prefsLoaded = true;
    });
  });

  async function load() {
    if (!prefsLoaded) return;
    [recurring, plans, fc] = await Promise.all([api.recurring(), api.listPlans(), api.forecast({ days, excluded, include_budgets: includeBudgets })]);
  }
  $effect(() => {
    void days;
    void includeBudgets;
    void excluded;
    void prefsLoaded;
    load();
  });

  function persist() {
    api.setPref("plan.excluded", JSON.stringify(excluded));
    api.setPref("plan.budgets", includeBudgets ? "1" : "0");
    api.setPref("plan.days", String(days));
  }

  const keyOf = (r: Recurring) => `${r.key}|${r.account_id}`;
  function toggle(r: Recurring) {
    const k = keyOf(r);
    excluded = excluded.includes(k) ? excluded.filter((x) => x !== k) : [...excluded, k];
    persist();
  }

  const monthlyIn = $derived(recurring.filter((r) => !excluded.includes(keyOf(r)) && r.amount > 0).reduce((s, r) => s + perMonth(r), 0));
  const monthlyOut = $derived(recurring.filter((r) => !excluded.includes(keyOf(r)) && r.amount < 0).reduce((s, r) => s - perMonth(r), 0));
  function perMonth(r: Recurring) {
    const f: Record<string, number> = { weekly: 52 / 12, biweekly: 26 / 12, monthly: 1, quarterly: 1 / 3, yearly: 1 / 12 };
    return r.amount * (f[r.cadence] ?? 1);
  }

  function chart(t: Theme) {
    const s = fc?.series ?? [];
    return {
      grid: { left: 8, right: 16, top: 16, bottom: 4, containLabel: true },
      tooltip: { trigger: "axis", backgroundColor: t.surface, borderColor: t.border, textStyle: { color: t.text }, valueFormatter: (v: number) => money(v) },
      xAxis: { type: "category", data: s.map((p) => shortDate(p[0])), boundaryGap: false, axisTick: { show: false }, axisLine: { lineStyle: { color: t.grid } }, axisLabel: { color: t.text2, hideOverlap: true, formatter: (v: string) => v.replace(/, \d{4}$/, "") } },
      yAxis: { type: "value", scale: true, splitLine: { lineStyle: { color: t.grid } }, axisLabel: { color: t.text3, formatter: (v: number) => money0(v) } },
      series: [
        {
          name: "Projected cash",
          type: "line",
          data: s.map((p) => p[1]),
          showSymbol: false,
          lineStyle: { width: 2, color: t.series[0] },
          itemStyle: { color: t.series[0] },
          areaStyle: { color: t.series[0], opacity: 0.08 },
          markLine: { symbol: "none", silent: true, lineStyle: { color: t.text3, type: "dashed" }, label: { color: t.text2, formatter: "$0" }, data: [{ yAxis: 0 }] },
        },
      ],
    };
  }

  function newPlan(): Plan {
    return { id: 0, name: "", account_id: null, amount: -100, start: today(), every: "once", until: null, enabled: true };
  }
  async function savePlan() {
    if (editing && (await attempt("Saving plan…", () => api.savePlan({ ...editing!, amount: Number(editing!.amount) })))) {
      editing = null;
      load();
    }
  }
  async function delPlan(id: number) {
    if (await attempt("Deleting…", () => api.deletePlan(id))) load();
  }
  async function togglePlan(p: Plan) {
    if (await attempt("Saving…", () => api.savePlan({ ...p, enabled: !p.enabled }))) load();
  }
</script>

<section class="view">
  <div class="view-head">
    <h1>Plan</h1>
    <span class="spacer"></span>
    <label class="row faint"><input type="checkbox" bind:checked={includeBudgets} onchange={persist} /> Include budgeted spending</label>
    <div class="seg">
      {#each [30, 90, 180, 365] as d}<button class:on={days === d} onclick={() => ((days = d), persist())}>{d === 365 ? "1 year" : `${d} days`}</button>{/each}
    </div>
  </div>

  {#if fc}
    <div class="tiles">
      <div class="card tile"><h3>Cash today</h3><div class="big">{money(fc.start_balance)}</div><div class="faint">{fc.cash_accounts.length} bank account(s) from your books</div></div>
      <div class="card tile">
        <h3>In {days === 365 ? "1 year" : `${days} days`}</h3>
        <div class="big">{money(fc.series.at(-1)?.[1] ?? fc.start_balance)}</div>
      </div>
      <div class="card tile" class:alert={fc.low_point[1] < 0}>
        <h3>Lowest point</h3>
        <div class="big">{money(fc.low_point[1])}</div>
        <div class="faint">{shortDate(fc.low_point[0])}{fc.low_point[1] < 0 ? " · ▲ below zero" : ""}</div>
      </div>
      <div class="card tile">
        <h3>Recurring per month</h3>
        <div class="big">{money(monthlyIn - monthlyOut)}</div>
        <div class="faint">In {money0(monthlyIn)} · out {money0(monthlyOut)}{fc.budget_daily ? ` · budgets ${money0(fc.budget_daily * 30.4)}` : ""}</div>
      </div>
    </div>
    <div class="card pad"><h2>Projected cash balance</h2><Chart build={chart} height={260} /></div>
  {/if}

  <div class="cols">
    <div class="card pad">
      <div class="row"><h2>Recurring, found in your books</h2></div>
      <p class="faint small">Detected from regular payees over the last 15 months. Untick anything that has ended.</p>
      <table class="grid">
        <thead><tr><th></th><th>Payee</th><th>Account</th><th>Every</th><th>Next</th><th class="num">Amount</th></tr></thead>
        <tbody>
          {#each recurring as r (keyOf(r))}
            <tr class:off={excluded.includes(keyOf(r))}>
              <td><input type="checkbox" checked={!excluded.includes(keyOf(r))} onchange={() => toggle(r)} aria-label="Include" /></td>
              <td>{r.payee}<div class="faint small">{r.count} times{r.variable ? " · amount varies" : ""}</div></td>
              <td class="faint">{app.byId[r.account_id]?.name}</td>
              <td>{r.cadence}</td>
              <td class="nowrap">{shortDate(r.next_date)}</td>
              <td class="num" class:pos={r.amount > 0}>{money(r.amount)}</td>
            </tr>
          {:else}
            <tr><td colspan="6" class="faint">Nothing regular found yet. Sync more history from Fahrenheit.</td></tr>
          {/each}
        </tbody>
      </table>
    </div>

    <div class="side">
      <div class="card pad">
        <div class="row"><h2>Planned items</h2><span class="spacer"></span><button onclick={() => (editing = newPlan())}>+ Add</button></div>
        <p class="faint small">Upcoming one-off or repeating money you expect: a tax bill, a purchase, a raise.</p>
        {#each plans as p (p.id)}
          <div class="plan row" class:off={!p.enabled}>
            <input type="checkbox" checked={p.enabled} onchange={() => togglePlan(p)} aria-label="Include" />
            <div class="grow">
              <b>{p.name}</b>
              <div class="faint small">{p.every === "once" ? shortDate(p.start) : `${p.every} from ${shortDate(p.start)}`}{p.until ? ` until ${shortDate(p.until)}` : ""}</div>
            </div>
            <span class="num" class:pos={p.amount > 0}>{money(p.amount)}</span>
            <button class="ghost" aria-label="Edit" onclick={() => (editing = { ...p })}>✎</button>
            <button class="ghost danger" aria-label="Delete" onclick={() => delPlan(p.id)}>✕</button>
          </div>
        {:else}
          <p class="faint">No planned items.</p>
        {/each}
      </div>

      {#if fc}
        <div class="card pad">
          <h2>Coming up</h2>
          <table class="grid compact">
            <tbody>
              {#each fc.events.slice(0, 25) as e}
                <tr><td class="nowrap faint">{shortDate(e.date)}</td><td>{e.name}</td><td class="num" class:pos={e.amount > 0}>{money(e.amount)}</td></tr>
              {:else}
                <tr><td class="faint">Nothing scheduled.</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </div>
  </div>
</section>

{#if editing}
  <Modal title={editing.id ? "Edit planned item" : "New planned item"} onclose={() => (editing = null)}>
    <label>Name <input bind:value={editing.name} placeholder="e.g. Property tax" /></label>
    <div class="row two">
      <label>Amount <input type="number" step="0.01" bind:value={editing.amount} /></label>
      <label
        >Direction
        <select value={editing.amount >= 0 ? "in" : "out"} onchange={(e) => (editing!.amount = (e.currentTarget.value === "in" ? 1 : -1) * Math.abs(Number(editing!.amount)))}>
          <option value="out">Money out</option>
          <option value="in">Money in</option>
        </select>
      </label>
    </div>
    <div class="row two">
      <label>Date <input type="date" bind:value={editing.start} /></label>
      <label
        >Repeats
        <select bind:value={editing.every}>
          {#each ["once", "weekly", "biweekly", "monthly", "quarterly", "yearly"] as e}<option>{e}</option>{/each}
        </select>
      </label>
      {#if editing.every !== "once"}<label>Until <input type="date" value={editing.until ?? ""} onchange={(e) => (editing!.until = e.currentTarget.value || null)} /></label>{/if}
    </div>
    <label>Account (optional) <AccountPicker bind:value={editing.account_id} kinds={["Expenses", "Revenue"]} allowCreate={false} /></label>
    {#snippet footer()}
      <button onclick={() => (editing = null)}>Cancel</button>
      <button class="primary" disabled={!editing?.name.trim()} onclick={savePlan}>Save</button>
    {/snippet}
  </Modal>
{/if}

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 12px;
  }
  .tile {
    padding: 14px 16px;
  }
  .tile.alert {
    border-color: var(--bad);
  }
  .big {
    font-size: 24px;
    font-weight: 600;
  }
  .tile .faint {
    font-size: 12px;
  }
  .pad {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .cols {
    display: grid;
    grid-template-columns: 3fr 2fr;
    gap: 12px;
    align-items: start;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .small {
    font-size: 12px;
    margin: 0;
  }
  .nowrap {
    white-space: nowrap;
  }
  tr.off td,
  .plan.off {
    opacity: 0.5;
  }
  .plan {
    padding: 6px 0;
    border-bottom: 1px solid var(--border);
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .compact td {
    padding: 5px 4px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--text-2);
  }
  label.row {
    flex-direction: row;
  }
  .two > label {
    flex: 1;
  }
</style>
