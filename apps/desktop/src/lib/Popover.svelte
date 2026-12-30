<script lang="ts">
  import type { Snippet } from 'svelte';

  /** Opens over the button beside it, in a parent with `position: relative`. */
  let { label, onclose, children }: { label: string; onclose: () => void; children: Snippet } = $props();

  let root = $state<HTMLDivElement>();

  function onpointerdown(e: PointerEvent) {
    // The button that opened it closes it by itself.
    if (!root?.parentElement?.contains(e.target as Node)) onclose();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key !== 'Escape') return;
    // Not for the composer behind, which would close.
    e.preventDefault();
    e.stopPropagation();
    onclose();
  }

  const focus = (node: HTMLElement) => node.focus();
</script>

<svelte:window {onpointerdown} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="popover" role="dialog" aria-label={label} tabindex="-1" bind:this={root} {@attach focus} {onkeydown}>
  {@render children()}
</div>

<style>
  .popover {
    position: absolute;
    left: 0;
    bottom: calc(100% + 6px);
    z-index: 5;
    width: 330px;
    padding: 6px;
    background: var(--bg);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 10px;
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.16);
    outline: none;
    font-size: 13.5px;
  }
</style>
