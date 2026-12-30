import { expect, test } from 'vitest';
import type { Invite, When } from './api';
import { formatMeeting, isOver } from './invite';

const at = (...d: [number, number, number, number, number]): When => ({ is: 'at', value: new Date(...d).getTime() / 1000 });
const day = (value: string): When => ({ is: 'day', value });

test('a_meeting_names_its_days_once', () => {
  const start = at(2026, 11, 11, 11, 0);
  expect(formatMeeting({ start, end: null })).toBe('Fri 11 Dec 2026, 11:00');
  expect(formatMeeting({ start, end: start })).toBe('Fri 11 Dec 2026, 11:00');
  expect(formatMeeting({ start, end: at(2026, 11, 11, 11, 30) })).toBe('Fri 11 Dec 2026, 11:00 – 11:30');
  expect(formatMeeting({ start, end: at(2026, 11, 12, 0, 30) })).toBe('Fri 11 Dec 2026, 11:00 – Sat 12 Dec 2026, 00:30');
  expect(formatMeeting({ start: day('2026-12-31'), end: day('2026-12-31') })).toBe('Thu 31 Dec 2026');
  expect(formatMeeting({ start: day('2026-12-31'), end: day('2027-01-01') })).toBe('Thu 31 Dec 2026 – Fri 1 Jan 2027');
  const local: When = { is: 'local', value: '2026-12-11 10:00 (Mars)' };
  expect(formatMeeting({ start: local, end: null })).toBe('2026-12-11 10:00 (Mars)');
});

test('a_meeting_is_over_after_its_end', () => {
  const now = new Date(2026, 11, 11, 12, 0);
  const over = (start: When, end: When | null, repeats = false) => isOver({ start, end, repeats } as Invite, now);
  expect(over(at(2026, 11, 11, 11, 0), null)).toBe(true);
  expect(over(at(2026, 11, 11, 11, 0), at(2026, 11, 11, 13, 0))).toBe(false);
  expect(over(at(2026, 11, 11, 11, 0), null, true)).toBe(false);
  expect(over(day('2026-12-11'), null)).toBe(false);
  expect(over(day('2026-12-10'), null)).toBe(true);
  expect(over({ is: 'local', value: '2020-01-01 10:00' }, null)).toBe(false);
});
