<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Account } from '../api';
  import { loadAccounts } from '../accounts';
  import { createEditor } from '../editor';
  import { strings } from '../strings';
  import { showToast } from '../toast';
  import type { PageProps } from './Settings.svelte';

  /** What goes under the mails of one account. */
  let { account, several, run }: { account: Account; several: boolean; run: PageProps['run'] } = $props();

  const text = strings.prefs.signature;
  const name = $derived(several ? text.of(account.email) : text.title);
  let el = $state<HTMLDivElement>();
  // svelte-ignore state_referenced_locally
  let html = $state(account.signature ?? '');

  onMount(() => {
    if (!el) return;
    // In a mail, paragraphs have space between them; the lines of a signature do not.
    const lines = (typed: string) => typed.replaceAll('</p><p>', '<br>');
    // Pictures would need a file in every mail.
    const images = { url: () => null, paste: () => {} };
    const editor = createEditor(el, html, (typed, plain) => (html = plain.trim() ? lines(typed) : ''), images, name);
    return () => editor.destroy();
  });

  const save = () =>
    run(async () => {
      await api.setSignature(account.number, html);
      await loadAccounts();
      showToast(text.saved, null);
    });
</script>

<h2>{name}</h2>
<p>{text.note}</p>
<div class="editor" bind:this={el}></div>
<button class="plain" aria-label="{text.save}: {name}" disabled={html === (account.signature ?? '')} onclick={save}>{text.save}</button>

<style>
  p {
    margin: 4px 0 10px;
    color: var(--mute);
    font-size: 13px;
  }
  .editor {
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
    font-size: 14px;
  }
  .editor :global(.editor-body) {
    min-height: 72px;
    max-height: 240px;
    overflow-y: auto;
    padding: 10px 12px;
    outline: none;
  }
  .editor:focus-within {
    border-color: var(--acc);
  }
  .editor :global(p) {
    margin: 0;
  }
  .plain {
    height: 32px;
    margin: 8px 0 12px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
  .plain:hover:not(:disabled) {
    background: var(--hover);
  }
</style>
