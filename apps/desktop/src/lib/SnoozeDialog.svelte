<script lang="ts">
  import type { Mail } from './actions';
  import type { Id } from './api';
  import { snooze } from './snooze';
  import { strings } from './strings';
  import TimePicker from './TimePicker.svelte';

  let { mails, onsnoozed = () => {}, onclose }: { mails: Mail[]; onsnoozed?: (ids: Id[]) => void; onclose: () => void } = $props();

  const text = strings.snooze;

  const modal = (node: HTMLDialogElement) => node.showModal();

  // No view behind the dialog sees a key.
  $effect(() => {
    const stop = (e: KeyboardEvent) => e.stopPropagation();
    window.addEventListener('keydown', stop, true);
    return () => window.removeEventListener('keydown', stop, true);
  });

  async function pick(at: number) {
    // Taken now: the props are gone once it is closed.
    const [of, done] = [mails, onsnoozed];
    onclose();
    done(await snooze(of, at));
  }
</script>

<dialog aria-labelledby="snooze-title" {@attach modal} {onclose} onclick={(e) => e.target === e.currentTarget && e.currentTarget.close()}>
  <div>
    <h2 id="snooze-title">{text.title}</h2>
    <TimePicker onpick={pick} button={text.button} note={text.note} />
  </div>
</dialog>

<style>
  dialog {
    width: 350px;
    margin: auto;
    padding: 0;
    background: var(--bg);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 10px;
    font-size: 13.5px;
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.35);
  }
  div {
    padding: 14px 10px 8px;
  }
  h2 {
    margin: 0 10px 8px;
    font-size: 16px;
  }
</style>
