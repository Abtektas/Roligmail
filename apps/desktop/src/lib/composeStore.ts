import { writable } from 'svelte/store';
import { api, type DraftDto, type DraftSummary, type Id, type Sending } from './api';
import { splitQuote } from './compose';
import { actionError } from './actions';
import { confirm } from './ConfirmDialog.svelte';
import { formatSendTime } from './sendLater';
import { strings } from './strings';
import { showToast } from './toast';

/**
 * The one compose panel. Opening another replaces it; the panel being
 * replaced saves itself as a draft. `n` makes each opening a new panel.
 */
export const composer = writable<{ draft: DraftDto; quote: string; n: number; caret?: number | null } | null>(null);
let opened = 0;

/** `caret` is for a panel that is shown again: where the cursor was, or `null` if it was elsewhere. */
export function openComposer(draft: DraftDto, caret?: number | null) {
  composer.set({ draft, quote: splitQuote(draft.html).quote, n: ++opened, caret });
}

/** Every open compose panel, also a reply box in a thread. */
export const panels = new Set<Panel>();
type Panel = {
  id: () => Id | null;
  focus: () => void;
  focused: () => boolean;
  save: () => Promise<void>;
  discard: () => Promise<void>;
};

/** Before the app quits: saves every open panel, whatever fails. */
export async function saveAll(): Promise<void> {
  // An address counts once its field loses the focus.
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
  await Promise.allSettled([...panels].map((p) => p.save()));
}

/** Whether files dropped on the window go to this panel: one only, the one in use or else the newest. */
export const takesDrop = (p: Panel) => p === ([...panels].find((q) => q.focused()) ?? [...panels].at(-1));

export const panelOf = (id: Id | null) => [...panels].find((p) => p.id() === id);

/**
 * Takes back a mail that waits for its time, so that it can be edited: an edit
 * would not reach what goes out. `false`: the user keeps it, or it has gone out.
 */
export async function unschedule(row: DraftSummary): Promise<boolean> {
  if (!row.sendAt || !row.outboxId) return true;
  const text = strings.sendLater;
  const when = formatSendTime(row.sendAt, new Date());
  if (!(await confirm({ title: text.editTitle, body: text.editBody(when), ok: text.edit }))) return false;
  return stop(row.outboxId);
}

/** Stops a send. `false`: too late, and the user is told. */
export async function stop(outboxId: Id): Promise<boolean> {
  const stopped = await api.cancelSend(outboxId);
  if (!stopped) showToast(strings.alreadySent, null);
  return stopped;
}

/** Opens a saved draft. If a panel has it already, that one may hold newer text: go there. */
export function openSaved(draft: DraftDto) {
  const open = panelOf(draft.id);
  if (open) open.focus();
  else openComposer(draft);
}

export function closeComposer() {
  composer.set(null);
}

/** "Sending… Undo" for as long as it can be undone, or when it goes out (`at`). Undo puts the draft back in a panel. */
export function showSendToast([outboxId, undoSecs]: Sending, draftId: Id, at: number | null = null, onundone = () => {}) {
  showToast(at === null ? strings.sendingUndo : strings.sendLater.toast(formatSendTime(at, new Date())), null, {
    ms: undoSecs * 1000,
    undo: async () => {
      if (!(await stop(outboxId))) return;
      onundone();
      const d = await api.getDraft(draftId);
      if (d) openComposer(d);
    },
  });
}

/** Queues a saved draft and shows the send toast. False if it cannot be sent. */
export async function sendDraft(draftId: Id, rev: number, onundone?: () => void): Promise<boolean> {
  try {
    showSendToast(await api.send(draftId, rev, false), draftId, null, onundone);
    return true;
  } catch (e) {
    actionError.set({ text: String(e) });
    return false;
  }
}
