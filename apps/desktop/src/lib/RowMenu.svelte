<script lang="ts">
  import type { ActionName } from './api';
  import { strings } from './strings';

  let {
    x,
    y,
    actions,
    onpick,
    onlabel,
    onclose,
  }: {
    x: number;
    y: number;
    actions: ActionName[];
    onpick: (a: ActionName) => void;
    /** Chooses a label; without it there is no such entry. */
    onlabel?: () => void;
    onclose: () => void;
  } = $props();

  let menu = $state<HTMLDivElement | null>(null);

  // Keep the menu inside the window.
  const left = $derived(menu ? Math.max(4, Math.min(x, window.innerWidth - menu.offsetWidth - 4)) : x);
  const top = $derived(menu ? Math.max(4, Math.min(y, window.innerHeight - menu.offsetHeight - 4)) : y);

  function onpointerdown(e: PointerEvent) {
    if (!menu?.contains(e.target as Node)) onclose();
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    }
  }
</script>

<svelte:window {onpointerdown} onkeydowncapture={onkeydown} onblur={onclose} onwheel={onclose} />
<svelte:document onscrollcapture={onclose} />

<div class="menu" role="menu" bind:this={menu} style:left="{left}px" style:top="{top}px">
  {#each actions as a (a)}
    <button role="menuitem" class={{ danger: a === 'delete_forever' }} onclick={() => onpick(a)}>
      {strings.actionTips[a]}
    </button>
  {/each}
  {#if onlabel}<button role="menuitem" onclick={onlabel}>{strings.labels.set}</button>{/if}
</div>

<style>
  .menu {
    position: fixed;
    z-index: 50;
    min-width: 180px;
    padding: 4px;
    background: var(--bg);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.16);
  }
  button {
    display: block;
    width: 100%;
    text-align: left;
    border: 0;
    background: transparent;
    padding: 7px 12px;
    border-radius: 5px;
    color: var(--ink);
  }
  button:hover {
    background: var(--hover);
  }
  .danger {
    color: var(--warn);
  }
</style>
