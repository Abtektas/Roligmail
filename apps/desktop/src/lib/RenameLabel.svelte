<script lang="ts">
  import { api, type AccountNo } from './api';
  import { reason, wording } from './labels';
  import { strings } from './strings';

  let { account, labels, name, ondone, onclose }: { account: AccountNo; /** Not folders. */ labels: boolean; name: string; ondone: (name: string) => void; onclose: () => void } = $props();

  const text = strings.labels;
  const own = $derived(wording(labels));
  // The name that it had: the field starts with it.
  // svelte-ignore state_referenced_locally
  let to = $state(name);
  let busy = $state(false);
  let problem = $state('');

  function modal(node: HTMLDialogElement) {
    node.showModal();
    node.querySelector('input')?.select();
  }

  // No view behind the dialog sees a key.
  $effect(() => {
    const stop = (e: KeyboardEvent) => e.stopPropagation();
    window.addEventListener('keydown', stop, true);
    return () => window.removeEventListener('keydown', stop, true);
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy || !to.trim()) return;
    busy = true;
    problem = '';
    try {
      ondone(await api.renameLabel(account, name, to));
    } catch (e) {
      problem = reason(e);
      busy = false;
    }
  }
</script>

<dialog aria-labelledby="rename-title" {@attach modal} {onclose}>
  <form onsubmit={submit}>
    <h2 id="rename-title">{own.renameTitle}</h2>
    <label>
      {text.name}
      <input autocomplete="off" spellcheck="false" bind:value={to} />
    </label>
    {#if problem}<p class="warn" role="alert">{problem}</p>{:else}<p>{own.nameNote}</p>{/if}
    <div class="row">
      <button type="button" onclick={(e) => e.currentTarget.closest('dialog')?.close()}>{strings.cancel}</button>
      <button class="ok" aria-disabled={busy || !to.trim()}>{text.save}</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: 360px;
    margin: auto;
    padding: 18px 20px;
    background: var(--bg);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 10px;
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.35);
  }
  h2 {
    margin: 0 0 10px;
    font-size: 16px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 13px;
    color: var(--ink2);
  }
  input {
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 8px 10px;
    background: var(--field);
    color: var(--ink);
    font: inherit;
    font-size: 14px;
  }
  input:focus-visible,
  button:focus-visible {
    outline: 2px solid var(--acc);
    outline-offset: 1px;
  }
  p {
    margin: 8px 0 16px;
    font-size: 13px;
    color: var(--mute);
  }
  .warn {
    color: var(--warn);
  }
  .row {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  button {
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--ink);
    padding: 4px 12px;
    font: inherit;
  }
  .ok {
    border-color: transparent;
    background: var(--acc);
    color: var(--onacc);
  }
  .ok[aria-disabled='true'] {
    opacity: 0.6;
  }
</style>
