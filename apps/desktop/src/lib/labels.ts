import { get } from 'svelte/store';
import { accounts } from './accounts';
import { forEach, type Mail } from './actions';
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

/** Moves them and says so, with Undo. Returns those that were moved. */
export async function moveTo(mails: Mail[], folder: string, title: string): Promise<Id[]> {
  const moved: Id[] = [];
  const { done, changed, token } = await forEach(mails, 'move', async (id) => {
    const ops = await api.moveToFolder(id, folder);
    if (ops.length) moved.push(id);
    return ops;
  });
  if (changed > 1) showToast(strings.many.moved(title, changed), token);
  else if (changed) showToast(strings.folders.moved(title), token);
  else if (done.length) showToast(strings.folders.there(title), null);
  return moved;
}

/** Makes the folder first. */
export async function moveToNew(mails: Mail[], name: string): Promise<Id[]> {
  let folder: string;
  try {
    folder = await api.createFolder(accountOf(mails[0].thrid), name);
  } catch (e) {
    showToast(strings.folders.createFailed(name, reason(e)), null);
    return [];
  }
  return moveTo(mails, folder, folder);
}

/** What the labels of an account are called: at Microsoft they are folders. */
export const wording = (labels: boolean) => (labels ? strings.labels : strings.folders);

/** Why the server or the app did not do it, without what kind of error it is. */
export const reason = (e: unknown) => String(e).replace(/^(refused|rejected by server|imap error): /, '');

/** Says what happened, with Undo. */
export async function setLabel(mails: Mail[], name: string, on: boolean) {
  const { changed, token } = await forEach(mails, on ? 'label' : 'unlabel', (id) => api.setLabel(id, name, on));
  if (!changed) return;
  const [one, many] = on ? [strings.labels.on, strings.many.on] : [strings.labels.off, strings.many.off];
  showToast(changed === 1 ? one(name) : many(name, changed), token);
}
