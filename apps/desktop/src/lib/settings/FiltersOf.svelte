<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Account, type Filter } from '../api';
  import { newFilter } from '../newFilter';
  import { showToast } from '../toast';
  import { strings } from '../strings';
  import Row from './Row.svelte';
  import type { PageProps } from './Settings.svelte';

  /** The filters of one account, and a form for a new or a changed one. */
  let { account, several, run }: { account: Account; several: boolean; run: PageProps['run'] } = $props();

  const text = strings.prefs.filters;
  const id = $derived(`filter-${account.number}`);
  const empty: Filter = { id: 0, from: '', to: '', subject: '', text: '', label: '', archive: false, read: false, star: false };
  const conditions = ['from', 'to', 'subject', 'text'] as const;

  let filters = $state<Filter[]>([]);
  let names = $state.raw<string[]>([]);
  let form = $state<Filter>({ ...empty });
  let saving = $state(false);
  // At Microsoft a folder takes the mail out of the Inbox by itself.
  const actions = $derived(account.labels || !form.label.trim() ? (['archive', 'read', 'star'] as const) : (['read', 'star'] as const));

  let first = $state<HTMLElement | null>(null);
  $effect(() => {
    if ($newFilter?.account !== account.number) return;
    form = { ...empty, from: $newFilter.from };
    newFilter.set(null);
    first?.querySelector('input')?.focus();
  });

  const load = async () => void (filters = await api.filters(account.number));
  onMount(() => {
    void run(load);
    const known = account.labels ? api.labels(account.number) : api.folders(account.number).catch(() => api.labels(account.number));
    void known.then(
      (all) => (names = all),
      () => {},
    );
  });

  const when = (f: Filter) => text.when(conditions.filter((c) => f[c]).map((c) => [text[c], f[c]]));
  const then = (f: Filter) =>
    [f.label && (account.labels ? text.then.label(f.label) : text.then.folder(f.label)), f.archive && text.archive, f.read && text.read, f.star && text.star]
      .filter(Boolean)
      .join(', ');

  async function save(e: SubmitEvent) {
    e.preventDefault();
    if (saving) return;
    saving = true;
    await run(async () => {
      const filter = $state.snapshot(form);
      // A folder has to be there before mail can go to it.
      if (!account.labels && filter.label.trim()) filter.label = await api.createFolder(account.number, filter.label);
      await api.saveFilter(account.number, filter);
      form = { ...empty };
      await load();
    });
    saving = false;
  }

  const sort = (f: Filter) =>
    run(async () => {
      saving = true;
      try {
        const [token, mails] = await api.runFilter(account.number, f.id);
        showToast(mails ? text.sorted(mails) : text.nothing, mails ? token : null, { ms: mails ? 15_000 : undefined });
      } finally {
        saving = false;
      }
    });

  const remove = (f: Filter) =>
    run(async () => {
      await api.removeFilter(account.number, f.id);
      if (form.id === f.id) form = { ...empty };
      await load();
    });
</script>

<h2>{several ? text.of(account.email) : text.title}</h2>
<p>{text.note}</p>
{#each filters as f (f.id)}
  <Row name={when(f)} note={then(f)}>
    <button class="plain" aria-label="{text.sort}: {when(f)}" disabled={saving} onclick={() => sort(f)}>{text.sort}</button>
    <button class="plain" aria-label="{text.edit}: {when(f)}" onclick={() => (form = { ...f })}>{text.edit}</button>
    <button class="plain" aria-label="{strings.prefs.remove}: {when(f)}" onclick={() => remove(f)}>{strings.prefs.remove}</button>
  </Row>
{:else}
  <Row name={text.none} />
{/each}

<form onsubmit={save} aria-labelledby={id}>
  <h3 {id}>{form.id ? text.change : text.add}</h3>
  <div class="fields" bind:this={first}>
    {#each conditions as c (c)}
      <label>{text[c]}<input type="text" autocomplete="off" autocapitalize="off" spellcheck="false" aria-describedby="{id}-words" bind:value={form[c]} /></label>
    {/each}
    <label>
      {account.labels ? text.label : text.folder}
      <input type="text" autocomplete="off" autocapitalize="off" spellcheck="false" list="{id}-names" bind:value={form.label} />
    </label>
    <datalist id="{id}-names">
      {#each names as name (name)}<option value={name}></option>{/each}
    </datalist>
  </div>
  <p id="{id}-words">{text.words}</p>
  <div class="actions">
    {#each actions as a (a)}
      <label><input type="checkbox" bind:checked={form[a]} />{text[a]}</label>
    {/each}
    <span></span>
    {#if form.id}<button type="button" class="plain" onclick={() => (form = { ...empty })}>{strings.cancel}</button>{/if}
    <button class="plain" disabled={saving}>{form.id ? text.save : strings.prefs.add}</button>
  </div>
</form>

<style>
  p {
    margin: 4px 0;
    color: var(--mute);
    font-size: 13px;
  }
  form {
    padding: 14px 0;
  }
  h3 {
    margin: 0 0 8px;
    font-size: 14px;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 10px 16px;
  }
  .fields label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--ink2);
    font-size: 13px;
  }
  .fields input,
  .plain {
    height: 32px;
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
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 18px;
    margin-top: 10px;
    font-size: 13px;
  }
  .actions label {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .actions span {
    flex: 1;
  }
</style>
