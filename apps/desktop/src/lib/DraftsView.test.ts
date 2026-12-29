import { fireEvent, render, screen } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { tick } from 'svelte';
import { vi } from 'vitest';
import { api, type DraftSummary } from './api';
import { emptyDraft } from './compose';
import { composer, panels } from './composeStore';
import ConfirmDialog from './ConfirmDialog.svelte';
import DraftsView from './DraftsView.svelte';
import { strings } from './strings';

const flush = async () => {
  for (let i = 0; i < 8; i++) {
    await Promise.resolve();
    await tick();
  }
};

const row = (id: string, subject: string, updatedAt: number): DraftSummary => ({
  account: Number(id.split('-').at(-2) ?? 1),
  id,
  kind: 'new',
  to: ['bob@x.com'],
  subject,
  preview: `about ${subject}`,
  attachments: 0,
  updatedAt,
  rev: 1,
  local: false, synced: true,
  syncError: null,
  sendAt: null,
  outboxId: null,
});

afterEach(async () => {
  if (screen.queryByText(strings.cancel)) await fireEvent.click(screen.getByText(strings.cancel));
  composer.set(null);
  vi.restoreAllMocks();
});

test('drafts_view_lists_and_reopens', async () => {
  vi.spyOn(api, 'listDrafts').mockResolvedValue([row('2', 'newer', 200), row('1', 'older', 100)]);
  vi.spyOn(api, 'getDraft').mockResolvedValue({ ...emptyDraft(), id: '1', subject: 'older' });
  const discard = vi.spyOn(api, 'discardDraft').mockResolvedValue();
  render(ConfirmDialog);
  render(DraftsView);
  await flush();
  const subjects = screen.getAllByTestId('draft-subject').map((e) => e.textContent);
  expect(subjects).toEqual(['newer', 'older']);
  expect(screen.getByText('about older')).toBeTruthy();

  await fireEvent.click(screen.getByText('older'));
  await flush();
  expect(get(composer)?.draft.id).toBe('1');

  await fireEvent.click(screen.getAllByRole('button', { name: strings.discardDraft })[0]);
  await flush();
  expect(screen.getByText(strings.discardTitle)).toBeTruthy();
  await fireEvent.click(screen.getByText(strings.discard));
  await flush();
  expect(discard).toHaveBeenCalledWith('2', 1);
});

test('drafts_view_shows_what_gmail_lacks', async () => {
  vi.spyOn(api, 'listDrafts').mockResolvedValue([
    row('1', 'fine', 3),
    { ...row('2', 'waiting', 2), synced: false },
    { ...row('3', 'refused', 1), synced: false, syncError: 'over quota' },
  ]);
  render(DraftsView);
  await flush();
  expect(screen.getAllByText(strings.notInGmail)).toHaveLength(1);
  expect(screen.getByText(strings.gmailRefused('over quota'))).toBeTruthy();
});

test('drafts_view_empty', async () => {
  vi.spyOn(api, 'listDrafts').mockResolvedValue([]);
  render(DraftsView);
  await flush();
  expect(screen.getByText(strings.noDrafts)).toBeTruthy();
});

test('draft_that_is_open_already_is_not_opened_again', async () => {
  vi.spyOn(api, 'listDrafts').mockResolvedValue([row('1', 'mine', 1)]);
  vi.spyOn(api, 'getDraft').mockResolvedValue({ ...emptyDraft(), id: '1' });
  const open = { id: () => '1', focus: vi.fn(), focused: () => false, save: vi.fn(), discard: vi.fn() };
  panels.add(open);
  render(DraftsView);
  await flush();
  await fireEvent.click(screen.getByText('mine'));
  await flush();
  panels.delete(open);
  expect(open.focus).toHaveBeenCalled();
  expect(get(composer)).toBeNull();
});

test('discard_goes_through_the_open_panel', async () => {
  vi.spyOn(api, 'listDrafts').mockResolvedValue([row('1', 'mine', 1)]);
  const direct = vi.spyOn(api, 'discardDraft').mockResolvedValue();
  const open = { id: () => '1', focus: vi.fn(), focused: () => false, save: vi.fn(), discard: vi.fn().mockResolvedValue(undefined) };
  panels.add(open);
  render(ConfirmDialog);
  render(DraftsView);
  await flush();
  await fireEvent.click(screen.getByRole('button', { name: strings.discardDraft }));
  await flush();
  await fireEvent.click(screen.getByText(strings.discard));
  await flush();
  panels.delete(open);
  expect(open.discard).toHaveBeenCalled();
  expect(direct).not.toHaveBeenCalled();
});

test('discard_goes_to_the_panel_that_was_open_at_the_click', async () => {
  vi.spyOn(api, 'listDrafts').mockResolvedValue([row('1', 'one', 1)]);
  const panel = () => ({ id: () => '1', focus: vi.fn(), focused: () => false, save: vi.fn(), discard: vi.fn(async () => {}) });
  const [seen, fresh] = [panel(), panel()];
  panels.add(seen);
  render(ConfirmDialog);
  render(DraftsView);
  await flush();
  await fireEvent.click(screen.getByRole('button', { name: strings.discardDraft }));
  await flush();
  // Gmail's version takes its place: that one was never looked at.
  panels.delete(seen);
  panels.add(fresh);
  await fireEvent.click(screen.getByText(strings.discard));
  await flush();
  panels.delete(fresh);
  expect(seen.discard).toHaveBeenCalled();
  expect(fresh.discard).not.toHaveBeenCalled();
});

test('dates_follow_the_day_when_the_window_comes_back', async () => {
  vi.useFakeTimers();
  vi.setSystemTime(new Date('2026-12-22T23:59:00'));
  const at = new Date('2026-12-22T21:05:00').getTime() / 1000;
  const list = vi.spyOn(api, 'listDrafts').mockResolvedValue([row('1', 'mine', at)]);
  render(DraftsView);
  await flush();
  expect(screen.getByText('21:05')).toBeTruthy();

  vi.setSystemTime(new Date('2026-12-23T08:00:00'));
  document.dispatchEvent(new Event('visibilitychange'));
  await flush();
  expect(screen.getByText('Yesterday')).toBeTruthy();
  // Only the date changed: nothing was read again.
  expect(list).toHaveBeenCalledTimes(1);
  vi.useRealTimers();
});

test('drafts_of_all_accounts_are_in_one_list_and_name_theirs', async () => {
  vi.spyOn(api, 'listDrafts').mockImplementation(async (account) => {
    if (account === 3) throw 'broken';
    return account === 1 ? [row('1-1', 'new', 300), row('1-2', 'old', 100)] : [row('2-1', 'middle', 200)];
  });
  const discard = vi.spyOn(api, 'discardDraft').mockResolvedValue();
  render(ConfirmDialog);
  render(DraftsView, { accounts: [1, 2, 3], names: { 1: 'me', 2: 'club', 3: 'work' } });
  await flush();
  const rows = screen.getAllByTestId('draft-subject').map((e) => e.closest('button')!.textContent);
  expect(rows.map((r) => r!.match(/(new|middle|old)\s*(me|club)/)?.slice(1))).toEqual([['new', 'me'], ['middle', 'club'], ['old', 'me']]);
  expect(screen.getByText('broken')).toBeTruthy();

  await fireEvent.click(screen.getAllByRole('button', { name: strings.discardDraft })[1]);
  await flush();
  await fireEvent.click(screen.getByText(strings.discard));
  await flush();
  expect(discard).toHaveBeenCalledWith('2-1', 1);
});

const scheduled = (): DraftSummary => ({ ...row('1-3', 'party', 50), sendAt: 4_102_444_800, outboxId: '1-9' });

test('a_scheduled_mail_stands_apart_and_is_edited_only_after_a_yes', async () => {
  vi.spyOn(api, 'listDrafts').mockResolvedValue([scheduled(), row('1-2', 'newer', 200)]);
  vi.spyOn(api, 'getDraft').mockResolvedValue({ ...emptyDraft(), id: '1-3', subject: 'party' });
  const cancel = vi.spyOn(api, 'cancelSend').mockResolvedValue(true);
  render(ConfirmDialog);
  render(DraftsView);
  await flush();
  expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
    strings.sendLater.scheduled,
    strings.drafts,
  ]);

  await fireEvent.click(screen.getByText('party'));
  await flush();
  await fireEvent.click(screen.getByText(strings.cancel));
  await flush();
  expect(cancel).not.toHaveBeenCalled();
  expect(get(composer)).toBeNull();

  await fireEvent.click(screen.getByText('party'));
  await flush();
  await fireEvent.click(screen.getByText(strings.sendLater.edit));
  await flush();
  expect(cancel).toHaveBeenCalledWith('1-9');
  expect(get(composer)?.draft.id).toBe('1-3');
});

test('a_scheduled_mail_that_went_out_is_neither_opened_nor_discarded', async () => {
  vi.spyOn(api, 'listDrafts').mockResolvedValue([scheduled()]);
  vi.spyOn(api, 'cancelSend').mockResolvedValue(false);
  const discard = vi.spyOn(api, 'discardDraft').mockResolvedValue();
  render(ConfirmDialog);
  render(DraftsView);
  await flush();
  await fireEvent.click(screen.getByText('party'));
  await flush();
  await fireEvent.click(screen.getByText(strings.sendLater.edit));
  await flush();
  expect(get(composer)).toBeNull();
  await fireEvent.click(screen.getByRole('button', { name: strings.discardDraft }));
  await flush();
  await fireEvent.click(screen.getByText(strings.discard));
  await flush();
  expect(discard).not.toHaveBeenCalled();
});
