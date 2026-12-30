import { get } from 'svelte/store';
import { accounts } from './accounts';
import { actionError, failureText } from './actions';
import { accountOf, api, type AccountNo, type Id } from './api';
import { strings } from './strings';
import { showToast } from './toast';

export interface LabelRow {
  /** The full name. */
  name: string;
  /** Without the labels above it that are listed too. */
  short: string;
  depth: number;
}

/** The names of `accounts`, each once. `null`: none could be read. */
export async function labelsOf(accounts: AccountNo[]): Promise<string[] | null> {
  const read = await Promise.allSettled(accounts.map((a) => api.labels(a)));
  const lists = read.flatMap((r) => (r.status === 'fulfilled' ? [r.value] : []));
  if (accounts.length && !lists.length) return null;
  return lists.length > 1 ? [...new Set(lists.flat())].sort((a, b) => a.localeCompare(b)) : (lists[0] ?? []);
}

/** `a/b` goes under `a` if there is a label `a`, as in Gmail. */
export function labelTree(names: string[]): LabelRow[] {
  const all = new Set(names);
  const above = (name: string): string[] => {
    const at = [...name.matchAll(/\//g)].map((m) => name.slice(0, m.index));
    return at.filter((n) => all.has(n));
  };
  // By their parts: "a b" must not come between "a" and "a/b".
  const parts = (name: string) => name.toLowerCase().split('/');
  const compare = (a: string[], b: string[]): number => {
    for (let i = 0; i < Math.min(a.length, b.length); i++) {
      const c = a[i].localeCompare(b[i]);
      if (c) return c;
    }
    return a.length - b.length;
  };
  return [...names]
    .sort((a, b) => compare(parts(a), parts(b)))
    .map((name) => {
      const parents = above(name);
      const parent = parents.at(-1);
      return { name, short: parent ? name.slice(parent.length + 1) : name, depth: parents.length };
    });
}

/** Whether labels can be put on this conversation: not at Microsoft, where they are folders. */
export const canLabel = (thrid: Id) => get(accounts).some((a) => a.number === accountOf(thrid) && a.labels);

/** Whether this conversation can be moved to a folder: at Microsoft. */
export const canMove = (thrid: Id) => get(accounts).some((a) => a.number === accountOf(thrid) && !a.labels);

/** Moves it and says so, with Undo. True if it was moved. */
export async function moveTo(thrid: Id, folder: string, title: string, subject: string): Promise<boolean> {
  try {
    const token = await api.moveToFolder(thrid, folder);
    showToast(token.length ? strings.folders.moved(title) : strings.folders.there(title), token.length ? token : null);
    return token.length > 0;
  } catch {
    actionError.set({ text: failureText('move', subject) });
    return false;
  }
}

/** Makes the folder first. */
export async function moveToNew(thrid: Id, name: string, subject: string): Promise<boolean> {
  let folder: string;
  try {
    folder = await api.createFolder(accountOf(thrid), name);
  } catch (e) {
    showToast(strings.folders.createFailed(name, reason(e)), null);
    return false;
  }
  return moveTo(thrid, folder, folder, subject);
}

/** What the labels of an account are called: at Microsoft they are folders. */
export const wording = (labels: boolean) => (labels ? strings.labels : strings.folders);

/** Why the server or the app did not do it, without what kind of error it is. */
export const reason = (e: unknown) => String(e).replace(/^(refused|rejected by server|imap error): /, '');

/** Says what happened, with Undo. */
export async function setLabel(thrid: Id, name: string, on: boolean, subject: string) {
  try {
    const token = await api.setLabel(thrid, name, on);
    if (token.length) showToast(on ? strings.labels.on(name) : strings.labels.off(name), token);
  } catch {
    actionError.set({ text: failureText(on ? 'label' : 'unlabel', subject) });
  }
}
