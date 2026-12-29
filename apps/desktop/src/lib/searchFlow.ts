import type { AccountNo, Hit, Id } from './api';

export interface SearchApi {
  searchLocal(q: string, limit: number): Promise<Hit[]>;
  searchServer(account: AccountNo, q: string, limit: number, exclude: Id[]): Promise<Hit[]>;
}

export interface SearchState {
  query: string;
  local: Hit[];
  /** Hits from Gmail, shown under the "From Gmail" divider. */
  server: Hit[];
  localPending: boolean;
  serverPending: boolean;
  /** The accounts whose server gave no answer. */
  serverFailed: AccountNo[];
  /** The accounts whose server does not know this operator, such as `label`. */
  unknown: { word: string; accounts: AccountNo[] } | null;
}

const LIMIT = 50;

/**
 * Operators only Gmail understands; mirrors `SERVER_OPS` in
 * `crates/core/src/search.rs`. Such a query has no local answer.
 */
const SERVER_OPS = new Set([
  'label', 'in', 'is', 'older_than', 'newer_than', 'after', 'before', 'older', 'newer', 'cc', 'bcc',
  'filename', 'larger', 'smaller', 'size', 'category', 'list', 'deliveredto', 'rfc822msgid', 'around', 'has',
]);

export function isServerOnly(q: string): boolean {
  const tokens = q.match(/"[^"]*"?|\S+/g) ?? [];
  return tokens.some((tok) => {
    if (tok.startsWith('"')) return false;
    const m = tok.match(/^([A-Za-z_]+):(.+)$/);
    if (!m) return false;
    const op = m[1].toLowerCase();
    const value = m[2].toLowerCase();
    if (op === 'has' && value === 'attachment') return false;
    if (op === 'is' && (value === 'unread' || value === 'starred')) return false;
    return SERVER_OPS.has(op);
  });
}

let generation = 0;

/**
 * Local hits first, at once; then, when there are fewer than LIMIT (or
 * only Gmail can answer), Gmail's extra hits. Each of `accounts` is asked on
 * its own: a slow or a failing one does not hold back the others. A newer
 * `run` makes every later result of this one disappear.
 */
export function run(q: string, api: SearchApi, accounts: AccountNo[], onUpdate: (s: SearchState) => void): void {
  const gen = ++generation;
  const live = () => gen === generation;
  const state: SearchState = {
    query: q,
    local: [],
    server: [],
    localPending: true,
    serverPending: false,
    serverFailed: [],
    unknown: null,
  };
  const emit = () => live() && onUpdate({ ...state });

  const server = (limit: number) => {
    state.serverPending = true;
    emit();
    let waiting = accounts.length;
    for (const account of accounts) {
      const known = state.local.filter((h) => h.account === account).map((h) => h.thrid);
      api
        .searchServer(account, q, limit, known)
        .then(
          (hits) => {
            const other = state.server;
            state.server = other.length ? [...other, ...hits].sort((a, b) => b.date - a.date) : hits;
          },
          (e) => {
            const word = /^unknown-word:(.+)$/.exec(String(e))?.[1];
            if (word) state.unknown = { word, accounts: [...(state.unknown?.accounts ?? []), account] };
            else state.serverFailed = [...state.serverFailed, account];
          },
        )
        .finally(() => {
          state.serverPending = --waiting > 0;
          emit();
        });
    }
  };

  if (isServerOnly(q)) {
    state.localPending = false;
    server(LIMIT);
    return;
  }
  emit();
  api.searchLocal(q, LIMIT).then(
    (hits) => {
      if (!live()) return;
      state.local = hits;
      state.localPending = false;
      if (hits.length < LIMIT) server(LIMIT - hits.length);
      else emit();
    },
    () => {
      if (!live()) return;
      state.localPending = false;
      server(LIMIT);
    },
  );
}
