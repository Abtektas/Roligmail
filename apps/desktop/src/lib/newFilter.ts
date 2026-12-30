import { get, writable } from 'svelte/store';
import { accounts } from './accounts';
import { accountOf, api, type AccountNo, type Id, type Message } from './api';
import { strings } from './strings';
import { showToast } from './toast';

/** A filter that starts from a mail. Settings shows it, and takes it from here. */
export const newFilter = writable<{ account: AccountNo; from: string } | null>(null);

/** For mail from the sender of `m`. */
export function filterLike(account: AccountNo, m: Message | undefined) {
  const from = m?.from.address;
  if (from) newFilter.set({ account, from });
  else showToast(strings.prefs.filters.likeFailed, null);
}

/** For mail from the one who wrote last in the conversation, other than the user. */
export async function filterLikeThread(thrid: Id) {
  const account = accountOf(thrid);
  const own = get(accounts).find((a) => a.number === account)?.email.toLowerCase();
  const thread = await api.getThread(thrid).catch(() => null);
  const sent = thread?.messages.filter((m) => !m.draft && m.from.address?.toLowerCase() !== own);
  filterLike(account, sent?.at(-1));
}
