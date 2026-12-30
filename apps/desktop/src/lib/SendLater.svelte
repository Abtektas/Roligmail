<script lang="ts">
  import { days, formatSendTime, presets, timeOn, times } from './sendLater';
  import { strings } from './strings';

  let { onpick, onclose }: { onpick: (at: number) => void; onclose: () => void } = $props();

  // One moment for all of it, so that what shows is what is chosen.
  const now = new Date();
  const text = strings.sendLater;
  const named = presets(now);
  /** Today is not offered in the last minutes of the day. */
  const choice = days(now).filter((d) => d.days > 0 || times(now, 0).length > 0);
  let day = $state(1);
  let minutes = $state(8 * 60);
  const hours = $derived(times(now, day));

  let root = $state<HTMLDivElement>();

  function pickDay(to: number) {
    day = to;
    // The time may be over today.
    const left = times(now, to);
    if (!left.some((t) => t.minutes === minutes)) minutes = left[0].minutes;
  }

  function choose() {
    onpick(timeOn(now, day, minutes));
  }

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
  {#each named as p (p.at)}
    <button class="preset" onclick={() => onpick(p.at)}>
      <span>{p.label}</span><span class="when tabular">{formatSendTime(p.at, now)}</span>
    </button>
  {/each}
  <div class="own">
    <select aria-label={text.day} value={day} onchange={(e) => pickDay(Number(e.currentTarget.value))}>
      {#each choice as d (d.days)}<option value={d.days}>{d.label}</option>{/each}
    </select>
    <select aria-label={text.time} bind:value={minutes}>
      {#each hours as t (t.minutes)}<option value={t.minutes}>{t.label}</option>{/each}
    </select>
    <button class="ok" onclick={choose}>{text.schedule}</button>
  </div>
  <p>{text.note}</p>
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
  .preset {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
  }
  .preset:hover {
    background: var(--hover);
  }
  .preset span {
    white-space: nowrap;
  }
  .when {
    color: var(--mute);
  }
  .own {
    display: flex;
    gap: 6px;
    margin-top: 4px;
    padding: 8px 10px 4px;
    border-top: 1px solid var(--line);
  }
  select,
  .ok {
    min-width: 0;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--ink);
    padding: 3px 6px;
    font: inherit;
  }
  select:first-child {
    flex: 1;
  }
  .ok:hover {
    background: var(--hover);
  }
  p {
    margin: 0;
    padding: 4px 10px 6px;
    font-size: 12px;
    color: var(--mute);
  }
</style>
