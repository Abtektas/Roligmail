<script lang="ts">
  import { api, type Account } from '../api';
  import { loadAccounts } from '../accounts';
  import { strings } from '../strings';
  import Row from './Row.svelte';
  import type { PageProps } from './Settings.svelte';

  /** The other addresses one account sends from. */
  let { account, several, run }: { account: Account; several: boolean; run: PageProps['run'] } = $props();

  const text = strings.prefs;
  const suffix = $derived(several ? `, ${account.email}` : '');
  const id = $derived(`set-send-as-${account.number}`);
  let typed = $state('');

  const remove = (address: string) =>
    run(async () => {
      await api.removeSendAs(account.number, address);
      await loadAccounts();
    });

  function add(e: SubmitEvent) {
    e.preventDefault();
    if (typed.trim() === '') return;
    void run(async () => {
      await api.addSendAs(account.number, typed);
      typed = '';
      await loadAccounts();
    });
  }
</script>

<h2>{several ? text.sendAsOf(account.email) : text.sendAs}</h2>
{#each account.sendAs ?? [] as address (address)}
  <Row name={address}>
    <button class="plain" aria-label="{text.remove}: {address}{suffix}" onclick={() => remove(address)}>{text.remove}</button>
  </Row>
{/each}
<Row {id} name={text.addSendAs} note={text.sendAsNote}>
  <form onsubmit={add}>
    <input
      type="text"
      autocomplete="off"
      autocapitalize="off"
      spellcheck="false"
      placeholder={text.sendAsExample}
      aria-labelledby={id}
      bind:value={typed}
    />
    <button class="plain" aria-label="{text.add}: {text.addSendAs}{suffix}">{text.add}</button>
  </form>
</Row>

<style>
  form {
    display: flex;
    gap: 8px;
  }
  input {
    width: 240px;
    min-width: 0;
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
</style>
