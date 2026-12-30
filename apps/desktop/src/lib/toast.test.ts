import { get } from 'svelte/store';
import { api } from './api';
import { actionError } from './actions';
import { strings } from './strings';
import { showToast, toastState, undoLatest } from './toast';

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

test('toast_replaces_and_cancels_timer', () => {
  showToast('A', ['a']);
  vi.advanceTimersByTime(3000);
  showToast('B', ['b']);
  vi.advanceTimersByTime(2000); // 5 s: A's old timer would fire now
  expect(get(toastState)?.text).toBe('B');
  vi.advanceTimersByTime(3000); // 8 s
  expect(get(toastState)).toBeNull();
});

test('undo_calls_api_once', async () => {
  const undo = vi.spyOn(api, 'undo').mockResolvedValue(undefined);
  showToast('A', ['a']);
  await Promise.all([undoLatest(), undoLatest()]);
  expect(undo).toHaveBeenCalledTimes(1);
  expect(undo).toHaveBeenCalledWith(['a']);
  expect(get(toastState)).toBeNull();
});

test('each_account_undoes_its_own', async () => {
  const undo = vi.spyOn(api, 'undo').mockResolvedValue(undefined);
  showToast('A', ['1-5', '2-7', '1-6']);
  await undoLatest();
  expect(undo.mock.calls).toEqual([[['1-5', '1-6']], [['2-7']]]);
});

test('rejected_undo_sets_action_error', async () => {
  actionError.set(null);
  vi.spyOn(api, 'undo').mockRejectedValue(new Error('busy'));
  showToast('A', ['a']);
  await undoLatest();
  expect(get(actionError)).toEqual({ text: strings.undoFailed });
  expect(get(toastState)).toBeNull();
});
