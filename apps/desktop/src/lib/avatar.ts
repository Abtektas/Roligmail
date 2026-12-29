/** Calm tints of the palette; dark text is readable on each of them in both themes. */
const TINTS = ['#a9c4fb', '#c9aefb', '#9bdcf0', '#aee0c2', '#f2b3d0', '#f3cf9f'];

/** Up to two initials of a name or an address; `?` when it has no letter or digit. */
export function initials(name: string): string {
  const words = name.replace(/@.*/, '').split(/[\s._-]+/);
  const firsts = words.map((w) => w.match(/[\p{L}\p{N}]/u)?.[0]).filter((c) => c !== undefined);
  return firsts.slice(0, 2).join('').toUpperCase() || '?';
}

/** The same sender always gets the same tint. */
export function tint(key: string): string {
  let h = 0;
  for (const c of key.toLowerCase()) h = (h * 31 + c.codePointAt(0)!) >>> 0;
  return TINTS[h % TINTS.length];
}
