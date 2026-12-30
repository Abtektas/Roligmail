<script lang="ts">
  import type { SavedText } from '../api';
  import { withText } from '../savedTexts';
  import { strings } from '../strings';
  import Row from './Row.svelte';
  import type { PageProps } from './Settings.svelte';
  import TextEditor from './TextEditor.svelte';

  /** The texts that the button in a mail offers. */
  let { settings, change, run }: Pick<PageProps, 'settings' | 'change' | 'run'> = $props();

  const text = strings.savedTexts;
  /** The one being edited; `old` is `null` for a new one. */
  let open = $state<{ old: SavedText | null; name: string; html: string } | null>(null);

  const edit = (old: SavedText | null) => (open = { old, name: old?.name ?? '', html: old?.html ?? '' });
  const remove = (t: SavedText) => change({ savedTexts: settings.savedTexts.filter((o) => o.name !== t.name) });

  function save(e: SubmitEvent) {
    e.preventDefault();
    if (!open?.name.trim()) return;
    const { old, name, html } = open;
    void run(async () => {
      const savedTexts = withText(settings.savedTexts, old, name, html);
      open = null;
      await change({ savedTexts });
    });
  }
</script>

{#snippet form(it: NonNullable<typeof open>)}
  <form onsubmit={save}>
    <input type="text" autocomplete="off" aria-label={text.name} placeholder={text.name} bind:value={it.name} />
    <TextEditor html={it.html} label={text.text} onchange={(html) => (it.html = html)} />
    <div>
      <button class="plain" aria-disabled={!it.name.trim()}>{text.save}</button>
      <button class="plain" type="button" onclick={() => (open = null)}>{strings.cancel}</button>
    </div>
  </form>
{/snippet}

<h2>{text.title}</h2>
<p>{text.note}</p>
{#each settings.savedTexts as t (t.name)}
  {#if open && open.old?.name === t.name}
    {@render form(open)}
  {:else}
    <Row name={t.name}>
      <button class="plain" aria-label="{text.edit}: {t.name}" onclick={() => edit(t)}>{text.edit}</button>
      <button class="plain" aria-label="{text.remove}: {t.name}" onclick={() => remove(t)}>{text.remove}</button>
    </Row>
  {/if}
{/each}
{#if open && !open.old}
  {@render form(open)}
{:else}
  <button class="plain add" onclick={() => edit(null)}>{text.add}</button>
{/if}

<style>
  p {
    margin: 4px 0 10px;
    color: var(--mute);
    font-size: 13px;
  }
  form {
    display: grid;
    gap: 8px;
    margin: 10px 0;
  }
  form div {
    display: flex;
    gap: 8px;
  }
  input,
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
  .plain:hover {
    background: var(--hover);
  }
  .plain[aria-disabled='true'] {
    opacity: 0.6;
  }
  .add {
    margin: 8px 0 12px;
  }
</style>
