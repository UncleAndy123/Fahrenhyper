<script lang="ts">
  import Chart, { type Theme } from "../lib/components/Chart.svelte";
  import PeriodPicker from "../lib/components/PeriodPicker.svelte";
  import { api, TABLE_NAMES, type LedgerLine, type MonthTotal } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import { creditNormal, descendants, label, rollup, type Node } from "../lib/accounts";
  import { money, money0, monthLabel, monthsBetween, pct, shortDate } from "../lib/format";
  import { focus, period, previous } from "../lib/period.svelte";

  let totals: MonthTotal[] = $state([]);
  let prevTotals: MonthTotal[] = $state([]);
  let lines: LedgerLine[] = $state([]);
  let current: number | null = $state(focus.account);
  let month: string | null = $state(focus.month);
  let search = $state("");
  let byPayee = $state(false);

  // Default to the top-level Expenses account.
  $effect(() => {
    if (current == null || !app.byId[current]) current = app.tree.find((n) => n.account.kind === "Expenses")?.account.id ?? app.tree[0]?.account.id ?? null;
  });

  const node = $derived(current == null ? undefined : app.flat.find((n) => n.account.id === current));
  const trail = $derived.by(() => {
    const out: Node[] = [];
    let a = node?.account;
    while (a) {
      const n = app.flat.find((x) => x.account.id === a!.id);
      if (n) out.unshift(n);
      a = app.byId[a.parent];
    }
    return out;
  });
  const sign = $derived(node && creditNormal(node.account.kind) ? -1 : 1);
  const months = $derived(monthsBetween(period.from, period.to).slice(-12));
  const allMonths = $derived(new Set(monthsBetween(period.from, period.to)));

  async function loadTotals() {
    const [pf, pt] = previous();
    [totals, prevTotals] = await Promise.all([api.monthTotals(period.from, period.to), api.monthTotals(pf, pt)]);
  }
  async function loadLines() {
    if (current == null) return;
    const ids = descendants(app.tree, current);
    const from = month ? `${month}-01` : period.from;
    const to = month ? `${month}-31` : period.to;
    lines = await api.ledgerLines({ from, to, accounts: ids, text: search });
  }
  $effect(() => {
    void period.from;
    void period.to;
    void app.accounts;
    loadTotals();
  });
  $effect(() => {
    void current;
    void month;
    void search;
    void period.from;
    void period.to;
    loadLines();
  });

  const roll = $derived(rollup(app.tree, totals, allMonths));
  const prevRoll = $derived(rollup(app.tree, prevTotals));
  const monthRolls = $derived(new Map(months.map((m) => [m, rollup(app.tree, totals, new Set([m]))])));
  const ownByMonth = (id: number, m: string) => sign * totals.filter((t) => t.account_id === id && t.month === m).reduce((s, t) => s + t.amount, 0);

  interface RowItem {
    id: number;
    name: string;
    hasKids: boolean;
    direct: boolean;
    total: number;
    prev: number;
    byMonth: number[];
  }
  const rows = $derived.by((): RowItem[] => {
    if (!node) return [];
    const kids: RowItem[] = node.children.map((c) => ({
      id: c.account.id,
      name: c.account.name || label(c.account),
      hasKids: c.children.length > 0,
      direct: false,
      total: roll.get(c.account.id) ?? 0,
      prev: prevRoll.get(c.account.id) ?? 0,
      byMonth: months.map((m) => monthRolls.get(m)?.get(c.account.id) ?? 0),
    }));
    const ownTotal = months.reduce((s, m) => s + ownByMonth(node.account.id, m), 0);
    const kidSum = kids.reduce((s, k) => s + k.total, 0);
    const own = (roll.get(node.account.id) ?? 0) - kidSum;
    if (Math.abs(own) > 0.004 || !kids.length) {
      kids.push({
        id: node.account.id,
        name: kids.length ? `${node.account.name} (direct)` : node.account.name,
        hasKids: false,
        direct: true,
        total: kids.length ? own : (roll.get(node.account.id) ?? ownTotal),
        prev: kids.length ? (prevRoll.get(node.account.id) ?? 0) - node.children.reduce((s, c) => s + (prevRoll.get(c.account.id) ?? 0), 0) : (prevRoll.get(node.account.id) ?? 0),
        byMonth: months.map((m) => ownByMonth(node.account.id, m)),
      });
    }
    return kids.filter((k) => Math.abs(k.total) > 0.004 || Math.abs(k.prev) > 0.004).sort((a, b) => b.total - a.total);
  });
  const total = $derived(roll.get(current ?? -1) ?? 0);
  const cellMax = $derived(Math.max(1, ...rows.flatMap((r) => r.byMonth.map(Math.abs))));

  // Stable colors: by position in the account's own child order, never by rank.
  const colorIndex = $derived(new Map(node?.children.map((c, i) => [c.account.id, i]) ?? []));

  function tree(t: Theme) {
    const positive = rows.filter((r) => r.total > 0.004);
    const shown = positive.slice(0, 8);
    const rest = positive.slice(8);
    const data = shown.map((r) => {
      const ci = colorIndex.get(r.id);
      return { name: r.name, value: Math.round(r.total * 100) / 100, id: String(r.id), itemStyle: { color: ci != null && ci < 8 ? t.series[ci] : t.text3 } };
    });
    if (rest.length) data.push({ name: `Other (${rest.length})`, value: Math.round(rest.reduce((s, r) => s + r.total, 0) * 100) / 100, id: "other", itemStyle: { color: t.text3 } });
    return {
      tooltip: { backgroundColor: t.surface, borderColor: t.border, textStyle: { color: t.text }, formatter: (p: { name: string; value: number }) => `${p.name}<br/><b>${money(p.value)}</b> · ${total ? Math.round((p.value / total) * 100) : 0}%` },
      series: [
        {
          type: "treemap",
          data,
          roam: false,
          nodeClick: false,
          breadcrumb: { show: false },
          left: 0,
          right: 0,
          top: 0,
          bottom: 0,
          itemStyle: { borderColor: t.surface, borderWidth: 2, gapWidth: 2, borderRadius: 4 },
          label: { show: true, color: "#fff", fontSize: 12, fontWeight: 600, lineHeight: 17, textBorderWidth: 0, overflow: "truncate", formatter: (p: { name: string; value: number }) => `${p.name}\n${money0(p.value)}` },
        },
      ],
    };
  }

  function into(r: RowItem) {
    if (r.hasKids) {
      current = r.id;
      month = null;
    } else {
      focus.account = r.id;
      lineAccount = r.id;
    }
  }
  let lineAccount: number | null = $state(null);
  $effect(() => {
    void current;
    lineAccount = null;
  });
  const shownLines = $derived(lineAccount == null ? lines : lines.filter((l) => l.account_id === lineAccount));
  const payeeGroups = $derived.by(() => {
    const m = new Map<string, { v: number; n: number; last: string }>();
    for (const l of shownLines) {
      const k = l.payee || "(no payee)";
      const e = m.get(k) ?? { v: 0, n: 0, last: "" };
      e.v += sign * l.amount;
      e.n++;
      if (l.date > e.last) e.last = l.date;
      m.set(k, e);
    }
    return [...m.entries()].sort((a, b) => b[1].v - a[1].v);
  });

  const heat = (v: number) => (v > 0 ? `color-mix(in srgb, var(--series-1) ${Math.round(8 + (v / cellMax) * 52)}%, transparent)` : "transparent");
</script>

<section class="view">
  <div class="view-head">
    <h1>Explore</h1>
    <div class="seg">
      {#each app.tree as r (r.account.id)}
        {#if ["Expenses", "Revenue", "Assets", "Liabilities"].includes(r.account.kind)}
          <button class:on={trail[0]?.account.id === r.account.id} onclick={() => ((current = r.account.id), (month = null))}>{r.account.name}</button>
        {/if}
      {/each}
    </div>
    <span class="spacer"></span>
    <PeriodPicker />
  </div>

  <nav class="crumbs row" aria-label="Account path">
    {#each trail as n, i (n.account.id)}
      {#if i}<span class="faint">›</span>{/if}
      <button class="ghost" class:here={n.account.id === current} onclick={() => ((current = n.account.id), (month = null))}>{n.account.name}</button>
    {/each}
    <span class="spacer"></span>
    <b class="total">{money(total)}</b>
    {#if Math.abs(prevRoll.get(current ?? -1) ?? 0) > 0.5}
      <span class="faint">{pct((total - (prevRoll.get(current ?? -1) ?? 0)) / Math.abs(prevRoll.get(current ?? -1) ?? 1))} vs previous period</span>
    {/if}
  </nav>

  {#if rows.some((r) => r.total > 0.004)}
    <div class="card pad"><Chart build={tree} height={240} onclick={(p) => { const r = rows.find((x) => String(x.id) === (p.data as { id: string }).id); if (r) into(r); }} /></div>
  {/if}

  <div class="card scroll">
    <table class="grid pivot">
      <thead>
        <tr>
          <th>Account</th>
          {#each months as m}<th class="num mcol" class:on={m === month}><button class="ghost th" onclick={() => (month = month === m ? null : m)}>{monthLabel(m)}</button></th>{/each}
          <th class="num">Total</th>
          <th class="num">Share</th>
          <th class="num">vs prev</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as r (r.id + (r.direct ? "d" : ""))}
          <tr class="clickable" class:on={lineAccount === r.id} onclick={() => into(r)}>
            <td>
              {#if colorIndex.get(r.id) != null && (colorIndex.get(r.id) ?? 9) < 8}<span class="swatch" style:background="var(--series-{(colorIndex.get(r.id) ?? 0) + 1})"></span>{/if}
              {r.name}{#if r.hasKids}<span class="faint"> ›</span>{/if}
            </td>
            {#each r.byMonth as v, i}
              <td class="num cell" style:background={heat(v)} onclick={(e) => { e.stopPropagation(); month = months[i]; lineAccount = r.direct || !r.hasKids ? r.id : null; if (r.hasKids) current = r.id; }}>{Math.abs(v) > 0.004 ? money0(v) : ""}</td>
            {/each}
            <td class="num"><b>{money(r.total)}</b></td>
            <td class="num faint">{total ? Math.round((r.total / total) * 100) : 0}%</td>
            <td class="num faint">{Math.abs(r.prev) > 0.5 ? pct((r.total - r.prev) / Math.abs(r.prev)) : "—"}</td>
          </tr>
        {:else}
          <tr><td colspan={months.length + 4} class="faint">No activity in this period.</td></tr>
        {/each}
      </tbody>
    </table>
  </div>

  <div class="card pad">
    <div class="row">
      <h2>
        Transactions{lineAccount != null ? ` · ${app.byId[lineAccount]?.name}` : ""}{month ? ` · ${monthLabel(month, true)}` : ""}
      </h2>
      {#if lineAccount != null || month}<button class="ghost" onclick={() => ((lineAccount = null), (month = null))}>Clear filter</button>{/if}
      <span class="spacer"></span>
      <div class="seg">
        <button class:on={!byPayee} onclick={() => (byPayee = false)}>List</button>
        <button class:on={byPayee} onclick={() => (byPayee = true)}>By payee</button>
      </div>
      <input placeholder="Search" bind:value={search} />
    </div>
    {#if byPayee}
      <table class="grid">
        <thead><tr><th>Payee</th><th class="num">Count</th><th>Last</th><th class="num">Total</th></tr></thead>
        <tbody>
          {#each payeeGroups as [name, e]}
            <tr class="clickable" onclick={() => ((search = name === "(no payee)" ? "" : name), (byPayee = false))}><td>{name}</td><td class="num">{e.n}</td><td>{shortDate(e.last)}</td><td class="num">{money(e.v)}</td></tr>
          {/each}
        </tbody>
      </table>
    {:else}
      <table class="grid">
        <thead><tr><th>Date</th><th>Payee</th><th>Account</th><th>From / to</th><th>Record</th><th class="num">Amount</th></tr></thead>
        <tbody>
          {#each shownLines.slice(0, 500) as l (l.src_table + "-" + l.src_id + "-" + l.account_id + l.amount)}
            <tr>
              <td class="nowrap">{shortDate(l.date)}</td>
              <td>{l.payee}{#if l.memo}<div class="faint small">{l.memo}</div>{/if}</td>
              <td>{app.byId[l.account_id]?.name}</td>
              <td class="faint">{l.counter.map((c) => app.byId[c]?.name ?? c).join(", ")}</td>
              <td class="faint nowrap">{TABLE_NAMES[l.src_table] ?? "Record"} #{l.src_id}</td>
              <td class="num">{money(sign * l.amount)}</td>
            </tr>
          {:else}
            <tr><td colspan="6" class="faint">No transactions.</td></tr>
          {/each}
        </tbody>
      </table>
      {#if shownLines.length > 500}<p class="faint">Showing 500 of {shownLines.length}. Narrow the period or search.</p>{/if}
    {/if}
  </div>
</section>

<style>
  .crumbs {
    flex-wrap: wrap;
    gap: 2px;
  }
  .crumbs button {
    padding: 3px 8px;
  }
  .crumbs .here {
    color: var(--text);
    font-weight: 600;
  }
  .total {
    font-size: 18px;
    margin-right: 8px;
  }
  .pad {
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .scroll {
    overflow-x: auto;
  }
  .pivot td.cell {
    font-size: 12px;
    cursor: pointer;
  }
  .pivot td.cell:hover {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  .mcol.on,
  tr.on td {
    background: var(--accent-soft);
  }
  .th {
    padding: 0;
    font-size: 12px;
    font-weight: 600;
  }
  .swatch {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 3px;
    margin-right: 6px;
  }
  .nowrap {
    white-space: nowrap;
  }
  .small {
    font-size: 11px;
  }
</style>
