<script lang="ts">
  import { openAccounts } from '../accounts';
  import { strings } from '../strings';
  import Pick from './Pick.svelte';
  import SavedTexts from './SavedTexts.svelte';
  import SendAs from './SendAs.svelte';
  import Senders from './Senders.svelte';
  import Signature from './Signature.svelte';
  import type { PageProps } from './Settings.svelte';

  let { settings, change, run }: PageProps = $props();

  const text = strings.prefs;
</script>

<Pick
  id="set-images"
  name={text.images}
  note={text.imagesNote}
  value={settings.alwaysShowImages ? 'always' : 'ask'}
  options={[
    ['ask', text.ask],
    ['always', text.always],
  ]}
  onpick={(images) => change({ alwaysShowImages: images === 'always' })}
/>
<Pick
  id="set-undo"
  name={text.undo}
  note={text.undoNote}
  value={settings.undoSendSecs}
  options={[5, 10, 20, 30].map((n) => [n, text.seconds(n)])}
  onpick={(undoSendSecs) => change({ undoSendSecs })}
/>

{#each $openAccounts as account (account.number)}
  <Signature {account} several={$openAccounts.length > 1} {run} />
{/each}

<SavedTexts {settings} {change} {run} />

{#each $openAccounts.filter((a) => a.labels) as account (account.number)}
  <SendAs {account} several={$openAccounts.length > 1} {run} />
{/each}

{#if !settings.alwaysShowImages}
  {#each $openAccounts as account (account.number)}
    <Senders {account} several={$openAccounts.length > 1} {run} />
  {/each}
{/if}
