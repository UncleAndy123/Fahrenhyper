<script lang="ts">
  import type { Snippet } from "svelte";

  let { title, onclose, children, footer, width = 480 }: { title: string; onclose: () => void; children: Snippet; footer?: Snippet; width?: number } = $props();

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={key} />

<div class="backdrop" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="modal card" role="dialog" aria-modal="true" aria-label={title} style:width="{width}px">
    <header class="row">
      <h2>{title}</h2>
      <span class="spacer"></span>
      <button class="ghost" aria-label="Close" onclick={onclose}>✕</button>
    </header>
    <div class="body">{@render children()}</div>
    {#if footer}<footer class="row">{@render footer()}</footer>{/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.35);
    display: grid;
    place-items: center;
    z-index: 50;
  }
  .modal {
    max-width: calc(100vw - 40px);
    max-height: calc(100vh - 40px);
    display: flex;
    flex-direction: column;
  }
  header {
    padding: 14px 16px 8px;
  }
  .body {
    padding: 8px 16px 16px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  footer {
    padding: 12px 16px;
    border-top: 1px solid var(--border);
    justify-content: flex-end;
  }
</style>
