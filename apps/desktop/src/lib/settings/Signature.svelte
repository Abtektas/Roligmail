<script lang="ts">
  import { api, type Account } from '../api';
  import { loadAccounts } from '../accounts';
  import { strings } from '../strings';
  import { showToast } from '../toast';
  import type { PageProps } from './Settings.svelte';
  import TextEditor from './TextEditor.svelte';

  /** What goes under the mails of one account. */
  let { account, several, run }: { account: Account; several: boolean; run: PageProps['run'] } = $props();

  const text = strings.prefs.signature;
  const name = $derived(several ? text.of(account.email) : text.title);
  // svelte-ignore state_referenced_locally
  let html = $state(account.signature ?? '');

  // In a mail, paragraphs have space between them; the lines of a signature do not.
  const lines = (typed: string) => typed.replaceAll('</p><p>', '<br>');

  const save = () =>
    run(async () => {
      await api.setSignature(account.number, html);
      await loadAccounts();
      showToast(text.saved, null);
    });
</script>

<h2>{name}</h2>
<p>{text.note}</p>
<TextEditor {html} label={name} onchange={(typed, plain) => (html = plain.trim() ? lines(typed) : '')} />
<button class="plain" aria-label="{text.save}: {name}" disabled={html === (account.signature ?? '')} onclick={save}>{text.save}</button>

<style>
  p {
    margin: 4px 0 10px;
    color: var(--mute);
    font-size: 13px;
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
