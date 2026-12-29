import { healthStatus, worst } from './healthStatus';
import { strings } from './strings';
import type { Health } from './api';

const base: Health = { lastSuccessAt: 0, connected: true, warning: null, pendingBodies: 0, syncBusy: false, pendingOps: 0, failedOps: 0, problem: null };
const now = 1_800_000_000;

test('sync_warning_counts_wall_clock_time', () => {
  // The core wrote "5 min" when it warned; the Mac then slept for 10 h.
  const h = { ...base, connected: false, warning: 'No successful sync for 5 min', lastSuccessAt: now - 10 * 3600 };
  expect(healthStatus(h, now)).toBe('No successful sync for 10 h');
  expect(healthStatus(h, now + 3600)).toBe('No successful sync for 11 h');
  expect(healthStatus({ ...h, lastSuccessAt: now - 12 * 60 }, now)).toBe('No successful sync for 12 min');
});

test('health_status_lines', () => {
  expect(healthStatus({ ...base, lastSuccessAt: now - 10 }, now)).toBe('Updated just now');
  expect(healthStatus({ ...base, lastSuccessAt: now - 3 * 60 }, now)).toBe('Updated 3 min ago');
  expect(healthStatus({ ...base, lastSuccessAt: now, connected: false }, now)).toBe('Offline');
  expect(healthStatus({ ...base, lastSuccessAt: null, warning: 'Never synced' }, now)).toBe(strings.initialSync);
});

test('failed_first_sync_is_not_shown_as_a_download', () => {
  const never = { ...base, connected: false, lastSuccessAt: null };
  expect(healthStatus(never, now)).toBe(strings.initialSync);
  expect(healthStatus({ ...never, problem: { kind: 'failed', detail: 'no route' } }, now)).toBe(strings.initialSyncFailed);
  expect(healthStatus({ ...never, problem: { kind: 'keychain', detail: 'locked' } }, now)).toBe(strings.keychainStatus);
  expect(healthStatus({ ...never, problem: { kind: 'signed_out' } }, now)).toBe(strings.notSignedIn);
});

test('the_account_in_trouble_stands_for_all', () => {
  const fine = { ...base, lastSuccessAt: now };
  const all = [
    { ...fine, account: 1 },
    { ...fine, account: 2, lastSuccessAt: now - 60 },
    { ...fine, account: 3, connected: false },
    { ...fine, account: 4, warning: 'late' },
    { ...fine, account: 5, lastSuccessAt: null },
    { ...fine, account: 6, problem: { kind: 'signed_out' as const } },
  ];
  for (let n = 6; n > 1; n--) expect(worst(all.slice(0, n))?.account).toBe(n);
  expect(worst([])).toBeNull();
});
