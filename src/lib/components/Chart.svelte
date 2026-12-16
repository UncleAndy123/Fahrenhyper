<script lang="ts" module>
  import * as echarts from "echarts/core";
  import { BarChart, LineChart, TreemapChart } from "echarts/charts";
  import { GridComponent, TooltipComponent, LegendComponent, MarkLineComponent, MarkPointComponent } from "echarts/components";
  import { SVGRenderer } from "echarts/renderers";

  echarts.use([BarChart, LineChart, TreemapChart, GridComponent, TooltipComponent, LegendComponent, MarkLineComponent, MarkPointComponent, SVGRenderer]);

  export interface Theme {
    text: string;
    text2: string;
    text3: string;
    grid: string;
    surface: string;
    border: string;
    series: string[];
    good: string;
    bad: string;
  }

  /** Reads the active (light or dark) palette from CSS custom properties. */
  export function readTheme(): Theme {
    const s = getComputedStyle(document.documentElement);
    const v = (n: string) => s.getPropertyValue(n).trim();
    return {
      text: v("--text"),
      text2: v("--text-2"),
      text3: v("--text-3"),
      grid: v("--grid"),
      surface: v("--surface"),
      border: v("--border"),
      series: [1, 2, 3, 4, 5, 6, 7, 8].map((i) => v(`--series-${i}`)),
      good: v("--good"),
      bad: v("--bad"),
    };
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";

  let {
    build,
    height = 280,
    onclick,
  }: {
    build: (t: Theme) => echarts.EChartsCoreOption;
    height?: number;
    onclick?: (p: { name: string; data: unknown; seriesName?: string; dataIndex: number }) => void;
  } = $props();

  let el: HTMLDivElement;
  let chart: echarts.ECharts | undefined;
  let scheme = $state(0);

  onMount(() => {
    chart = echarts.init(el, undefined, { renderer: "svg" });
    chart.on("click", (p) => onclick?.(p as never));
    const ro = new ResizeObserver(() => chart?.resize());
    ro.observe(el);
    const mq = matchMedia("(prefers-color-scheme: dark)");
    const flip = () => scheme++;
    mq.addEventListener("change", flip);
    return () => {
      ro.disconnect();
      mq.removeEventListener("change", flip);
      chart?.dispose();
    };
  });

  $effect(() => {
    void scheme;
    const opt = build(readTheme());
    chart?.setOption({ animationDuration: 250, textStyle: { fontFamily: "inherit" }, ...opt }, true);
  });
</script>

<div bind:this={el} style:height="{height}px" class="chart"></div>

<style>
  .chart {
    width: 100%;
  }
</style>
