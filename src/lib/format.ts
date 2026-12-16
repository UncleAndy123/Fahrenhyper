const usd = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });
const usd0 = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD", maximumFractionDigits: 0 });

export const money = (v: number) => usd.format(v);
export const money0 = (v: number) => usd0.format(v);

export const iso = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

export const today = () => iso(new Date());

export function addMonths(isoDate: string, n: number): string {
  const [y, m] = isoDate.split("-").map(Number);
  const d = new Date(y, m - 1 + n, 1);
  return iso(d).slice(0, 7);
}

/** Inclusive list of YYYY-MM between two ISO dates. */
export function monthsBetween(from: string, to: string): string[] {
  const out: string[] = [];
  let m = from.slice(0, 7);
  const end = to.slice(0, 7);
  while (m <= end && out.length < 240) {
    out.push(m);
    m = addMonths(m + "-01", 1);
  }
  return out;
}

export function monthLabel(ym: string, long = false): string {
  const [y, m] = ym.split("-").map(Number);
  return new Date(y, m - 1, 1).toLocaleDateString("en-US", long ? { month: "long", year: "numeric" } : { month: "short", year: "2-digit" });
}

export function shortDate(isoDate: string): string {
  const [y, m, d] = isoDate.split("-").map(Number);
  return new Date(y, m - 1, d).toLocaleDateString("en-US", { month: "short", day: "numeric", year: "numeric" });
}

export type Preset = "this-month" | "last-month" | "3m" | "ytd" | "12m" | "last-year" | "all" | "custom";

export const PRESETS: [Preset, string][] = [
  ["this-month", "This month"],
  ["last-month", "Last month"],
  ["3m", "3 months"],
  ["ytd", "Year to date"],
  ["12m", "12 months"],
  ["last-year", "Last year"],
  ["all", "All"],
];

export function presetRange(p: Preset, earliest = "2000-01-01"): [string, string] {
  const now = new Date();
  const y = now.getFullYear();
  const m = now.getMonth();
  const last = (yy: number, mm: number) => iso(new Date(yy, mm + 1, 0));
  switch (p) {
    case "this-month":
      return [iso(new Date(y, m, 1)), last(y, m)];
    case "last-month":
      return [iso(new Date(y, m - 1, 1)), last(y, m - 1)];
    case "3m":
      return [iso(new Date(y, m - 2, 1)), last(y, m)];
    case "ytd":
      return [`${y}-01-01`, last(y, m)];
    case "12m":
      return [iso(new Date(y, m - 11, 1)), last(y, m)];
    case "last-year":
      return [`${y - 1}-01-01`, `${y - 1}-12-31`];
    default:
      return [earliest, last(y, m)];
  }
}

/** Same-length period immediately before [from, to]. */
export function previousPeriod(from: string, to: string): [string, string] {
  const a = new Date(from + "T00:00");
  const b = new Date(to + "T00:00");
  const days = Math.round((b.getTime() - a.getTime()) / 86400000) + 1;
  const pb = new Date(a.getTime() - 86400000);
  const pa = new Date(pb.getTime() - (days - 1) * 86400000);
  return [iso(pa), iso(pb)];
}

export function pct(v: number): string {
  return `${v >= 0 ? "+" : ""}${Math.round(v * 100)}%`;
}
