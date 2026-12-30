import { fireEvent, render, screen } from '@testing-library/svelte';
import { get } from 'svelte/store';
import { vi } from 'vitest';
import { actionError } from './actions';
import { api } from './api';
import { formatSendTime } from './sendLater';
import SnoozeDialog from './SnoozeDialog.svelte';
import { strings } from './strings';
import { hideToast, toastState, undoLatest } from './toast';

const text = strings.snooze;

beforeEach(() => {
  HTMLDialogElement.prototype.showModal ??= function () {
    this.open = true;
  };
  actionError.set(null);
  hideToast();
});
afterEach(() => vi.restoreAllMocks());

test('a_picked_time_snoozes_and_undo_takes_it_back', async () => {
  const call = vi.spyOn(api, 'snooze').mockResolvedValue();
  const onsnoozed = vi.fn();
  const onclose = vi.fn();
  render(SnoozeDialog, { mails: [{ thrid: '1-2', subject: 'A' }], onsnoozed, onclose });
  await fireEvent.click(screen.getByText(strings.sendLater.tomorrow));
  await vi.waitFor(() => expect(onsnoozed).toHaveBeenCalledWith(['1-2']));
  expect(onclose).toHaveBeenCalledOnce();
  const at = call.mock.calls[0][1]!;
  expect(at * 1000).toBeGreaterThan(Date.now());
  expect(get(toastState)?.text).toBe(text.done(formatSendTime(at, new Date())));
  await undoLatest();
  expect(call).toHaveBeenLastCalledWith('1-2', null);
});

test('a_failed_snooze_says_so_and_leaves_the_mail_open', async () => {
  vi.spyOn(api, 'snooze').mockRejectedValue('no');
  const onsnoozed = vi.fn();
  render(SnoozeDialog, { mails: [{ thrid: '1-2', subject: 'A' }], onsnoozed, onclose: () => {} });
  await fireEvent.click(screen.getByText(strings.sendLater.tomorrow));
  await vi.waitFor(() => expect(get(actionError)?.text).toBe(strings.actionFailed('snooze', 'A')));
  expect(onsnoozed).not.toHaveBeenCalledWith(['1-2']);
  expect(get(toastState)).toBeNull();
});
