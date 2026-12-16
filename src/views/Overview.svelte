<script lang="ts">
  import Chart, { type Theme } from "../lib/components/Chart.svelte";
  import PeriodPicker from "../lib/components/PeriodPicker.svelte";
  import { api, type LedgerLine, type MonthTotal } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import { rollup } from "../lib/accounts";
  import { addMonths, iso, money, money0, monthLabel, monthsBetween, pct } from "../lib/format";
  import { focus, period, previous, setRange } from "../lib/period.svelte";

  let { go }: { go: (view: string) => void } = $props();

  let totals: MonthTotal[] = $state([]);
  let openingCash = $state(0);
  let lines: LedgerLine[] = $state([]);

  const cashIds = $derived(new Set(app.profiles.filter((p) => p.is_cash && p.account_id != null).map((p) => p.account_id!)));
  const kindOf = (id: number) => app.byId[id]?.kind;

  async function load() {
    const [pf] = previous();
    const dayBefore = iso(new Date(new Date(period.from + "T00:00").getTime() - 86400000));
    const [t, bal, l] = await Promise.all([
      api.monthTotals(pf, period.to),
      api.balances(dayBefore),
      api.ledgerLines({ from: period.from, to: period.to, accounts: app.accounts.filter((a) => a.kind === "Expenses").map((a) => a.id) }),
    ]);
    totals = t;
    openingCash = [...cashIds].reduce((s, id) => s + (bal[id] ?? 0), 0);
    lines = l;
  }
  $effect(() => {
    void period.from;
    void period.to;
    void app.accounts;
    load();
  });

  const months = $derived(monthsBetween(period.from, period.to));
  const inPeriod = (m: string) => m >= period.from.slice(0, 7) && m <= period.to.slice(0, 7);

  function sumKind(kind: string, test: (m: string) => boolean) {
    const sign = kind === "Revenue" ? -1 : 1;
    return totals.filter((t) => kindOf(t.account_id) === kind && test(t.month)).reduce((s, t) => s + sign * t.amount, 0);
  }
  const prev = $derived(previous());
  const inPrev = (m: string) => m >= prev[0].slice(0, 7) && m <= prev[1].slice(0, 7);
  const income = $derived(sumKind("Revenue", inPeriod));
  const spending = $derived(sumKind("Expenses", inPeriod));
  const prevIncome = $derived(sumKind("Revenue", inPrev));
  const prevSpending = $derived(sumKind("Expenses", inPrev));
  const net = $derived(income - spending);

  const perMonth = $derived(
    months.map((m) => ({
      m,
      income: sumKind("Revenue", (x) => x === m),
      spending: sumKind("Expenses", (x) => x === m),
      cash: totals.filter((t) => t.month === m && cashIds.has(t.account_id)).reduce((s, t) => s + t.amount, 0),
    })),
  );
  const cashSeries = $derived.by(() => {
    let b = openingCash;
    return perMonth.map((p) => (b += p.cash));
  });

  // Top spending groups: children of the top-level Expenses account(s).
  const topCats = $derived.by(() => {
    const roll = rollup(app.tree, totals, new Set(months));
    const roots = app.tree.filter((n) => n.account.kind === "Expenses");
    const kids = roots.flatMap((r) => (r.children.length ? r.children : [r]));
    return kids
      .map((n) => ({ node: n, v: roll.get(n.account.id) ?? 0 }))
      .filter((x) => x.v > 0.004)
      .sort((a, b) => b.v - a.v);
  });

  const topPayees = $derived.by(() => {
    const m = new Map<string, { v: number; n: number }>();
    for (const l of lines) {
      const k = l.payee || "(no payee)";
      const e = m.get(k) ?? { v: 0, n: 0 };
      e.v += l.amount;
      e.n++;
      m.set(k, e);
    }
    return [...m.entries()].sort((a, b) => b[1].v - a[1].v).slice(0, 10);
  });

  const delta = (a: number, b: number) => (Math.abs(b) > 0.5 ? (a - b) / Math.abs(b) : null);

  function bars(t: Theme) {
    return {
      grid: { left: 8, right: 8, top: 36, bottom: 4, containLabel: true },
      legend: { top: 0, left: 0, textStyle: { color: t.text2 }, itemWidth: 12, itemHeight: 12, itemGap: 20, icon: "roundRect" },
      tooltip: {
        trigger: "axis",
        axisPointer: { type: "shadow", shadowStyle: { color: t.grid, opacity: 0.5 } },
        backgroundColor: t.surface,
        borderColor: t.border,
        textStyle: { color: t.text },
        valueFormatter: (v: number) => money(v),
      },
      xAxis: { type: "category", data: perMonth.map((p) => monthLabel(p.m)), axisLine: { lineStyle: { color: t.grid } }, axisTick: { show: false }, axisLabel: { color: t.text2 } },
      yAxis: { type: "value", splitLine: { lineStyle: { color: t.grid } }, axisLabel: { color: t.text3, formatter: (v: number) => money0(v) } },
      series: [
        { name: "Income", type: "bar", data: perMonth.map((p) => round(p.income)), itemStyle: { color: t.series[0], borderRadius: [4, 4, 0, 0] }, barMaxWidth: 22, barGap: "15%" },
        { name: "Spending", type: "bar", data: perMonth.map((p) => round(p.spending)), itemStyle: { color: t.series[1], borderRadius: [4, 4, 0, 0] }, barMaxWidth: 22 },
      ],
    };
  }

  function cashLine(t: Theme) {
    return {
      grid: { left: 8, right: 16, top: 12, bottom: 4, containLabel: true },
      tooltip: { trigger: "axis", backgroundColor: t.surface, borderColor: t.border, textStyle: { color: t.text }, valueFormatter: (v: number) => money(v) },
      xAxis: { type: "category", data: perMonth.map((p) => monthLabel(p.m)), boundaryGap: false, axisLine: { lineStyle: { color: t.grid } }, axisTick: { show: false }, axisLabel: { color: t.text2 } },
      yAxis: { type: "value", scale: true, splitLine: { lineStyle: { color: t.grid } }, axisLabel: { color: t.text3, formatter: (v: number) => money0(v) } },
      series: [{ name: "Cash at month end", type: "line", data: cashSeries.map(round), lineStyle: { width: 2, color: t.series[0] }, itemStyle: { color: t.series[0] }, symbolSize: 8, showSymbol: perMonth.length <= 18 }],
    };
  }

  const round = (v: number) => Math.round(v * 100) / 100;

  function openMonth(i: number) {
    const m = perMonth[i]?.m;
    if (!m) return;
    const next = addMonths(m + "-01", 1) + "-01";
    setRange(m + "-01", iso(new Date(new Date(next + "T00:00").getTime() - 86400000)));
  }

  function drill(id: number) {
    focus.account = id;
    go("explore");
  }
  const maxCat = $derived(topCats[0]?.v ?? 1);
  const noData = $derived(!totals.length);
</script>

<section class="view">
  <div class="view-head">
    <h1>Overview</h1>
    <span class="spacer"></span>
    <PeriodPicker />
  </div>

  {#if noData}
    <div class="empty card">
      <h2>No ledger data yet</h2>
      <p>Start Fahrenheit's API server, then press <b>Sync from Fahrenheit</b> in the sidebar to pull in your books for reporting.</p>
    </div>
  {:else}
    <div class="tiles">
      <div class="card tile">
        <h3>Income</h3>
        <div class="big">{money(income)}</div>
        {#if delta(income, prevIncome) != null}<div class="faint">{pct(delta(income, prevIncome)!)} vs previous period</div>{/if}
      </div>
      <div class="card tile">
        <h3>Spending</h3>
        <div class="big">{money(spending)}</div>
        {#if delta(spending, prevSpending) != null}<div class="faint">{pct(delta(spending, prevSpending)!)} vs previous period</div>{/if}
      </div>
      <div class="card tile">
        <h3>Net saved</h3>
        <div class="big" class:pos={net > 0}>{money(net)}</div>
        {#if income > 0}<div class="faint">{Math.round((net / income) * 100)}% of income</div>{/if}
      </div>
      <div class="card tile">
        <h3>Cash on hand</h3>
        <div class="big">{money(cashSeries.at(-1) ?? openingCash)}</div>
        <div class="faint">{cashIds.size} bank account{cashIds.size === 1 ? "" : "s"}</div>
      </div>
    </div>

    <div class="card pad">
      <div class="row"><h2>Income and spending by month</h2><span class="spacer"></span><span class="faint small">Click a month to focus on it</span></div>
      <Chart build={bars} height={280} onclick={(p) => openMonth(p.dataIndex)} />
    </div>

    <div class="cols">
      <div class="card pad">
        <div class="row"><h2>Where the money went</h2><span class="spacer"></span><button class="ghost" onclick={() => go("explore")}>Explore →</button></div>
        <div class="cats">
          {#each topCats.slice(0, 10) as c (c.node.account.id)}
            <button class="cat" onclick={() => drill(c.node.account.id)}>
              <span class="name">{c.node.account.name}</span>
              <span class="track"><span class="fill" style:width="{(c.v / maxCat) * 100}%"></span></span>
              <span class="num">{money(c.v)}</span>
              <span class="faint num share">{spending > 0 ? Math.round((c.v / spending) * 100) : 0}%</span>
            </button>
          {:else}
            <p class="faint">No spending in this period.</p>
          {/each}
        </div>
      </div>
      <div class="card pad">
        <h2>Top payees</h2>
        <table class="grid compact">
          <tbody>
            {#each topPayees as [name, e]}
              <tr><td>{name}</td><td class="faint num">{e.n}×</td><td class="num">{money(e.v)}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
    </div>

    <div class="card pad">
      <h2>Cash balance</h2>
      <Chart build={cashLine} height={220} />
    </div>
  {/if}
</section>

<style>
  .tiles {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 12px;
  }
  .tile {
    padding: 14px 16px;
  }
  .big {
    font-size: 26px;
    font-weight: 600;
    margin: 4px 0 2px;
  }
  .tile .faint {
    font-size: 12px;
  }
  .pad {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .small {
    font-size: 12px;
  }
  .cols {
    display: grid;
    grid-template-columns: 3fr 2fr;
    gap: 12px;
  }
  .cats {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .cat {
    display: grid;
    grid-template-columns: minmax(120px, 200px) 1fr 100px 44px;
    gap: 10px;
    align-items: center;
    border: none;
    background: none;
    padding: 6px 4px;
    text-align: left;
    border-radius: 6px;
  }
  .cat:hover {
    background: var(--surface-2);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .track {
    height: 10px;
    background: var(--surface-2);
    border-radius: 0 5px 5px 0;
  }
  .fill {
    display: block;
    height: 100%;
    background: var(--series-2);
    border-radius: 0 4px 4px 0;
  }
  .share {
    font-size: 12px;
  }
  .compact td {
    padding: 6px 4px;
  }
  .empty p {
    max-width: 460px;
    margin: 8px auto;
  }
</style>
