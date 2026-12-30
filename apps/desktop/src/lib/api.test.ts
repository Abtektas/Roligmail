import { vi } from 'vitest';

const invoke = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

import { api, showAccount } from './api';
import { emptyDraft } from './compose';

beforeEach(() => void invoke.mockReset().mockResolvedValue(null));
afterEach(() => showAccount(1));

test('commands_that_name_no_id_go_to_the_account_the_window_shows', () => {
  showAccount(2);
  const calls: [string, () => unknown][] = [
    ['health', () => api.health()],
    ['unread_counts', api.unreadCounts],
    ['list_threads', () => api.listThreads('primary', null, 10, null)],
    ['search_local', () => api.searchLocal('q', 10)],
    ['list_drafts', api.listDrafts],
  ];
  for (const [name, call] of calls) {
    call();
    expect(invoke).toHaveBeenLastCalledWith(name, expect.objectContaining({ account: 2 }));
  }
});

test('settings_and_diagnostics_can_be_for_an_account_the_window_does_not_show', () => {
  const calls: [string, () => unknown][] = [
    ['health', () => api.health(2)],
    ['diagnostics', () => api.diagnostics(2)],
    ['unread_counts', () => api.unreadCounts(2)],
    ['list_drafts', () => api.listDrafts(2)],
    ['search_server', () => api.searchServer(2, 'q', 10, [])],
    ['create_folder', () => api.createFolder(2, 'a')],
    ['sync_now', () => api.syncNow(2)],
    ['allowed_senders', () => api.allowedSenders(2)],
    ['forget_sender', () => api.forgetSender(2, 'a@x.no')],
    ['label_colours', () => api.labelColours(2)],
    ['set_label_colour', () => api.setLabelColour(2, 'a', 'red')],
    ['filters', () => api.filters(2)],
    ['save_filter', () => api.saveFilter(2, { id: 0, from: 'a', to: '', subject: '', text: '', label: '', archive: true, read: false, star: false })],
    ['run_filter', () => api.runFilter(2, 1)],
    ['remove_filter', () => api.removeFilter(2, 1)],
    ['add_send_as', () => api.addSendAs(2, 'a@x.no')],
    ['set_signature', () => api.setSignature(2, '<p>Ada</p>')],
    ['remove_send_as', () => api.removeSendAs(2, 'a@x.no')],
    ['storage', () => api.storage(2)],
    ['clear_kept', () => api.clearKept(2, 'images')],
  ];
  for (const [name, call] of calls) {
    call();
    expect(invoke).toHaveBeenLastCalledWith(name, expect.objectContaining({ account: 2 }));
  }
});

test('with_all_accounts_only_reading_is_for_all_and_a_new_mail_is_from_one', () => {
  showAccount(2, true);
  for (const call of [() => api.listThreads('primary', null, 10, null), () => api.searchLocal('q', 10)]) {
    void call();
    expect(invoke).toHaveBeenLastCalledWith(expect.anything(), expect.objectContaining({ account: null }));
  }
  expect(emptyDraft().account).toBe(2);
  showAccount(1);
  void api.searchLocal('q', 10);
  expect(invoke).toHaveBeenLastCalledWith('search_local', expect.objectContaining({ account: 1 }));
});

test('a_draft_keeps_its_account_when_the_window_shows_another', () => {
  showAccount(2);
  const draft = emptyDraft();
  showAccount(1);
  expect(draft.account).toBe(2);
  void api.saveDraft(draft);
  expect(invoke).toHaveBeenLastCalledWith('save_draft', { draft });
  void api.pickAttachments(draft.account);
  expect(invoke).toHaveBeenLastCalledWith('pick_attachments', { account: 2 });
  void api.attachFiles(draft.account, ['/a']);
  expect(invoke).toHaveBeenLastCalledWith('attach_files', { account: 2, paths: ['/a'] });
  void api.addressSuggestions(draft.account, 'a');
  expect(invoke).toHaveBeenLastCalledWith('address_suggestions', { account: 2, prefix: 'a' });
  const bytes = new Uint8Array([1]);
  void api.addInlineImage(draft.account, bytes);
  expect(invoke).toHaveBeenLastCalledWith('add_inline_image', bytes, { headers: { account: '2' } });
});
