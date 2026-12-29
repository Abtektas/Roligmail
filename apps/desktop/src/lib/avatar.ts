/** Calm tints of the palette; dark text is readable on each of them in both themes. */
const TINTS = ['#abbdf9', '#d4cafe', '#e9c2ec', '#a9d8ea', '#f3c3d3', '#cbcdff'];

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
