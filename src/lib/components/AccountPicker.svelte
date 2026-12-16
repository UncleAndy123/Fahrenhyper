<script lang="ts">
  import { app } from "../store.svelte";
  import { label } from "../accounts";
  import CreateAccount from "./CreateAccount.svelte";

  let {
    value = $bindable(null),
    kinds = [],
    exclude = [],
    placeholder = "Choose account…",
    allowCreate = true,
    onchange,
  }: {
    value: number | null;
    kinds?: string[];
    exclude?: number[];
    placeholder?: string;
    allowCreate?: boolean;
    onchange?: (id: number | null) => void;
  } = $props();

  let open = $state(false);
  let query = $state("");
  let active = $state(0);
  let creating = $state(false);
  let input: HTMLInputElement | undefined = $state();

  const options = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return app.flat.filter(
      (n) =>
        (kinds.length === 0 || kinds.includes(n.account.kind)) &&
        !exclude.includes(n.account.id) &&
        (!q || n.path.toLowerCase().includes(q) || n.account.number.includes(q)),
    );
  });

  function pick(id: number | null) {
    value = id;
    open = false;
    query = "";
    onchange?.(id);
  }

  function key(e: KeyboardEvent) {
    if (e.key === "ArrowDown") {
      open = true;
      active = Math.min(active + 1, options.length - (allowCreate ? 0 : 1));
      e.preventDefault();
    } else if (e.key === "ArrowUp") {
      active = Math.max(active - 1, 0);
      e.preventDefault();
    } else if (e.key === "Enter" && open) {
      e.preventDefault();
      e.stopPropagation();
      if (active < options.length) pick(options[active].account.id);
      else if (allowCreate) creating = true;
    } else if (e.key === "Escape" && open) {
      e.stopPropagation();
      open = false;
      query = "";
    }
    e.stopPropagation();
  }
</script>

<div class="picker">
  <input
    bind:this={input}
    value={open ? query : value != null ? label(app.byId[value]) : ""}
    {placeholder}
    class:unset={value == null}
    oninput={(e) => {
      query = e.currentTarget.value;
      open = true;
      active = 0;
    }}
    onfocus={() => {
      open = true;
      query = "";
      active = Math.max(0, options.findIndex((o) => o.account.id === value));
    }}
    onblur={() => setTimeout(() => (open = false), 150)}
    onkeydown={key}
  />
  {#if open}
    <ul class="list card" role="listbox">
      {#each options as n, i (n.account.id)}
        <li
          role="option"
          aria-selected={n.account.id === value}
          class:active={i === active}
          style:padding-left="{10 + (query ? 0 : n.depth * 14)}px"
          onmousedown={(e) => {
            e.preventDefault();
            pick(n.account.id);
          }}
        >
          {#if query}<span class="faint">{n.path.split(" › ").slice(0, -1).join(" › ")}{n.depth ? " › " : ""}</span>{/if}<b>{n.account.name || "(unnamed)"}</b>
          <span class="faint">{n.account.number}</span>
          <span class="kind">{n.account.kind}</span>
        </li>
      {:else}
        <li class="faint">No matching account</li>
      {/each}
      {#if allowCreate}
        <li
          role="option"
          aria-selected="false"
          class="create"
          class:active={active === options.length}
          onmousedown={(e) => {
            e.preventDefault();
            creating = true;
          }}
        >
          + Create account{query ? ` "${query}"` : ""}…
        </li>
      {/if}
    </ul>
  {/if}
</div>

{#if creating}
  <CreateAccount
    initialName={query}
    initialKind={kinds[0] ?? "Expenses"}
    onclose={() => (creating = false)}
    oncreated={(id) => {
      creating = false;
      pick(id);
    }}
  />
{/if}

<style>
  .picker {
    position: relative;
    min-width: 0;
  }
  input {
    width: 100%;
  }
  input.unset {
    border-color: var(--warn);
    background: var(--warn-soft);
  }
  .list {
    position: absolute;
    z-index: 30;
    left: 0;
    top: calc(100% + 2px);
    min-width: 100%;
    width: max-content;
    max-width: 480px;
    max-height: 320px;
    overflow: auto;
    margin: 0;
    padding: 4px 0;
    list-style: none;
  }
  li {
    padding: 5px 10px;
    display: flex;
    gap: 6px;
    align-items: baseline;
    cursor: pointer;
    white-space: nowrap;
  }
  li.active,
  li:hover {
    background: var(--accent-soft);
  }
  .kind {
    margin-left: auto;
    padding-left: 12px;
    font-size: 11px;
    color: var(--text-3);
  }
  .create {
    color: var(--accent);
    border-top: 1px solid var(--border);
    margin-top: 4px;
    padding-top: 8px;
  }
</style>
