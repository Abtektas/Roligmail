import type { Invite, When } from './api';
import { MONTHS } from './format';
import { WEEKDAYS } from './sendLater';

const day = (d: Date) => `${WEEKDAYS[d.getDay()]} ${d.getDate()} ${MONTHS[d.getMonth()]} ${d.getFullYear()}`;
const time = (d: Date) => `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;

/** The day, and the time if there is one. */
function parts(w: When): [day: string, time: string] {
  if (w.is === 'local') return [w.value, ''];
  // With a time, so that it is read as a day here and not in UTC.
  const d = w.is === 'at' ? new Date(w.value * 1000) : new Date(`${w.value}T00:00`);
  return [day(d), w.is === 'at' ? time(d) : ''];
}

/** "Fri 11 Dec 2026, 11:00 – 11:30", in the time zone of this computer. */
export function formatMeeting({ start, end }: Pick<Invite, 'start' | 'end'>): string {
  const [from, fromTime] = parts(start);
  const first = fromTime ? `${from}, ${fromTime}` : from;
  if (!end) return first;
  const [to, toTime] = parts(end);
  if (to === from) return toTime && toTime !== fromTime ? `${first} – ${toTime}` : first;
  return `${first} – ${toTime ? `${to}, ${toTime}` : to}`;
}

/** Nobody waits for an answer any more. A series can go on, and a time without a zone is not sure. */
export function isOver({ start, end, repeats }: Invite, now: Date): boolean {
  const last = end ?? start;
  if (repeats || last.is === 'local') return false;
  if (last.is === 'at') return last.value * 1000 < now.getTime();
  const d = new Date(`${last.value}T00:00`);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1) <= now;
}
