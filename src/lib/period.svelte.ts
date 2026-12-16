import { presetRange, previousPeriod, type Preset } from "./format";

/** Shared report period, so moving between report views keeps the selection. */
export const period = $state({
  preset: "12m" as Preset,
  from: presetRange("12m")[0],
  to: presetRange("12m")[1],
  earliest: "2000-01-01",
});

export function setPreset(p: Preset) {
  period.preset = p;
  if (p !== "custom") [period.from, period.to] = presetRange(p, period.earliest);
}

export function setRange(from: string, to: string) {
  period.preset = "custom";
  period.from = from;
  period.to = to;
}

export const previous = () => previousPeriod(period.from, period.to);

/** Drilldown target shared between Overview and Explore. */
export const focus = $state({ account: null as number | null, month: null as string | null });
