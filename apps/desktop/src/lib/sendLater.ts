import { MONTHS } from './format';
import { strings } from './strings';

export const WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];

/** Local time of day, in minutes. */
const MORNING = 8 * 60;
const EVENING = 18 * 60;
/** The core refuses a time closer than two minutes; opening the menu and choosing takes a moment too. */
const AHEAD_MS = 5 * 60_000;

/** `minutes` after midnight, `days` after the day of `now`, as unix seconds. By the calendar, so a change of the clocks does not move it. */
export function timeOn(now: Date, days: number, minutes: number): number {
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() + days, 0, minutes).getTime() / 1000;
}

const ahead = (at: number, now: Date) => at * 1000 >= now.getTime() + AHEAD_MS;

const hm = (minutes: number) =>
  `${String(Math.floor(minutes / 60)).padStart(2, '0')}:${String(minutes % 60).padStart(2, '0')}`;

/** The times offered by name. */
export function presets(now: Date): { label: string; at: number }[] {
  const monday = (8 - now.getDay()) % 7 || 7;
  const all = [
    { label: strings.sendLater.evening, at: timeOn(now, 0, EVENING) },
    { label: strings.sendLater.tomorrow, at: timeOn(now, 1, MORNING) },
    { label: strings.sendLater.monday, at: timeOn(now, monday, MORNING) },
  ];
  // On a Sunday, Monday is tomorrow.
  return all.filter((p, i) => ahead(p.at, now) && all.findIndex((q) => q.at === p.at) === i);
}

/** Every day that can be chosen, by its distance from today. */
export function days(now: Date): { days: number; label: string }[] {
  return Array.from({ length: 366 }, (_, i) => ({ days: i, label: dayLabel(timeOn(now, i, 0), now) }));
}

/** Quarters of an hour that are still ahead on that day. */
export function times(now: Date, day: number): { minutes: number; label: string }[] {
  const all = Array.from({ length: 96 }, (_, i) => ({ minutes: i * 15, label: hm(i * 15) }));
  return all.filter((t) => ahead(timeOn(now, day, t.minutes), now));
}

function dayLabel(unix: number, now: Date): string {
  const d = new Date(unix * 1000);
  for (const [i, name] of [strings.sendLater.today, strings.sendLater.tomorrowDay].entries())
    if (d.toDateString() === new Date(now.getFullYear(), now.getMonth(), now.getDate() + i).toDateString()) return name;
  const day = `${WEEKDAYS[d.getDay()]} ${d.getDate()} ${MONTHS[d.getMonth()]}`;
  return d.getFullYear() === now.getFullYear() ? day : `${day} ${d.getFullYear()}`;
}

/** "Tomorrow, 08:00" or "Mon 4 Jan 2027, 08:00". */
export function formatSendTime(unix: number, now: Date): string {
  const d = new Date(unix * 1000);
  return `${dayLabel(unix, now)}, ${hm(d.getHours() * 60 + d.getMinutes())}`;
}
