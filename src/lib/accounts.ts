import type { Account, MonthTotal } from "./api";

export interface Node {
  account: Account;
  depth: number;
  children: Node[];
  path: string;
}

export const KIND_ORDER = ["Assets", "Liabilities", "Equity", "Revenue", "Expenses", "Nonposting"];

export function label(a: Account | undefined): string {
  if (!a) return "—";
  return a.number ? `${a.number} · ${a.name || "(unnamed)"}` : a.name || `#${a.id}`;
}

/** Builds the chart-of-accounts tree in Fahrenheit order. */
export function buildTree(accounts: Account[]): Node[] {
  const byId = new Map(accounts.map((a) => [a.id, a]));
  const kids = new Map<number, Account[]>();
  for (const a of accounts) {
    const p = byId.has(a.parent) && a.parent !== a.id ? a.parent : -1;
    kids.set(p, [...(kids.get(p) ?? []), a]);
  }
  const sort = (v: Account[]) =>
    v.sort((x, y) => KIND_ORDER.indexOf(x.kind) - KIND_ORDER.indexOf(y.kind) || x.number.localeCompare(y.number) || x.name.localeCompare(y.name));
  const make = (a: Account, depth: number, path: string): Node => {
    const p = path ? `${path} › ${a.name}` : a.name;
    return { account: a, depth, path: p, children: sort(kids.get(a.id) ?? []).map((c) => make(c, depth + 1, p)) };
  };
  return sort(kids.get(-1) ?? []).map((a) => make(a, 0, ""));
}

export function flatten(nodes: Node[]): Node[] {
  return nodes.flatMap((n) => [n, ...flatten(n.children)]);
}

/** Every account id under (and including) the given one. */
export function descendants(nodes: Node[], id: number): number[] {
  const find = (ns: Node[]): Node | undefined => {
    for (const n of ns) {
      if (n.account.id === id) return n;
      const f = find(n.children);
      if (f) return f;
    }
  };
  const n = find(nodes);
  return n ? flatten([n]).map((x) => x.account.id) : [id];
}

/**
 * Sums month totals per account and rolls them up to parents.
 * Returns natural-sign values: expenses and assets positive as debits,
 * revenue/liabilities/equity flipped so "more income" is positive.
 */
export function rollup(nodes: Node[], totals: MonthTotal[], months?: Set<string>): Map<number, number> {
  const own = new Map<number, number>();
  for (const t of totals) if (!months || months.has(t.month)) own.set(t.account_id, (own.get(t.account_id) ?? 0) + t.amount);
  const out = new Map<number, number>();
  const walk = (n: Node): number => {
    const v = (own.get(n.account.id) ?? 0) + n.children.reduce((s, c) => s + walk(c), 0);
    out.set(n.account.id, v);
    return v;
  };
  nodes.forEach(walk);
  for (const n of flatten(nodes)) if (creditNormal(n.account.kind)) out.set(n.account.id, -(out.get(n.account.id) ?? 0));
  return out;
}

export function creditNormal(kind: string): boolean {
  return kind === "Revenue" || kind === "Liabilities" || kind === "Equity";
}
