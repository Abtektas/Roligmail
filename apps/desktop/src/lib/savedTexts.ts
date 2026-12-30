import type { SavedText } from './api';
import { strings } from './strings';

/** Longest text, in characters of HTML. */
const MAX = 100_000;

/** `html` without pictures: their files belong to one mail. */
function withoutPictures(html: string): string {
  const body = new DOMParser().parseFromString(html, 'text/html').body;
  for (const img of body.querySelectorAll('img')) img.remove();
  return body.textContent?.trim() ? body.innerHTML : '';
}

/** The list with `name` in the place of `old`, or as a new one. By name; throws what is wrong. */
export function withText(list: SavedText[], old: SavedText | null, name: string, html: string): SavedText[] {
  const text = { name: name.trim(), html: withoutPictures(html) };
  const others = list.filter((t) => t.name !== old?.name);
  if (others.some((t) => t.name.toLowerCase() === text.name.toLowerCase())) throw strings.savedTexts.taken;
  if (!text.html) throw strings.savedTexts.empty;
  if (text.html.length > MAX) throw strings.savedTexts.tooLong;
  return [...others, text].sort((a, b) => a.name.localeCompare(b.name));
}
