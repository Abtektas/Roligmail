<script lang="ts">
  import { api, type Id, type Invite, type InviteAnswer } from './api';
  import { actionError } from './actions';
  import { openSaved, sendDraft } from './composeStore';
  import Icon from './Icon.svelte';
  import { formatMeeting, isOver } from './invite';
  import { strings } from './strings';

  /** The meeting that a mail is about, and the answer to an invitation. */
  let { msgid, invite }: { msgid: Id; invite: Invite } = $props();

  const text = strings.invite;
  const ANSWERS: InviteAnswer[] = ['accepted', 'tentative', 'declined'];
  let busy = $state(false);
  /** Sent from here: the mail server knows it a little later. */
  let sent = $state<InviteAnswer | null>(null);
  const answer = $derived(sent ?? invite.answer);
  const asks = $derived(invite.answerable && !isOver(invite, new Date()));

  async function reply(chosen: InviteAnswer) {
    if (busy) return;
    busy = true;
    try {
      const draft = await api.answerInvitation(msgid, chosen);
      const before = sent;
      if (await sendDraft(draft.id!, draft.rev, () => (sent = before))) sent = chosen;
      // It was not sent: there it can be sent again.
      else openSaved(draft);
    } catch (e) {
      actionError.set({ text: String(e) });
    } finally {
      busy = false;
    }
  }
</script>

<section class="invite" aria-label={text.kinds[invite.kind]}>
  <Icon name="calendar" />
  <div class="what">
    <div class={['kind', { off: invite.kind === 'cancelled' }]}>{text.kinds[invite.kind]}</div>
    <b class={{ gone: invite.kind === 'cancelled' }}><bdi>{invite.title || text.untitled}</bdi></b>
    <div class="tabular">{formatMeeting(invite)}{#if invite.repeats}<span class="more">{text.repeats}</span>{/if}</div>
    {#if invite.place}<div><bdi>{invite.place}</bdi></div>{/if}
    {#if invite.organizer}<div class="who">{text.organizer} <bdi>{invite.organizer}</bdi></div>{/if}
    {#if asks}
      <div class="answers" role="group" aria-label={text.ask}>
        {#each ANSWERS as a (a)}
          <button class={{ on: answer === a }} aria-pressed={answer === a} disabled={busy} onclick={() => reply(a)}>{text.answers[a]}</button>
        {/each}
      </div>
    {:else if answer}
      <div class="who">{text.answered(text.answers[answer])}</div>
    {/if}
  </div>
</section>

<style>
  .invite {
    display: flex;
    gap: 12px;
    margin-bottom: 16px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--list);
    font-size: 13px;
    color: var(--ink2);
  }
  .what {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  b {
    font-size: 15px;
    color: var(--ink);
  }
  .gone {
    text-decoration: line-through;
  }
  .kind,
  .who,
  .more {
    color: var(--mute);
  }
  .more {
    margin-left: 8px;
  }
  .off {
    color: var(--warn);
  }
  .answers {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
  }
  button {
    min-height: 30px;
    padding: 3px 14px;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: none;
    font-weight: 600;
    color: var(--acc);
  }
  button:hover:not(:disabled, .on) {
    background: var(--hover);
  }
  button.on {
    border-color: var(--acc);
    background: var(--acc);
    color: var(--onacc);
  }
  button:disabled {
    opacity: 0.7;
  }
</style>
