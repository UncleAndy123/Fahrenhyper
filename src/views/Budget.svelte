<script lang="ts">
  import Chart, { type Theme } from "../lib/components/Chart.svelte";
  import { api, type MonthTotal } from "../lib/api";
  import { app, attempt } from "../lib/store.svelte";
  import { flatten, rollup, type Node } from "../lib/accounts";
  import { addMonths, money, money0, monthLabel, monthsBetween, today } from "../lib/format";

  let month = $state(today().slice(0, 7));
  let totals: MonthTotal[] = $state([]);
  let budgets: [number, string, number][] = $state([]);
  let hideEmpty = $state(false);

  const history = $derived(monthsBetween(addMonths(month + "-01", -11) + "-01", month + "-28"));

  async function load() {
    [totals, budgets] = await Promise.all([api.monthTotals(history[0] + "-01", month + "-31"), api.listBudgets()]);
  }
  $effect(() => {
    void month;
    void app.accounts;
    load();
  });

  const roots = $derived(app.tree.filter((n) => n.account.kind === "Expenses"));
  const nodes = $derived(flatten(roots));
  const actual = $derived(rollup(app.tree, totals, new Set([month])));
  const avg3 = $derived(rollup(app.tree, totals, new Set(history.slice(-4, -1))));

  /** Effective budget for an account in a month: month override, else standing. */
  function own(id: number, m: string): number | null {
    const o = budgets.find((b) => b[0] === id && b[1] === m);
    if (o) return o[2];
    const s = budgets.find((b) => b[0] === id && b[1] === "*");
    return s ? s[2] : null;
  }
  function eff(n: Node, m: string): number | null {
    const mine = own(n.account.id, m);
    const kids = n.children.map((c) => eff(c, m)).filter((v): v is number => v != null);
    if (!kids.length) return mine;
    return (mine ?? 0) + kids.reduce((s, v) => s + v, 0);
  }
  const standing = (id: number) => budgets.find((b) => b[0] === id && b[1] === "*")?.[2] ?? null;
  const override = (id: number) => budgets.find((b) => b[0] === id && b[1] === month)?.[2] ?? null;

  async function setB(id: number, m: string, raw: string) {
    const v = raw.trim() === "" ? null : Number(raw);
    if (v != null && !Number.isFinite(v)) return;
    if (await attempt("Saving budget…", () => api.setBudget(id, m, v))) budgets = await api.listBudgets();
  }

  const totalBudget = $derived(roots.reduce((s, r) => s + (eff(r, month) ?? 0), 0));
  const totalSpent = $derived(roots.reduce((s, r) => s + (actual.get(r.account.id) ?? 0), 0));
  const visible = $derived(nodes.filter((n) => !hideEmpty || eff(n, month) != null || Math.abs(actual.get(n.account.id) ?? 0) > 0.004));

  function status(spent: number, budget: number | null) {
    if (budget == null || budget <= 0) return null;
    const r = spent / budget;
    return r > 1 ? { tone: "bad", icon: "▲", text: "Over" } : r >= 0.9 ? { tone: "warn", icon: "●", text: "Close" } : { tone: "good", icon: "✓", text: "On track" };
  }

  // Share of the month elapsed, to judge pace.
  const elapsed = $derived.by(() => {
    if (month !== today().slice(0, 7)) return month < today().slice(0, 7) ? 1 : 0;
    const d = new Date();
    return d.getDate() / new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
  });

  function chart(t: Theme) {
    const spent = history.map((m) => roots.reduce((s, r) => s + (rollup(app.tree, totals, new Set([m])).get(r.account.id) ?? 0), 0));
    const plan = history.map((m) => roots.reduce((s, r) => s + (eff(r, m) ?? 0), 0));
    return {
      grid: { left: 8, right: 8, top: 36, bottom: 4, containLabel: true },
      legend: { top: 0, left: 0, textStyle: { color: t.text2 }, itemWidth: 12, itemHeight: 12, itemGap: 20 },
      tooltip: { trigger: "axis", backgroundColor: t.surface, borderColor: t.border, textStyle: { color: t.text }, valueFormatter: (v: number) => money(v) },
      xAxis: { type: "category", data: history.map((m) => monthLabel(m)), axisTick: { show: false }, axisLine: { lineStyle: { color: t.grid } }, axisLabel: { color: t.text2 } },
      yAxis: { type: "value", splitLine: { lineStyle: { color: t.grid } }, axisLabel: { color: t.text3, formatter: (v: number) => money0(v) } },
      series: [
        { name: "Spent", type: "bar", data: spent.map((v) => Math.round(v)), itemStyle: { color: t.series[1], borderRadius: [4, 4, 0, 0] }, barMaxWidth: 26 },
        { name: "Budget", type: "line", step: "middle", data: plan.map((v) => Math.round(v)), lineStyle: { width: 2, color: t.series[0] }, itemStyle: { color: t.series[0] }, symbol: "none" },
      ],
    };
  }
</script>

<section class="view">
  <div class="view-head">
    <h1>Budget</h1>
    <div class="row">
      <button class="ghost" aria-label="Previous month" onclick={() => (month = addMonths(month + "-01", -1))}>‹</button>
      <b class="month">{monthLabel(month, true)}</b>
      <button class="ghost" aria-label="Next month" onclick={() => (month = addMonths(month + "-01", 1))}>›</button>
    </div>
    <span class="spacer"></span>
    <label class="row faint"><input type="checkbox" bind:checked={hideEmpty} /> Only budgeted or active</label>
  </div>

  <div class="tiles">
    <div class="card tile"><h3>Budgeted</h3><div class="big">{money(totalBudget)}</div></div>
    <div class="card tile"><h3>Spent</h3><div class="big">{money(totalSpent)}</div><div class="faint">{Math.round(elapsed * 100)}% of the month gone</div></div>
    <div class="card tile">
      <h3>{totalBudget - totalSpent >= 0 ? "Left" : "Over by"}</h3>
      <div class="big">{money(Math.abs(totalBudget - totalSpent))}</div>
    </div>
  </div>

  <div class="card pad"><h2>Last 12 months</h2><Chart build={chart} height={220} /></div>

  <div class="card">
    <table class="grid">
      <thead>
        <tr>
          <th>Account</th>
          <th class="num" title="Applies to every month">Monthly budget</th>
          <th class="num" title="Override for {monthLabel(month, true)} only">This month only</th>
          <th class="num">Spent</th>
          <th class="bar">Progress</th>
          <th class="num">Left</th>
          <th class="num" title="Average of the 3 months before">3-mo avg</th>
        </tr>
      </thead>
      <tbody>
        {#each visible as n (n.account.id)}
          {@const b = eff(n, month)}
          {@const spent = actual.get(n.account.id) ?? 0}
          {@const st = status(spent, b)}
          {@const parent = n.children.length > 0}
          <tr class:parent>
            <td style:padding-left="{10 + n.depth * 16}px">{n.account.name || "(unnamed)"} <span class="faint">{n.account.number}</span></td>
            <td class="num">
              {#if parent && n.children.some((c) => eff(c, month) != null)}
                <span class="faint" title="Sum of sub-accounts">{money(b ?? 0)}</span>
              {:else}
                <input class="money" type="number" step="10" placeholder="—" value={standing(n.account.id) ?? ""} onchange={(e) => setB(n.account.id, "*", e.currentTarget.value)} />
              {/if}
            </td>
            <td class="num">
              {#if !parent}<input class="money" type="number" step="10" placeholder={standing(n.account.id) != null ? String(standing(n.account.id)) : "—"} value={override(n.account.id) ?? ""} onchange={(e) => setB(n.account.id, month, e.currentTarget.value)} />{/if}
            </td>
            <td class="num">{Math.abs(spent) > 0.004 ? money(spent) : ""}</td>
            <td class="bar"><div class="barcell">
              {#if b != null && b > 0}
                <div class="track" title="{Math.round((spent / b) * 100)}% used">
                  <div class="fill {st?.tone}" style:width="{Math.min(100, (spent / b) * 100)}%"></div>
                  <div class="pace" style:left="{elapsed * 100}%"></div>
                </div>
                {#if st}<span class="pill {st.tone} tiny">{st.icon} {st.text}</span>{/if}
              {/if}
            </div></td>
            <td class="num">{b != null ? money(b - spent) : ""}</td>
            <td class="num faint">{Math.abs(avg3.get(n.account.id) ?? 0) > 0.5 ? money0((avg3.get(n.account.id) ?? 0) / 3) : ""}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>

<style>
  .month {
    min-width: 140px;
    text-align: center;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 12px;
  }
  .tile {
    padding: 14px 16px;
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
  }
  tr.parent td {
    font-weight: 600;
  }
  .money {
    width: 100px;
    text-align: right;
  }
  th.bar,
  td.bar {
    width: 240px;
  }
  .barcell {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .track {
    position: relative;
    flex: 1;
    height: 10px;
    background: var(--surface-2);
    border-radius: 0 5px 5px 0;
  }
  .fill {
    height: 100%;
    border-radius: 0 4px 4px 0;
    background: var(--series-1);
  }
  .fill.warn {
    background: #fbb315;
  }
  .fill.bad {
    background: #dc3c3d;
  }
  .pace {
    position: absolute;
    top: -3px;
    bottom: -3px;
    width: 2px;
    background: var(--text-2);
  }
  .tiny {
    font-size: 11px;
  }
</style>
