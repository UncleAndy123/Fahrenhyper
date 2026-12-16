<script lang="ts">
  import { PRESETS } from "../format";
  import { period, setPreset, setRange } from "../period.svelte";
</script>

<div class="row period">
  <select value={period.preset} onchange={(e) => setPreset(e.currentTarget.value as never)} aria-label="Period">
    {#each PRESETS as [k, l]}<option value={k}>{l}</option>{/each}
    <option value="custom">Custom</option>
  </select>
  <input type="date" value={period.from} aria-label="From" onchange={(e) => setRange(e.currentTarget.value, period.to)} />
  <span class="faint">–</span>
  <input type="date" value={period.to} aria-label="To" onchange={(e) => setRange(period.from, e.currentTarget.value)} />
</div>

<style>
  .period {
    gap: 6px;
  }
  input {
    width: 140px;
  }
</style>
