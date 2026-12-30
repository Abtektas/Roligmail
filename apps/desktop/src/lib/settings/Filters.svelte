<script lang="ts">
  import { openAccounts } from '../accounts';
  import FiltersOf from './FiltersOf.svelte';
  import type { PageProps } from './Settings.svelte';

  let { run }: PageProps = $props();
</script>

{#each $openAccounts as account (account.number)}
  <FiltersOf {account} several={$openAccounts.length > 1} {run} />
{/each}
