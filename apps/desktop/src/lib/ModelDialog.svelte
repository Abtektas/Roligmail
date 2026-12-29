<script lang="ts">
  import { onMount } from 'svelte';
  import { actionError } from './actions';
  import { api, onEvent, type ModelOffer, type ModelProgress, type ModelTrial } from './api';
  import { languageName } from './languages';
  import { installing, installModel, modelDialog } from './modelInstall';
  import { strings } from './strings';

  /** Asks once whether to install a model; Settings opens it again. After the installation it shows a test. */
  const text = strings.model;
  const gb = text.gb;

  let offer = $state<ModelOffer | null>(null);
  let chosen = $state('');
  let trial = $state<ModelTrial | null>(null);
  let problem = $state<string | null>(null);

  async function look() {
    offer = await api.modelOffer().catch(() => null);
    if (!offer?.models.some((m) => m.name === chosen)) chosen = offer?.models[0]?.name ?? '';
    return offer;
  }

  onMount(() => {
    void look().then((offer) => {
      if (offer?.ask && !$modelDialog) modelDialog.set('offer');
    });
    const off = onEvent<ModelProgress>('model-progress', (p) => installing.update((i) => i && p)).catch(() => null);
    return () => void off.then((off) => off?.());
  });

  // Opened in Settings: the disk may have changed since.
  $effect(() => {
    if ($modelDialog === null) return;
    problem = null;
    trial = null;
    if ($modelDialog === 'offer') void look();
    else void test();
    // While it is open, no view behind it sees a key.
    const stop = (e: KeyboardEvent) => e.stopPropagation();
    window.addEventListener('keydown', stop, true);
    return () => window.removeEventListener('keydown', stop, true);
  });

  async function install() {
    problem = null;
    try {
      const done = await installModel(chosen);
      if (done && $modelDialog) modelDialog.set('try');
      else if (!done) modelDialog.set(null);
    } catch (e) {
      if ($modelDialog) problem = String(e);
      else actionError.set({ text: String(e) });
    }
  }

  async function test() {
    problem = null;
    try {
      const done = await api.tryModel();
      if ($modelDialog === 'try') trial = done;
    } catch (e) {
      if ($modelDialog === 'try') problem = String(e);
    }
  }

  /** Also with Escape. An installation goes on. */
  function closed() {
    if ($modelDialog === 'try') void api.cancelModel().catch(() => {});
    else if (offer?.ask && !$installing) void api.declineModel().catch(() => {});
    modelDialog.set(null);
  }

  const model = $derived(offer?.models.find((m) => m.name === chosen));
  const total = $derived((model?.bytes ?? 0) + (offer?.program?.bytes ?? 0));
  const space = $derived(!model || !offer || offer.freeBytes >= model.needs);
  /** A model was seen to use up to 2 GB more than its file has, and the system needs some too. */
  const little = $derived(!!offer && !!model && offer.memoryBytes > 0 && offer.memoryBytes < model.bytes + 5.5e9);

  function modal(node: HTMLDialogElement) {
    node.showModal();
  }
  const close = (e: Event) => (e.currentTarget as HTMLElement).closest('dialog')?.close();
</script>

{#snippet fact(name: string, note: string)}
  <dt>{name}</dt>
  <dd>{note}</dd>
{/snippet}

{#if $modelDialog && ($modelDialog === 'try' || $installing || offer)}
  <dialog aria-labelledby="model-title" {@attach modal} onclose={closed}>
    {#if $modelDialog === 'try'}
      <h2 id="model-title">{problem ? text.broken : text.tryTitle}</h2>
      {#if problem}
        <p class="warn" role="alert">{problem}</p>
      {:else if trial}
        <p role="status">{text.works}</p>
        <div class="texts">
          <h3>{text.summary(trial.summarySecs.toFixed(0))}</h3>
          <p>{trial.summary}</p>
          <h3>{text.translation(languageName(trial.target), trial.translationSecs.toFixed(0))}</h3>
          <p>{trial.translation}</p>
          <h3>{text.mail}</h3>
          <p>{trial.mail}</p>
        </div>
      {:else}
        <p role="status">{text.trying}</p>
        <progress aria-label={text.tryTitle}></progress>
      {/if}
      <div class="row">
        {#if problem}<button onclick={test}>{text.again}</button>{/if}
        <button class={{ ok: trial }} onclick={close}>{trial || problem ? text.close : strings.cancel}</button>
      </div>
    {:else if $installing}
      {const { step, done, total } = $derived($installing)}
      <h2 id="model-title">{text.busyTitle}</h2>
      <p role="status">{text.steps[step]}</p>
      <progress aria-label={text.steps[step]} max={total || undefined} value={total ? done : undefined}></progress>
      <p class="note">{total ? text.of(gb(done), gb(total)) : ''}</p>
      <div class="row">
        <button onclick={() => api.cancelModel().catch(() => {})}>{text.cancel}</button>
        <button class="ok" onclick={close}>{text.background}</button>
      </div>
    {:else if offer}
      <h2 id="model-title">{problem ? text.failed : text.title}</h2>
      {#if problem}<p class="warn" role="alert">{problem}</p>{/if}
      <p>{text.intro} {text.private}</p>
      <fieldset>
        <legend>{text.choose}</legend>
        {#each offer.models as m (m.name)}
          {const [name, note] = $derived(text.models[m.name] ?? [m.name, ''])}
          <label>
            <input type="radio" name="model" value={m.name} bind:group={chosen} />
            <span><strong>{name}</strong>, {gb(m.bytes)}<br /><span class="note">{note}</span></span>
          </label>
        {/each}
        <p class="note">{text.by}</p>
      </fieldset>
      <dl>
        {@render fact(text.program, offer.program ? text.programNew(offer.program.version, gb(offer.program.bytes)) : offer.own ? text.programThere : text.programOllama)}
        {@render fact(text.download, text.downloadNote(gb(total), offer.program ? 'github.com and registry.ollama.ai' : 'registry.ollama.ai'))}
        {@render fact(text.place, offer.own ? text.placeNote(offer.folder, gb(offer.freeBytes)) : text.placeOllama(gb(offer.freeBytes)))}
        {@render fact(text.speed, `${text.speedNote(gb(offer.memoryBytes))}${little ? ` ${text.littleMemory}` : ''}`)}
      </dl>
      {#if !space && model}<p class="warn" role="alert">{text.noSpace(gb(model.needs))}</p>{/if}
      <p class="note">{text.later}</p>
      <div class="row">
        <button onclick={close}>{text.no}</button>
        <button class="ok" disabled={!space} onclick={install}>{problem ? text.again : text.install}</button>
      </div>
    {/if}
  </dialog>
{/if}

<style>
  dialog {
    width: min(520px, calc(100vw - 40px));
    max-height: calc(100vh - 40px);
    margin: auto;
    padding: 18px 20px;
    overflow-y: auto;
    background: var(--bg);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 10px;
    font-size: 14px;
  }
  dialog::backdrop {
    background: rgba(0, 0, 0, 0.35);
  }
  h2 {
    margin: 0 0 10px;
    font-size: 16px;
  }
  h3 {
    margin: 12px 0 2px;
    font-size: 13px;
    color: var(--mute);
  }
  p {
    margin: 0 0 12px;
  }
  .texts p {
    margin: 0;
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
  fieldset {
    margin: 0 0 12px;
    padding: 0;
    border: 0;
  }
  legend,
  dt {
    padding: 0;
    font-weight: 600;
  }
  label {
    display: flex;
    gap: 8px;
    padding: 6px 0;
  }
  fieldset .note {
    margin: 0;
  }
  input {
    align-self: flex-start;
    margin: 3px 0 0;
  }
  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 6px 14px;
    margin: 0 0 12px;
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .note {
    color: var(--mute);
    font-size: 13px;
  }
  .warn {
    color: var(--warn);
  }
  progress {
    width: 100%;
    margin-bottom: 6px;
    accent-color: var(--acc);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 16px;
  }
  button {
    border: 1px solid var(--line);
    border-radius: 6px;
    background: var(--bg);
    color: var(--ink);
    padding: 6px 14px;
    font: inherit;
  }
  button:focus-visible {
    outline: 2px solid var(--acc);
    outline-offset: 1px;
  }
  .ok {
    border-color: transparent;
    background: var(--acc);
    color: var(--onacc);
  }
  button:disabled {
    opacity: 0.6;
  }
</style>
