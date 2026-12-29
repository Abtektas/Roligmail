import { fireEvent, render, screen } from '@testing-library/svelte';
import { vi } from 'vitest';
import SendLater from './SendLater.svelte';
import { days, formatSendTime, presets, timeOn, times } from './sendLater';
import { strings } from './strings';

const text = strings.sendLater;
const local = (...a: [number, number, number, number?, number?]) => new Date(...a);
const unix = (d: Date) => d.getTime() / 1000;

afterEach(() => vi.useRealTimers());

test('presets_are_ahead_and_not_twice_the_same', () => {
  const at = (now: Date) => presets(now).map((p) => [p.label, new Date(p.at * 1000).toDateString()]);
  // A Tuesday morning.
  expect(at(local(2026, 11, 29, 9))).toEqual([
    [text.evening, 'Tue Dec 29 2026'],
    [text.tomorrow, 'Wed Dec 30 2026'],
    [text.monday, 'Mon Jan 04 2027'],
  ]);
  // The evening has begun.
  expect(at(local(2026, 11, 29, 17, 58)).map(([label]) => label)).toEqual([text.tomorrow, text.monday]);
  // Sunday: tomorrow is Monday. Monday: the next one.
  expect(at(local(2027, 0, 3, 20))).toEqual([[text.tomorrow, 'Mon Jan 04 2027']]);
  expect(at(local(2027, 0, 4, 20)).at(-1)).toEqual([text.monday, 'Mon Jan 11 2027']);
});

test('only_times_ahead_can_be_chosen', () => {
  const now = local(2026, 11, 29, 22, 43);
  expect(times(now, 0).map((t) => t.label)).toEqual(['23:00', '23:15', '23:30', '23:45']);
  expect(times(now, 1)).toHaveLength(96);
  expect(days(now).slice(0, 4).map((d) => d.label)).toEqual([text.today, text.tomorrowDay, 'Thu 31 Dec', 'Fri 1 Jan 2027']);
});

test('the_time_is_said_in_words', () => {
  const now = local(2026, 11, 29, 9);
  expect(formatSendTime(unix(local(2026, 11, 30, 8)), now)).toBe('Tomorrow, 08:00');
  expect(formatSendTime(timeOn(now, 6, 495), now)).toBe('Mon 4 Jan 2027, 08:15');
});

test('a_day_and_time_of_ones_own', async () => {
  vi.useFakeTimers({ now: local(2026, 11, 29, 22, 43), toFake: ['Date'] });
  const onpick = vi.fn();
  render(SendLater, { onpick, onclose: () => {} });
  await fireEvent.change(screen.getByLabelText(text.day), { target: { value: '3' } });
  await fireEvent.change(screen.getByLabelText(text.time), { target: { value: '570' } });
  await fireEvent.click(screen.getByText(text.schedule));
  expect(onpick).toHaveBeenLastCalledWith(unix(local(2027, 0, 1, 9, 30)));
  // 09:30 is over today: the first time that is left.
  await fireEvent.change(screen.getByLabelText(text.day), { target: { value: '0' } });
  await fireEvent.click(screen.getByText(text.schedule));
  expect(onpick).toHaveBeenLastCalledWith(unix(local(2026, 11, 29, 23)));
});

test('escape_closes_the_menu_only', async () => {
  const onclose = vi.fn();
  const behind = vi.fn();
  document.body.addEventListener('keydown', behind);
  render(SendLater, { onpick: () => {}, onclose });
  await fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
  document.body.removeEventListener('keydown', behind);
  expect(onclose).toHaveBeenCalled();
  expect(behind).not.toHaveBeenCalled();
});
