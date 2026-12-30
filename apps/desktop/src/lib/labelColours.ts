import { get, writable } from 'svelte/store';
import { actionError } from './actions';
import { api, type AccountNo } from './api';
import { strings } from './strings';

/** Those that the core knows. Each can be told from the background of both themes. */
export const COLOURS = {
  red: '#dd4f49',
  orange: '#cf7518',
  yellow: '#ab8a00',
  green: '#35955a',
  teal: '#1d8f9e',
  blue: '#4a7be8',
  purple: '#9a63e6',
  pink: '#d2559a',
};
export type Colour = keyof typeof COLOURS;

/** Of each account, by the name of the label. */
export const labelColours = writable<Record<AccountNo, Record<string, string>>>({});

export async function loadColours(accounts: AccountNo[]) {
  const read = await Promise.all(accounts.map(async (a) => [a, await api.labelColours(a).catch(() => get(labelColours)[a] ?? {})] as const));
  labelColours.set(Object.fromEntries(read));
}

/** What to paint the label `name` with. In several accounts: that of the first where it has one. */
export function paint(all: Record<AccountNo, Record<string, string>>, accounts: AccountNo[], name: string): string | undefined {
  const colour = accounts.map((a) => all[a]?.[name]).find((c) => c);
  return COLOURS[colour as Colour];
}

export async function setColour(account: AccountNo, name: string, colour: Colour | null) {
  try {
    await api.setLabelColour(account, name, colour);
  } catch {
    actionError.set({ text: strings.colours.failed(name) });
  }
  await loadColours(Object.keys(get(labelColours)).map(Number));
}
