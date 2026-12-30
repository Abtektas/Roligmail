import { actionError } from './actions';
import { api, type Id } from './api';
import { formatSendTime } from './sendLater';
import { strings } from './strings';
import { showToast } from './toast';

/** Takes the conversation out of the Inbox until `at` and says so, with Undo. True if it worked. */
export async function snooze(thrid: Id, at: number): Promise<boolean> {
  try {
    await api.snooze(thrid, at);
  } catch {
    actionError.set({ text: strings.snooze.failed });
    return false;
  }
  showToast(strings.snooze.done(formatSendTime(at, new Date())), null, { undo: () => api.snooze(thrid, null) });
  return true;
}

/** Puts it back where it was. */
export async function unsnooze(thrid: Id) {
  try {
    await api.snooze(thrid, null);
  } catch {
    actionError.set({ text: strings.snooze.failed });
  }
}
