<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type SavedText } from './api';
  import Popover from './Popover.svelte';
  import { withText } from './savedTexts';
  import { strings } from './strings';
  import { showToast } from './toast';

  let {
    selection,
    current,
    onpick,
    onclose,
  }: {
    /** Part of the mail is selected: only that is saved. */
    selection: boolean;
    /** What would be saved. */
    current: () => string;
    onpick: (html: string) => void;
    onclose: () => void;
  } = $props();

  const text = strings.savedTexts;
  let list = $state<SavedText[] | null>(null);
  let name = $state('');
  let problem = $state('');

  const read = async () => (await api.settings())[0].savedTexts;
  onMount(() => {
    read().then(
      (l) => (list = l),
      (e) => (problem = String(e)),
    );
  });

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim()) return;
    try {
      // Another window part can have saved one meanwhile.
      await api.changeSettings({ savedTexts: withText(await read(), null, name, current()) });
      showToast(text.saved, null);
      onclose();
    } catch (e) {
      problem = String(e);
    }
  }
</script>

<Popover label={text.title} {onclose}>
  {#if list?.length}
    <ul>
      {#each list as t (t.name)}
        <li><button class="text" onclick={() => onpick(t.html)}>{t.name}</button></li>
      {/each}
    </ul>
  {:else if list}
    <p>{text.none}</p>
  {/if}
  <form onsubmit={save}>
    <label for="saved-text-name">{selection ? text.saveSelection : text.saveThis}</label>
    <div>
      <input id="saved-text-name" autocomplete="off" placeholder={text.name} bind:value={name} />
      <button class="save" aria-disabled={!name.trim()}>{text.save}</button>
    </div>
    {#if problem}<p class="warn" role="alert">{problem}</p>{/if}
  </form>
</Popover>

<style>
  ul {
    max-height: 220px;
    overflow-y: auto;
    margin: 0 0 6px;
    padding: 0;
    list-style: none;
  }
  .text {
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--ink);
    font: inherit;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .text:hover {
    background: var(--hover);
  }
  p {
    margin: 6px 10px 10px;
    color: var(--ink2);
    font-size: 12.5px;
  }
  form {
    padding: 8px 10px 6px;
    border-top: 1px solid var(--line);
  }
  label {
    color: var(--ink2);
    font-size: 12.5px;
  }
  form div {
    display: flex;
    gap: 6px;
    margin-top: 5px;
  }
  form p {
    margin: 6px 0 0;
  }
  .warn {
    color: var(--warn);
  }
  input,
  .save {
    height: 28px;
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    padding: 0 8px;
  }
  input {
    flex: 1;
    min-width: 0;
  }
  .save[aria-disabled='true'] {
    opacity: 0.6;
  }
  .text:focus-visible,
  input:focus-visible,
  .save:focus-visible {
    outline: 2px solid var(--acc);
    outline-offset: -1px;
  }
</style>
