<script lang="ts">
  import { strings } from './strings';
  import TimePicker from './TimePicker.svelte';

  let { onpick, onclose }: { onpick: (at: number) => void; onclose: () => void } = $props();

  const text = strings.sendLater;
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
<div class="later" role="dialog" aria-label={text.title} tabindex="-1" bind:this={root} {@attach focus} {onkeydown}>
  <TimePicker {onpick} button={text.schedule} note={text.note} />
</div>

<style>
  .later {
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
