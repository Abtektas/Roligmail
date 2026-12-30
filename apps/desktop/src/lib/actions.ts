import { writable } from 'svelte/store';
import { api, type ActionName, type Id, type Scope, type Thread } from './api';
import { confirmDelete } from './ConfirmDialog.svelte';
import { strings } from './strings';
import { showToast } from './toast';

export function rowActions(scope: Scope, unread: boolean, starred: boolean): ActionName[] {
  if (scope === 'trash') return ['restore', 'delete_forever'];
  if (scope === 'spam') return ['not_spam', 'delete_forever'];
  return [starred ? 'unstar' : 'star', 'archive', 'trash', unread ? 'mark_read' : 'mark_unread'];
}

export function menuActions(scope: Scope, unread: boolean, starred: boolean): ActionName[] {
  const rows = rowActions(scope, unread, starred);
  return scope === 'mail' ? [...rows, 'spam'] : rows;
}

export function toolbarActions(scope: Scope): ActionName[] {
  if (scope === 'trash') return ['restore', 'delete_forever', 'mark_unread'];
  if (scope === 'spam') return ['not_spam', 'delete_forever', 'mark_unread'];
  return ['archive', 'spam', 'trash', 'mark_unread'];
}

export function undoable(a: ActionName): boolean {
  return a === 'archive' || a === 'trash' || a === 'spam' || a === 'restore' || a === 'not_spam' || a === 'unstar';
}

/**
 * Run an action. A rejected `api.act` propagates to the caller and shows no toast.
 * An empty token (nothing to act on) shows no toast either: its Undo would do nothing.
 * Resolves `false` when the user cancelled the delete-forever dialog and nothing was sent.
 */
export async function perform(thrid: Id, scope: Scope, action: ActionName): Promise<boolean> {
  if (action === 'delete_forever' && !(await confirmDelete())) return false;
  const token = await api.act(thrid, scope, action);
  if (undoable(action) && token.length > 0) {
    showToast(strings.toasts[action as keyof typeof strings.toasts], token);
  }
  return true;
}

/** A failed action for the banner to show; `null` when there is none. */
export const actionError = writable<{ text: string } | null>(null);

/** Banner text for a failed action; `kind` is an action name or the core op kind (`not_spam`, `delete_forever`). */
export function failureText(kind: string, subject: string): string {
  return strings.actionFailed(kind.replaceAll('_', ' '), subject);
}

export function reportActionError(action: ActionName, subject: string) {
  actionError.set({ text: failureText(action, subject) });
}

/** What an action needs of a conversation. */
export type Mail = Pick<Thread, 'thrid' | 'subject'>;

/** Runs `command` on each, one after another. Returns those it worked for and the tokens to undo it; the others go to the banner. */
export async function forEach(mails: Mail[], kind: string, command: (id: Id) => Promise<Id[]>): Promise<{ done: Mail[]; changed: number; token: Id[] }> {
  const done: Mail[] = [];
  const failed: Mail[] = [];
  const token: Id[] = [];
  let changed = 0;
  for (const mail of mails) {
    try {
      const ops = await command(mail.thrid);
      token.push(...ops);
      if (ops.length) changed++;
      done.push(mail);
    } catch {
      failed.push(mail);
    }
  }
  if (failed.length === 1) actionError.set({ text: failureText(kind, failed[0].subject || strings.noSubject) });
  else if (failed.length) actionError.set({ text: strings.many.failed(kind.replaceAll('_', ' '), failed.length) });
  return { done, changed, token };
}

/** An action on one or more conversations, with one toast and one Undo. Returns those it was sent for. */
export async function performAll(mails: Mail[], scope: Scope, action: ActionName): Promise<Mail[]> {
  if (mails.length === 1) {
    const [mail] = mails;
    return (await performReporting(mail.thrid, scope, action, mail.subject || strings.noSubject)) ? mails : [];
  }
  if (action === 'delete_forever' && !(await confirmDelete(mails.length))) return [];
  const { done, changed, token } = await forEach(mails, action, (id) => api.act(id, scope, action));
  if (undoable(action) && changed) {
    showToast(changed === 1 ? strings.toasts[action as keyof typeof strings.toasts] : strings.many.done[action as keyof typeof strings.many.done](changed), token);
  }
  return done;
}

/** `perform` for the UI: a rejection becomes `actionError`. True only when the action was sent (false on failure or cancel). */
export async function performReporting(
  thrid: Id,
  scope: Scope,
  action: ActionName,
  subject: string,
): Promise<boolean> {
  try {
    return await perform(thrid, scope, action);
  } catch {
    reportActionError(action, subject);
    return false;
  }
}
