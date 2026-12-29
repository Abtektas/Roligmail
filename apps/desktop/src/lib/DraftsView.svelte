<script lang="ts">
  import { onMount } from 'svelte';
  import { draftsOf, type Names } from './accounts';
  import AccountTag from './AccountTag.svelte';
  import { ACTION_ICONS } from './actionIcons';
  import { actionError } from './actions';
  import { api, onEvent, shownAccount, type AccountNo, type DraftSummary } from './api';
  import { composer, openSaved, panelOf, stop, unschedule } from './composeStore';
  import { confirm } from './ConfirmDialog.svelte';
  import { formatListDate } from './format';
  import { formatSendTime } from './sendLater';
  import { strings } from './strings';
  import { today } from './today';

  let {
    accounts = [shownAccount()],
    names = null,
  }: {
    accounts?: AccountNo[];
    /** Names the account in each row. */
    names?: Names | null;
  } = $props();

  let drafts = $state<DraftSummary[] | null>(null);
  let error = $state<string | null>(null);
  const now = $derived(new Date($today));

  async function load() {
    ({ drafts, error } = await draftsOf(accounts));
  }

  onMount(() => {
    void load();
    const offs = (['outbox-changed', 'drafts-changed', 'sent', 'send-failed'] as const).map((n) =>
      onEvent(n, () => void load()).catch(() => null),
    );
    // A panel closing (saved, sent or discarded) changes the list.
    let first = true;
    const unsub = composer.subscribe(() => {
      if (!first) void load();
      first = false;
    });
    return () => {
      unsub();
      offs.forEach((p) => p.then((f) => f?.()));
    };
  });

  async function reopen(d: DraftSummary) {
    if (!(await unschedule(d))) return;
    const full = await api.getDraft(d.id).catch(() => null);
    if (full) openSaved(full);
  }

  async function discard(d: DraftSummary) {
    // An open panel has to go too, or it would save the draft again. The one
    // open now: Gmail's version could replace it while the question is open.
    const open = panelOf(d.id);
    const ok = await confirm({ title: strings.discardTitle, body: strings.discardBody, ok: strings.discard });
    if (!ok || (d.outboxId && !(await stop(d.outboxId)))) return;
    if (open) await open.discard();
    else await api.discardDraft(d.id, d.rev).catch((e) => actionError.set({ text: String(e) }));
    await load();
  }
</script>

<div class="drafts">
  <h1 data-tauri-drag-region>{strings.drafts}</h1>
  {#if error}
    <p class="empty">{error}</p>
  {:else if drafts && drafts.length === 0}
    <p class="empty">{strings.noDrafts}</p>
  {/if}
  {#if drafts?.length}
    <ul>
      {#each drafts as d, i (d.id)}
        {#if d.sendAt && i === 0}<li class="head"><h2>{strings.sendLater.scheduled}</h2></li>{/if}
        {#if !d.sendAt && drafts[i - 1]?.sendAt}<li class="head"><h2>{strings.drafts}</h2></li>{/if}
        <li class="row">
          <button class="open" onclick={() => reopen(d)}>
            <span class="line">
              <span class="to">{d.to.join(', ') || strings.newMessage}</span>
              <span class="when tabular">{d.sendAt ? formatSendTime(d.sendAt, now) : formatListDate(d.updatedAt, now)}</span>
            </span>
            <span class="line">
              <span class="subject" data-testid="draft-subject">{d.subject || strings.noSubject}</span>
              {#if names}<AccountTag name={names[d.account]} />{/if}
            </span>
            <span class="preview">{d.preview}</span>
            {#if d.sendAt}
              {#if d.sendAt * 1000 < Date.now()}<span class="state warn">{strings.sendLater.waiting}</span>{/if}
            {:else if d.syncError}
              <span class="state warn">{strings.gmailRefused(d.syncError)}</span>
            {:else if d.local}
              <span class="state">{strings.smime.local}</span>
            {:else if !d.synced}
              <span class="state">{strings.notInGmail}</span>
            {/if}
          </button>
          <button class="discard" aria-label={strings.discardDraft} title={strings.discardDraft} onclick={() => discard(d)}>
            <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">{#each ACTION_ICONS.trash as d}<path {d} />{/each}</svg>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .drafts {
    flex: 1;
    overflow: auto;
    padding: 0 8px 24px;
  }
  h1 {
    margin: 0;
    padding: 8px 12px 10px;
    font-size: 21px;
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  h2 {
    margin: 0;
    padding: 10px 12px 4px;
    font-size: 12px;
    font-weight: 600;
    color: var(--mute);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .row {
    display: flex;
    align-items: center;
    border-radius: 10px;
  }
  .row:hover {
    background: var(--hover);
  }
  .open {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 1px;
    padding: 9px 4px 9px 12px;
    border: 0;
    border-radius: 10px;
    background: none;
    text-align: left;
  }
  .line {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .to {
    flex: 1;
    font-weight: 600;
  }
  .to,
  .subject,
  .preview,
  .state {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .subject {
    flex: 1;
    font-size: 13.5px;
  }
  .preview {
    font-size: 13px;
    color: var(--mute);
  }
  .state,
  .when {
    font-size: 12px;
    color: var(--mute);
  }
  .state.warn {
    color: var(--warn);
  }
  .discard {
    flex: none;
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 8px;
    background: none;
    color: var(--mute);
  }
  .discard:hover {
    background: var(--field);
    color: var(--ink);
  }
  .empty {
    margin: 0;
    padding: 16px 12px;
    color: var(--mute);
  }
</style>
