import { actionError, forEach, type Mail } from './actions';
import { api, type Id } from './api';
import { formatSendTime } from './sendLater';
import { strings } from './strings';
import { showToast } from './toast';

/** Takes the conversations out of the Inbox until `at` and says so, with Undo. Returns those it worked for. */
export async function snooze(mails: Mail[], at: number): Promise<Id[]> {
  const { done } = await forEach(mails, 'snooze', async (id) => (await api.snooze(id, at), []));
  const ids = done.map((m) => m.thrid);
  const when = formatSendTime(at, new Date());
  const undo = async () => void (await Promise.all(ids.map((id) => api.snooze(id, null))));
  if (ids.length) showToast(ids.length === 1 ? strings.snooze.done(when) : strings.many.snoozed(ids.length, when), null, { undo });
  return ids;
}

/** Puts it back where it was. False if that failed. */
export async function unsnooze(thrid: Id): Promise<boolean> {
  try {
    await api.snooze(thrid, null);
    return true;
  } catch {
    actionError.set({ text: strings.snooze.failed });
    return false;
  }
}
