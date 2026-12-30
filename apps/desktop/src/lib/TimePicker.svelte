<script lang="ts">
  import { days, formatSendTime, presets, timeOn, times } from './sendLater';
  import { strings } from './strings';

  /** Times by name, and a day and time of the user's own. */
  let { onpick, button, note }: { onpick: (at: number) => void; button: string; note: string } = $props();

  // One moment for all of it, so that what shows is what is chosen.
  const now = new Date();
  const text = strings.sendLater;
  const named = presets(now);
  /** Today is not offered in the last minutes of the day. */
  const choice = days(now).filter((d) => d.days > 0 || times(now, 0).length > 0);
  let day = $state(1);
  let minutes = $state(8 * 60);
  const hours = $derived(times(now, day));

  function pickDay(to: number) {
    day = to;
    // The time may be over today.
    const left = times(now, to);
    if (!left.some((t) => t.minutes === minutes)) minutes = left[0].minutes;
  }

  function choose() {
    onpick(timeOn(now, day, minutes));
  }
</script>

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
  <button class="ok" onclick={choose}>{button}</button>
</div>
<p>{note}</p>

<style>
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
