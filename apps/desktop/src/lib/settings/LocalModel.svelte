<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type Models } from '../api';
  import { strings } from '../strings';
  import Row from './Row.svelte';
  import type { PageProps } from './Settings.svelte';

  /** The model of Ollama that translates and summarises, for both pages. */
  let { settings, change }: Pick<PageProps, 'settings' | 'change'> = $props();

  const text = strings.prefs.localModel;
  const saved = $derived(settings.localModel);
  let found = $state<Models | null>(null);
  /** An address that was not saved, as it is not one of this computer. */
  let refused = $state<string | null>(null);
  let asked = 0;

  async function look(address = saved.address): Promise<Models | null> {
    const mine = ++asked;
    const answer = await api.localModels(address).catch(() => null);
    if (mine === asked) found = answer;
    return answer;
  }
  onMount(() => void look());

  async function move(address: string) {
    refused = null;
    const answer = await look(address);
    if (answer?.kind === 'elsewhere') refused = address;
    else await change({ localModel: { ...saved, address } });
  }

  const models = $derived(found?.kind === 'found' ? found.models : []);
  const missing = $derived(saved.name !== null && !models.some((m) => m.name === saved.name));
  const problem = $derived.by(() => {
    if (!found || found.kind === 'elsewhere') return null;
    if (found.kind === 'noAnswer') return text.noAnswer;
    if (missing) return text.missing;
    return models.length ? null : text.noModels;
  });
</script>

<!-- Back from a terminal, there may be another model. -->
<svelte:window onfocus={() => refused === null && look()} />

<Row id="set-model" name={text.model} note={text.modelNote}>
  <select
    aria-labelledby="set-model"
    value={saved.name ?? ''}
    onchange={(e) => change({ localModel: { ...saved, name: e.currentTarget.value || null } })}
  >
    <option value="">{text.none}</option>
    {#if missing}<option value={saved.name}>{saved.name}</option>{/if}
    {#each models as model (model.name)}<option value={model.name}>{text.size(model.name, model.size)}</option>{/each}
  </select>
</Row>
{#if problem}<p role="status">{problem}</p>{/if}
<Row id="set-address" name={text.address} note={refused === null ? undefined : text.elsewhere}>
  <input
    type="text"
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    aria-labelledby="set-address"
    aria-invalid={refused !== null}
    value={refused ?? saved.address}
    onchange={(e) => move(e.currentTarget.value.trim())}
  />
</Row>

<style>
  p {
    margin: 0;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
    color: var(--warn);
    font-size: 13px;
  }
  input {
    width: 240px;
    max-width: 100%;
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
    color: var(--ink);
    font: inherit;
    font-size: 13px;
  }
  input[aria-invalid='true'] {
    border-color: var(--warn);
  }
</style>
