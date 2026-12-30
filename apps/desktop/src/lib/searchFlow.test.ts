import { vi } from 'vitest';
import { isServerOnly, run, type SearchApi, type SearchState } from './searchFlow';
import type { Hit } from './api';

const hit = (thrid: string, account = 1, date = 1): Hit => ({
  account,
  thrid,
  msgid: thrid,
  from: { name: null, address: 'a@x.no', raw: '' },
  date,
  subject: [{ text: 's', hit: false }],
  snippet: [],
  hasAttachments: false,
});

function deferred<T>() {
  let resolve!: (v: T) => void;
  const promise = new Promise<T>((r) => (resolve = r));
  return { promise, resolve };
}

const settle = () => new Promise((r) => setTimeout(r, 0));

test('local_first_then_server', async () => {
  const server = deferred<Hit[]>();
  const api: SearchApi = {
    searchLocal: vi.fn().mockResolvedValue([hit('1')]),
    searchServer: vi.fn().mockReturnValue(server.promise),
  };
  const updates: SearchState[] = [];
  run('northwind', api, [1], (s) => updates.push(structuredClone(s)));
  await settle();
  expect(updates.at(-1)).toMatchObject({ local: [hit('1')], server: [], serverPending: true });
  expect(api.searchServer).toHaveBeenCalledWith(1, 'northwind', 49, ['1']);
  server.resolve([hit('2')]);
  await settle();
  expect(updates.at(-1)).toMatchObject({ local: [hit('1')], server: [hit('2')], serverPending: false });
});

test('stale_server_results_dropped', async () => {
  const first = deferred<Hit[]>();
  const api: SearchApi = {
    searchLocal: vi.fn().mockResolvedValue([]),
    searchServer: vi.fn().mockReturnValueOnce(first.promise).mockResolvedValue([]),
  };
  const a: SearchState[] = [];
  const b: SearchState[] = [];
  run('first', api, [1], (s) => a.push(structuredClone(s)));
  await settle();
  run('second', api, [1], (s) => b.push(structuredClone(s)));
  first.resolve([hit('9')]);
  await settle();
  expect(a.some((s) => s.server.length > 0)).toBe(false);
  expect(b.flatMap((s) => s.server)).toEqual([]);
});

test('server_only_query_skips_local_wait', async () => {
  const local = deferred<Hit[]>();
  const api: SearchApi = {
    searchLocal: vi.fn().mockReturnValue(local.promise),
    searchServer: vi.fn().mockResolvedValue([hit('5')]),
  };
  const updates: SearchState[] = [];
  run('label:work older_than:1y', api, [1], (s) => updates.push(structuredClone(s)));
  await settle();
  expect(api.searchLocal).not.toHaveBeenCalled();
  expect(api.searchServer).toHaveBeenCalledWith(1, 'label:work older_than:1y', 50, []);
  expect(updates.at(-1)).toMatchObject({ local: [], server: [hit('5')], serverPending: false });
});

test('is_unread_and_is_starred_are_answered_here', () => {
  for (const q of ['is:unread', 'IS:Starred invoice', 'has:attachment']) expect(isServerOnly(q)).toBe(false);
  for (const q of ['is:important', 'is:unread label:work']) expect(isServerOnly(q)).toBe(true);
});

test('a_word_the_server_does_not_know_is_no_failure', async () => {
  const searchServer = vi.fn(async (account: number): Promise<Hit[]> => {
    if (account === 2) throw 'unknown-word:label';
    return [hit('1-5')];
  });
  let last!: SearchState;
  run('label:work', { searchLocal: vi.fn(), searchServer }, [1, 2], (s) => (last = structuredClone(s)));
  await settle();
  expect([last.server.length, last.serverFailed, last.unknown]).toEqual([1, [], { word: 'label', accounts: [2] }]);
});

test('each_account_is_asked_with_its_own_hits_and_one_that_fails_hides_nothing', async () => {
  const slow = deferred<Hit[]>();
  const searchServer = vi.fn((account: number): Promise<Hit[]> => {
    if (account === 1) return slow.promise;
    return account === 2 ? Promise.resolve([hit('2-8', 2, 80), hit('2-3', 2, 30)]) : Promise.reject('offline');
  });
  const api: SearchApi = { searchLocal: vi.fn().mockResolvedValue([hit('2-1', 2), hit('1-1'), hit('1-2')]), searchServer };
  let last!: SearchState;
  run('roof', api, [1, 2, 3], (s) => (last = structuredClone(s)));
  await settle();
  expect(searchServer.mock.calls).toEqual([
    [1, 'roof', 47, ['1-1', '1-2']],
    [2, 'roof', 47, ['2-1']],
    [3, 'roof', 47, []],
  ]);
  const ids = () => last.server.map((h) => h.thrid);
  expect([ids(), last.serverPending, last.serverFailed]).toEqual([['2-8', '2-3'], true, [3]]);
  slow.resolve([hit('1-9', 1, 90), hit('1-5', 1, 50)]);
  await settle();
  expect([ids(), last.serverPending, last.serverFailed]).toEqual([['1-9', '2-8', '1-5', '2-3'], false, [3]]);
});
