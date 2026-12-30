<script lang="ts">
  import type { ActionName } from './api';
  import { COLOURS, type Colour } from './labelColours';
  import { strings } from './strings';

  interface Entry {
    title: string;
    danger?: boolean;
    run: () => void;
  }

  let {
    x,
    y,
    actions = [],
    onpick = () => {},
    more = [],
    colour,
    onclose,
  }: {
    x: number;
    y: number;
    actions?: ActionName[];
    onpick?: (a: ActionName) => void;
    /** Entries below the actions. */
    more?: Entry[];
    /** A choice of colours at the end. */
    colour?: { now: string | undefined; pick: (c: Colour | null) => void };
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
  {#each more as entry (entry.title)}
    <button role="menuitem" class={{ danger: entry.danger }} onclick={entry.run}>{entry.title}</button>
  {/each}
  {#if colour}
    {const { now, pick } = $derived(colour)}
    <div class="colours" role="group" aria-label={strings.colours.title}>
      {#each [null, ...(Object.keys(COLOURS) as Colour[])] as c (c)}
        {const name = $derived(c ? strings.colours.names[c] : strings.colours.none)}
        <button
          class={{ none: !c }}
          role="menuitemradio"
          aria-checked={now === (c ? COLOURS[c] : undefined)}
          aria-label={name}
          title={name}
          style:--c={c ? COLOURS[c] : null}
          onclick={() => pick(c)}
        ></button>
      {/each}
    </div>
  {/if}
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
  .colours {
    display: flex;
    gap: 4px;
    margin-top: 4px;
    padding: 8px 10px 6px;
    border-top: 1px solid var(--line);
  }
  .colours button {
    width: 18px;
    height: 18px;
    padding: 0;
    border-radius: 50%;
    background: var(--c);
  }
  .colours .none {
    border: 1px solid var(--mute);
  }
  .colours button[aria-checked='true'] {
    outline: 2px solid var(--ink);
    outline-offset: 1px;
  }
  .danger {
    color: var(--warn);
  }
</style>
