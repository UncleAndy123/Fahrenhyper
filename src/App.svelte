<script lang="ts">
  import Inbox from "./views/Inbox.svelte";
  import Ready from "./views/Ready.svelte";
  import Imports from "./views/Imports.svelte";
  import Overview from "./views/Overview.svelte";
  import Explore from "./views/Explore.svelte";
  import Budget from "./views/Budget.svelte";
  import Plan from "./views/Plan.svelte";
  import Rules from "./views/Rules.svelte";
  import Settings from "./views/Settings.svelte";
  import { api } from "./lib/api";
  import { app, loadCounts, loadRefs, run, toast } from "./lib/store.svelte";
  import { period } from "./lib/period.svelte";

  type View = "inbox" | "ready" | "ignored" | "imports" | "overview" | "explore" | "budget" | "plan" | "rules" | "settings";
  let view: View = $state("inbox");
  let ready = $state(false);

  const nav: { group: string; items: [View, string][] }[] = [
    { group: "Review", items: [["inbox", "Inbox"], ["ready", "Ready to post"], ["ignored", "Ignored"], ["imports", "Imports"]] },
    { group: "Reports", items: [["overview", "Overview"], ["explore", "Explore"], ["budget", "Budget"], ["plan", "Plan"]] },
    { group: "Setup", items: [["rules", "Rules"], ["settings", "Settings"]] },
  ];

  $effect(() => {
    (async () => {
      await loadRefs();
      await loadCounts();
      const [first] = await api.ledgerRange();
      if (first) period.earliest = first;
      if (!app.settings.company) view = "settings";
      ready = true;
    })().catch((e) => toast(String(e), "bad"));
  });

  async function sync(full: boolean) {
    const r = await run(full ? "Full sync from Fahrenheit…" : "Syncing from Fahrenheit…", () => api.sync(full));
    if (r) {
      await loadRefs();
      const [first] = await api.ledgerRange();
      if (first) period.earliest = first;
      toast(`Synced ${r.accounts} accounts and ${r.records} records${r.removed ? `, removed ${r.removed} deleted lines` : ""}.`, "good");
      if (r.skipped.length) toast(`${r.skipped.length} record(s) skipped as incomplete: ${r.skipped.slice(0, 3).join("; ")}`, "bad");
      view = view; // re-render current view with fresh data
      reloadKey++;
    }
  }
  let reloadKey = $state(0);
</script>

<div class="shell">
  <nav class="side">
    <div class="brand row"><img src="/icon.svg" alt="" width="26" height="26" /> Fahrenhyper</div>
    {#each nav as g}
      <div class="group">{g.group}</div>
      {#each g.items as [id, text]}
        <button class="item" class:on={view === id} onclick={() => (view = id)}>
          <span>{text}</span>
          {#if id === "inbox" && app.counts.pending}<span class="badge">{app.counts.pending}</span>{/if}
          {#if id === "ready" && app.counts.approved}<span class="badge accent">{app.counts.approved}</span>{/if}
        </button>
      {/each}
    {/each}
    <span class="spacer"></span>
    <div class="conn">
      <div class="faint small">Books</div>
      <div class="company" title="Expected company name">{app.settings.company || "Not set"}</div>
      <button class="sync" onclick={() => sync(false)} disabled={!app.settings.company || !!app.busy}>Sync from Fahrenheit</button>
      <button class="ghost small" onclick={() => sync(true)} disabled={!app.settings.company || !!app.busy}>Full resync</button>
      {#if app.settings.last_sync}<div class="faint small">Last sync {app.settings.last_sync}</div>{/if}
    </div>
  </nav>

  <main>
    {#if ready}
      {#key reloadKey}
        {#if view === "inbox"}<Inbox show="pending" />
        {:else if view === "ignored"}<Inbox show="ignored" />
        {:else if view === "ready"}<Ready />
        {:else if view === "imports"}<Imports />
        {:else if view === "overview"}<Overview go={(v) => (view = v as View)} />
        {:else if view === "explore"}<Explore />
        {:else if view === "budget"}<Budget />
        {:else if view === "plan"}<Plan />
        {:else if view === "rules"}<Rules />
        {:else if view === "settings"}<Settings />
        {/if}
      {/key}
    {/if}
  </main>
</div>

{#if app.busy}<div class="busy card">{app.busy}</div>{/if}
<div class="toasts" aria-live="polite">
  {#each app.toasts as t (t.id)}
    <div class="toast card {t.tone}">{t.text}</div>
  {/each}
</div>

<style>
  .shell {
    display: flex;
    height: 100%;
  }
  .side {
    width: 210px;
    flex-shrink: 0;
    background: var(--surface);
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    padding: 14px 10px;
    gap: 2px;
    overflow: auto;
  }
  .brand {
    font-weight: 700;
    font-size: 16px;
    padding: 0 8px 12px;
  }
  .group {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-3);
    padding: 14px 10px 4px;
  }
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    border: none;
    background: none;
    padding: 7px 10px;
    border-radius: 6px;
    text-align: left;
    color: var(--text-2);
  }
  .item:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .item.on {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }
  .badge {
    font-size: 11px;
    background: var(--warn-soft);
    color: var(--warn);
    border-radius: 999px;
    padding: 0 7px;
    font-weight: 600;
  }
  .badge.accent {
    background: var(--accent-soft);
    color: var(--accent);
  }
  .conn {
    border-top: 1px solid var(--border);
    padding: 12px 8px 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .company {
    font-weight: 600;
    word-break: break-word;
  }
  .small {
    font-size: 11px;
  }
  main {
    flex: 1;
    min-width: 0;
    overflow: auto;
  }
  .busy {
    position: fixed;
    top: 14px;
    left: 50%;
    transform: translateX(-50%);
    padding: 8px 16px;
    z-index: 60;
    font-weight: 500;
  }
  .toasts {
    position: fixed;
    right: 16px;
    bottom: 16px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    z-index: 70;
    max-width: 440px;
  }
  .toast {
    padding: 10px 14px;
    border-left: 4px solid var(--accent);
  }
  .toast.good {
    border-left-color: var(--good);
  }
  .toast.bad {
    border-left-color: var(--bad);
  }
</style>
