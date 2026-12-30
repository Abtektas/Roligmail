import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { get } from 'svelte/store';
import { afterEach, expect, test, vi } from 'vitest';

const { answerInvitation, send, cancelSend, getDraft } = vi.hoisted(() => ({
  answerInvitation: vi.fn(),
  send: vi.fn(),
  cancelSend: vi.fn(async () => true),
  getDraft: vi.fn(async () => null),
}));
vi.mock('./api', async (orig) => ({
  ...(await orig<typeof import('./api')>()),
  api: { answerInvitation, send, cancelSend, getDraft },
}));

import type { Invite } from './api';
import { emptyDraft } from './compose';
import { composer } from './composeStore';
import InviteCard from './InviteCard.svelte';
import { strings } from './strings';
import { toastState } from './toast';

const text = strings.invite;
const invite: Invite = {
  kind: 'invitation',
  title: 'Lunch',
  start: { is: 'at', value: Date.now() / 1000 + 86_400 },
  end: null,
  place: 'Room 1',
  organizer: 'Ada <ada@x.no>',
  repeats: false,
  answerable: true,
  answer: null,
};
const flush = async () => {
  for (let i = 0; i < 8; i++) {
    await Promise.resolve();
    await tick();
  }
};
const button = (name: string) => screen.getByRole('button', { name });
const pressed = () => screen.getAllByRole('button').filter((b) => b.getAttribute('aria-pressed') === 'true').map((b) => b.textContent);

afterEach(() => {
  cleanup();
  composer.set(null);
  vi.clearAllMocks();
});

test('an_answer_is_sent_and_can_be_taken_back', async () => {
  answerInvitation.mockResolvedValue({ ...emptyDraft(), id: '1-5', rev: 1 });
  send.mockResolvedValue(['1-9', 10]);
  render(InviteCard, { msgid: '1-7', invite: { ...invite, answer: 'declined' } });
  expect(pressed()).toEqual([text.answers.declined]);
  await fireEvent.click(button(text.answers.accepted));
  await flush();
  expect(answerInvitation).toHaveBeenCalledWith('1-7', 'accepted');
  expect(send.mock.calls[0].slice(0, 3)).toEqual(['1-5', 1, false]);
  expect(pressed()).toEqual([text.answers.accepted]);
  await get(toastState)!.undo!();
  await flush();
  expect(pressed()).toEqual([text.answers.declined]);
});

test('an_answer_that_was_not_sent_opens_as_a_draft', async () => {
  answerInvitation.mockResolvedValue({ ...emptyDraft(), id: '1-5', rev: 1 });
  send.mockRejectedValue('no');
  render(InviteCard, { msgid: '1-7', invite });
  await fireEvent.click(button(text.answers.tentative));
  await flush();
  expect(pressed()).toEqual([]);
  expect(get(composer)).toMatchObject({ draft: { id: '1-5' } });
});

test('only_an_open_invitation_asks', () => {
  for (const changed of [
    { answerable: false },
    { kind: 'cancelled' as const, answerable: false },
    { start: { is: 'at' as const, value: 1000 } },
  ]) {
    render(InviteCard, { msgid: '1-7', invite: { ...invite, ...changed } });
    expect(screen.queryAllByRole('button')).toEqual([]);
    expect(screen.getByText('Lunch')).toBeTruthy();
    cleanup();
  }
});
