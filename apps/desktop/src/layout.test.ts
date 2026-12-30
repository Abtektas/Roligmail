import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { vi } from 'vitest';

vi.mock('./lib/api', async (orig) => ({
  ...(await orig<typeof import('./lib/api')>()),
  onEvent: vi.fn(() => Promise.resolve(() => {})),
}));

import App from './App.svelte';
import { api, onEvent, type Appearance, type Thread } from './lib/api';
import { appearance } from './lib/appearance';
import { defaults } from './lib/settings/testSettings';
import { linux } from './lib/platform';
import { strings } from './lib/strings';

const look: Appearance = { theme: 'system', density: 'comfortable', textSize: 'normal', mailWidth: 'comfortable' };
const now = Math.floor(Date.now() / 1000);
const mail = (i: number): Thread => ({
  account: 1,
  thrid: String(i),
  subject: `Subject ${i}`,
  snippet: '',
  participants: [{ name: `Sender ${i}`, address: `s${i}@example.com`, raw: '' }],
  lastDate: now - i * 60,
  messageCount: 1,
  unread: false,
  hasAttachments: false,
  starred: false,
  labels: [],
});

const withMessage = (id: string) => ({
  thrid: id,
  subject: `Opened ${id}`,
  scope: 'mail' as const,
  scopes: ['mail' as const],
  messages: [
    { msgid: `m${id}`, from: { name: 'Writer', address: 'w@example.com', raw: '' }, to: [], cc: [], date: now, snippet: null, hasAttachments: false, unread: false, starred: false, labels: [], draft: false },
  ],
});

/** Opens mail 1 with a reply under it. */
async function replyToFirst() {
  vi.mocked(api.getThread).mockImplementation(async (id) => withMessage(id));
  vi.spyOn(api, 'loadBody').mockResolvedValue({ remoteCount: 1, spam: false, attachments: [], summaryRoom: null, security: null });
  vi.spyOn(api, 'newReply').mockRejectedValue('offline');
  await fireEvent.click(row(1));
  await flush();
  await fireEvent.click(screen.getByRole('button', { name: /^Reply to/ }));
  await flush();
  expect(screen.getByText('offline')).toBeTruthy();
}

const flush = async () => {
  for (let i = 0; i < 20; i++) {
    await Promise.resolve();
    await tick();
  }
};
const later = async (ms: number) => {
  await vi.advanceTimersByTimeAsync(ms);
  await flush();
};
const row = (i: number) => screen.getByText(`Sender ${i}`).closest<HTMLButtonElement>('button.open')!;
const title = () => screen.queryByRole('heading', { name: /^Opened/ })?.textContent;
const setWidth = (px: number) => Object.defineProperty(window, 'innerWidth', { value: px, configurable: true, writable: true });

beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
  setWidth(1280);
  appearance.set(look);
  Element.prototype.scrollTo = () => {};
  Element.prototype.scrollIntoView = () => {};
  // jsdom lays nothing out, and the list shows only rows that fit its height.
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(600);
  vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(340);
  vi.spyOn(api, 'accounts').mockResolvedValue([{ number: 1, email: 'u@example.com', open: true, labels: true }]);
  vi.spyOn(api, 'settings').mockResolvedValue([{ ...defaults, appearance: look }, { login: false, loginPossible: false, language: 'en', version: '0.1.0', updates: true }]);
  vi.spyOn(api, 'health').mockResolvedValue({
    lastSuccessAt: null,
    connected: true,
    warning: null,
    pendingBodies: 0,
    syncBusy: false,
    pendingOps: 0,
    failedOps: 0,
    problem: null,
  });
  vi.spyOn(api, 'unreadCounts').mockResolvedValue({ primary: 0, promotions: 0, spam: 0 });
  vi.spyOn(api, 'listThreads').mockResolvedValue([1, 2, 3, 4].map(mail));
  vi.spyOn(api, 'getThread').mockImplementation(async (id) => ({ thrid: id, subject: `Opened ${id}`, scope: 'mail', scopes: ['mail'], messages: [] }));
  vi.spyOn(api, 'listDrafts').mockResolvedValue([]);
  vi.spyOn(api, 'threadOpen').mockResolvedValue();
  vi.spyOn(api, 'takeTarget').mockResolvedValue(null);
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

test('arrow_keys_open_only_the_mail_they_stop_at', async () => {
  render(App);
  await flush();
  for (let i = 0; i < 3; i++) await fireEvent.keyDown(window, { key: 'ArrowDown' });
  expect(api.getThread).not.toHaveBeenCalled();
  await later(200);
  expect(vi.mocked(api.getThread).mock.calls).toEqual([['3']]);
  expect(title()).toBe('Opened 3');
  expect(row(3).getAttribute('aria-current')).toBe('true');
});

test('enter_on_another_button_does_not_open_a_mail', async () => {
  render(App);
  await flush();
  await fireEvent.click(row(1));
  await flush();
  await fireEvent.keyDown(window, { key: 'ArrowDown' });
  await fireEvent.keyDown(screen.getByRole('button', { name: strings.views.sent }), { key: 'Enter' });
  await flush();
  expect(title()).toBe('Opened 1');
  row(1).focus();
  await fireEvent.keyDown(row(1), { key: 'ArrowDown' });
  await flush();
  expect(document.activeElement).toBe(row(3));
  await fireEvent.keyDown(row(3), { key: 'ArrowUp' });
  await fireEvent.keyDown(row(2), { key: 'Enter' });
  await flush();
  expect(title()).toBe('Opened 2');
});

test('stars_in_the_list_and_the_starred_view', async () => {
  const act = vi.spyOn(api, 'act').mockResolvedValue(['5']);
  const undo = vi.spyOn(api, 'undo').mockResolvedValue();
  render(App);
  await flush();
  const inRow = (i: number, name: string) => within(row(i).closest<HTMLElement>('.row')!).queryByRole('button', { name, hidden: true })!;
  const { star, unstar } = strings.actionTips;
  await fireEvent.click(inRow(2, star));
  await flush();
  expect(act).toHaveBeenLastCalledWith('2', 'mail', 'star');
  expect(within(row(2)).getByRole('img', { name: strings.starred })).toBeTruthy();
  await fireEvent.click(inRow(2, unstar));
  await flush();
  expect(within(row(2)).queryByRole('img', { name: strings.starred })).toBeNull();

  vi.mocked(api.listThreads).mockResolvedValue([1, 2].map((i) => ({ ...mail(i), starred: true })));
  await fireEvent.click(screen.getByRole('button', { name: strings.views.starred }));
  await flush();
  expect(api.listThreads).toHaveBeenLastCalledWith('starred', null, 100, null);
  await fireEvent.click(inRow(1, unstar));
  await flush();
  expect(screen.queryByText('Sender 1')).toBeNull();
  expect(row(2)).toBeTruthy();
  await fireEvent.click(screen.getByRole('button', { name: strings.undo }));
  expect(undo).toHaveBeenLastCalledWith(['5']);
});

test('the_unread_filter_keeps_what_is_read_until_it_is_off', async () => {
  const act = vi.spyOn(api, 'act').mockResolvedValue(['5']);
  render(App);
  await flush();
  const heading = () => screen.getByRole('heading', { level: 1, name: /^(Inbox|Unread|Sent)$/ }).textContent;
  const filter = () => screen.getByRole('button', { name: strings.onlyUnread });
  vi.mocked(api.listThreads).mockResolvedValue([1, 2, 3].map((i) => ({ ...mail(i), unread: true })));
  await fireEvent.click(filter());
  await flush();
  expect(api.listThreads).toHaveBeenLastCalledWith('primary', null, 100, []);
  expect([filter().getAttribute('aria-pressed'), heading()]).toEqual(['true', strings.unread]);

  await fireEvent.click(row(2));
  await flush();
  const name = strings.actionTips.mark_read;
  await fireEvent.click(within(row(3).closest<HTMLElement>('.row')!).getByRole('button', { name, hidden: true }));
  await flush();
  expect(act).toHaveBeenLastCalledWith('3', 'mail', 'mark_read');
  const [, changed] = vi.mocked(onEvent).mock.calls.filter((c) => c[0] === 'threads-changed').at(-1)!;
  changed({ account: 1 });
  await later(1000);
  expect(api.listThreads).toHaveBeenLastCalledWith('primary', null, 100, ['2', '3']);

  // Off with another folder, and what was kept is forgotten.
  await fireEvent.click(screen.getByRole('button', { name: strings.views.sent }));
  await flush();
  expect(api.listThreads).toHaveBeenLastCalledWith('sent', null, 100, null);
  expect(heading()).toBe(strings.views.sent);
  vi.mocked(api.listThreads).mockResolvedValue([]);
  await fireEvent.click(screen.getByRole('button', { name: strings.views.inbox }));
  await flush();
  expect(filter().getAttribute('aria-pressed')).toBe('false');
  expect(screen.getByText(strings.emptyView)).toBeTruthy();
  await fireEvent.click(filter());
  await flush();
  expect(api.listThreads).toHaveBeenLastCalledWith('primary', null, 100, []);
  expect(screen.getByText(strings.noUnread)).toBeTruthy();
});

test('a_narrow_window_covers_the_list_and_search_uncovers_it', async () => {
  setWidth(800);
  render(App);
  await flush();
  await fireEvent.keyDown(window, { key: 'ArrowDown' });
  await later(200);
  expect(title()).toBeUndefined();
  await fireEvent.keyDown(window, { key: 'Enter' });
  await flush();
  expect(title()).toBe('Opened 1');
  expect(screen.getByRole('button', { name: strings.back })).toBeTruthy();

  await fireEvent.keyDown(window, { key: ',', metaKey: true });
  await flush();
  await fireEvent.click(screen.getByRole('button', { name: strings.back }));
  await flush();
  expect(screen.queryByRole('heading', { name: strings.settings })).toBeNull();
  await fireEvent.click(row(1));
  await flush();

  const field = screen.getByRole('textbox', { name: strings.searchPlaceholder });
  const column = field.closest('section')!;
  const reading = document.querySelector('.reading')!;
  expect(column.classList).toContain('covered');
  await fireEvent.keyDown(window, { key: 'k', metaKey: true });
  await flush();
  expect(column.classList).not.toContain('covered');
  expect(reading.classList).toContain('covered');
  expect(document.activeElement).toBe(field);

  // Escape goes back to the mail, which was only out of sight.
  await fireEvent.keyDown(field, { key: 'Escape' });
  await flush();
  expect(column.classList).toContain('covered');
  expect(reading.classList).not.toContain('covered');
  expect(title()).toBe('Opened 1');

  // A row, also the one of the hidden mail, shows its mail again.
  await fireEvent.keyDown(window, { key: 'k', metaKey: true });
  await flush();
  await fireEvent.click(row(1));
  await flush();
  expect(column.classList).toContain('covered');
});

test('settings_open_with_the_shortcut_and_give_way_to_a_mail', async () => {
  const mac = { login: false, loginPossible: false, language: 'en', version: '0.1.0', updates: true };
  let saved = { ...defaults, appearance: look };
  vi.mocked(api.settings).mockImplementation(async () => [saved, mac]);
  const save = vi.spyOn(api, 'changeSettings').mockImplementation(async (change) => {
    saved = { ...saved, ...change };
  });
  render(App);
  await flush();
  await fireEvent.keyDown(window, { key: ',', metaKey: true });
  await flush();
  expect(screen.getByRole('heading', { name: strings.settings })).toBeTruthy();

  const compact = screen.getByRole('button', { name: strings.look.densities.compact });
  await fireEvent.click(compact);
  await flush();
  expect(compact.getAttribute('aria-pressed')).toBe('true');
  expect(save).toHaveBeenCalledWith({ appearance: { ...look, density: 'compact' } });
  expect(row(1).closest('.row')!.classList).toContain('compact');

  save.mockRejectedValueOnce('disk full');
  await fireEvent.click(screen.getByRole('button', { name: strings.look.themes.dark }));
  await flush();
  expect(screen.getByRole('alert').textContent).toBe('disk full');

  await fireEvent.click(row(2));
  await flush();
  expect(screen.queryByRole('heading', { name: strings.settings })).toBeNull();
  expect(title()).toBe('Opened 2');
});

test('arrow_keys_leave_a_reply_and_a_page_alone', async () => {
  render(App);
  await flush();
  await replyToFirst();
  await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
  await later(200);
  expect(title()).toBe('Opened 1');
  expect(screen.getByText('offline')).toBeTruthy();

  await fireEvent.keyDown(window, { key: ',', metaKey: true });
  await flush();
  await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
  await later(200);
  expect(screen.getByRole('heading', { name: strings.settings })).toBeTruthy();

  // Without a reply they move on, but not from a button of the reading pane.
  await fireEvent.click(row(2));
  await flush();
  await fireEvent.keyDown(screen.getByRole('button', { name: strings.plainText }), { key: 'ArrowDown' });
  await later(200);
  expect(title()).toBe('Opened 2');
  await fireEvent.keyDown(document.body, { key: 'ArrowDown' });
  await later(200);
  expect(title()).toBe('Opened 3');
});

test('a_later_choice_cancels_the_pending_mail', async () => {
  render(App);
  await flush();
  await fireEvent.click(row(1));
  await flush();
  await fireEvent.keyDown(window, { key: 'ArrowDown' });
  await fireEvent.keyDown(window, { key: 'Escape' });
  await later(200);
  expect(title()).toBeUndefined();

  await fireEvent.keyDown(window, { key: 'ArrowDown' });
  await fireEvent.keyDown(window, { key: ',', metaKey: true });
  await later(200);
  expect(screen.getByRole('heading', { name: strings.settings })).toBeTruthy();
});

test('an_action_on_the_row_of_the_open_mail_closes_it', async () => {
  vi.spyOn(api, 'act').mockResolvedValue(['1']);
  render(App);
  await flush();
  await fireEvent.click(row(1));
  await flush();
  const trash = (i: number) =>
    row(i).parentElement!.querySelector<HTMLButtonElement>(`[title="${strings.actionTips.trash}"]`)!;
  await fireEvent.click(trash(3));
  await flush();
  expect(title()).toBe('Opened 1');
  await fireEvent.click(trash(1));
  await flush();
  expect(title()).toBeUndefined();
});

test('images_shown_once_are_blocked_again_on_return', async () => {
  vi.mocked(api.getThread).mockImplementation(async (id) => withMessage(id));
  vi.spyOn(api, 'loadBody').mockResolvedValue({ remoteCount: 1, spam: false, attachments: [], summaryRoom: null, security: null });
  render(App);
  await flush();
  await fireEvent.click(row(1));
  await flush();
  await fireEvent.click(screen.getByRole('button', { name: strings.showImages }));
  await flush();
  expect(screen.queryByRole('button', { name: strings.showImages })).toBeNull();
  await fireEvent.click(row(2));
  await flush();
  await fireEvent.click(row(1));
  await flush();
  expect(screen.getByRole('button', { name: strings.showImages })).toBeTruthy();
});

test('clicking_the_open_mail_marks_it_read_again', async () => {
  const read = vi.spyOn(api, 'markRead').mockResolvedValue();
  render(App);
  await flush();
  await fireEvent.click(row(1));
  await flush();
  expect(read).not.toHaveBeenCalled();
  await fireEvent.click(row(1));
  await flush();
  expect(read).toHaveBeenCalledWith('1');
  expect(api.getThread).toHaveBeenCalledTimes(1);
});

test('a_covered_page_or_hit_comes_back_after_the_search_shortcut', async () => {
  setWidth(800);
  vi.spyOn(api, 'searchLocal').mockResolvedValue([
    { account: 1, thrid: '4', msgid: 'm4', from: mail(4).participants[0], date: now, subject: [{ text: 'Found', hit: true }], snippet: [], hasAttachments: false },
  ]);
  vi.spyOn(api, 'searchServer').mockResolvedValue([]);
  render(App);
  await flush();
  const reading = () => document.querySelector('.reading')!;
  const field = screen.getByRole('textbox', { name: strings.searchPlaceholder });
  const summon = async () => {
    await fireEvent.keyDown(window, { key: 'k', metaKey: true });
    await flush();
  };

  // Asking again for the page that is out of sight shows it.
  await fireEvent.keyDown(window, { key: ',', metaKey: true });
  await flush();
  await summon();
  expect(reading().classList).toContain('covered');
  await fireEvent.keyDown(window, { key: ',', metaKey: true });
  await flush();
  expect(reading().classList).not.toContain('covered');

  // Escape returns to a mail opened from the results, not to the plain list.
  await summon();
  await fireEvent.input(field, { target: { value: 'found' } });
  await fireEvent.submit(field.closest('form')!);
  await flush();
  await fireEvent.click(document.querySelector('#hit-0')!);
  await flush();
  expect(title()).toBe('Opened 4');
  await summon();
  await fireEvent.keyDown(field, { key: 'Escape' });
  await flush();
  expect(title()).toBe('Opened 4');
  expect(reading().classList).not.toContain('covered');

  // A wider window shows both, and Escape closes the mail at once.
  await summon();
  setWidth(1280);
  await fireEvent(window, new Event('resize'));
  await flush();
  await fireEvent.keyDown(document.body, { key: 'Escape' });
  await flush();
  expect(title()).toBeUndefined();
});

describe('labels', () => {
  const { labels: text } = strings;
  let on: string[];
  const setLabel = () => vi.mocked(api.setLabel);
  beforeEach(() => {
    on = ['Work'];
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true;
    };
    HTMLDialogElement.prototype.close = function () {
      this.open = false;
      this.dispatchEvent(new Event('close'));
    };
    vi.spyOn(api, 'labels').mockResolvedValue(['Bills', 'Work']);
    vi.spyOn(api, 'setLabel').mockResolvedValue(['9']);
    vi.spyOn(api, 'loadBody').mockResolvedValue({ remoteCount: 0, spam: false, attachments: [], summaryRoom: null, security: null });
    vi.mocked(api.getThread).mockImplementation(async (id) => {
      const thread = withMessage(id);
      return { ...thread, messages: thread.messages.map((m) => ({ ...m, labels: on })) };
    });
  });
  const pick = async (typed: string) => {
    const field = screen.getByRole('combobox', { name: text.choose });
    await fireEvent.input(field, { target: { value: typed } });
    await fireEvent.keyDown(field, { key: 'Enter' });
    await flush();
  };

  test('the_sidebar_shows_the_mail_of_a_label', async () => {
    render(App);
    await flush();
    await fireEvent.click(screen.getByRole('button', { name: 'Bills' }));
    await flush();
    expect(api.listThreads).toHaveBeenLastCalledWith('label:Bills', null, 100, null);
    expect(screen.getByRole('heading', { level: 1, name: 'Bills' })).toBeTruthy();
  });

  test('a_label_is_put_on_taken_off_and_made', async () => {
    const undo = vi.spyOn(api, 'undo').mockResolvedValue();
    render(App);
    await flush();
    await fireEvent.click(row(1));
    await flush();
    const open = () => fireEvent.click(screen.getByRole('button', { name: text.set })).then(flush);
    await open();
    await pick('bil');
    expect(setLabel()).toHaveBeenLastCalledWith('1', 'Bills', true);
    await fireEvent.click(screen.getByRole('button', { name: strings.undo }));
    expect(undo).toHaveBeenLastCalledWith(['9']);
    await open();
    // Exactly a known name, in another case: no second one is offered.
    await pick('work');
    expect(setLabel()).toHaveBeenLastCalledWith('1', 'Work', false);
    await open();
    await pick(' Boat house ');
    expect(setLabel()).toHaveBeenLastCalledWith('1', 'Boat house', true);
    await fireEvent.click(screen.getByRole('button', { name: text.remove('Work') }));
    expect(setLabel()).toHaveBeenLastCalledWith('1', 'Work', false);
    expect(setLabel()).toHaveBeenCalledTimes(4);
  });

  test('a_row_gets_a_label_from_its_menu', async () => {
    render(App);
    await flush();
    await fireEvent.contextMenu(row(1));
    await fireEvent.click(screen.getByRole('menuitem', { name: text.set }));
    await flush();
    await pick('bills');
    expect(setLabel()).toHaveBeenLastCalledWith('1', 'Bills', true);
  });

  test('a_label_goes_on_all_picked_mails', async () => {
    vi.spyOn(api, 'labels').mockResolvedValue(['Bills', 'Work']);
    vi.spyOn(api, 'getThread').mockImplementation(async (id) => {
      const t = withMessage(id);
      return { ...t, messages: t.messages.map((m) => ({ ...m, labels: id === '1-1' ? ['Bills', 'Work'] : ['Work'] })) };
    });
    vi.mocked(api.listThreads).mockResolvedValue([1, 2].map((i) => ({ ...mail(i), thrid: `1-${i}` })));
    render(App);
    await flush();
    for (const i of [1, 2]) await fireEvent.click(row(i), { ctrlKey: true, metaKey: !linux });
    await fireEvent.contextMenu(row(2));
    await flush();
    await fireEvent.click(screen.getByRole('menuitem', { name: strings.labels.set }));
    await flush();
    expect(screen.getByText(strings.many.some)).toBeTruthy();
    await fireEvent.click(screen.getByRole('option', { name: /^Bills/ }));
    await flush();
    expect(setLabel().mock.calls).toEqual([
      ['1-1', 'Bills', true],
      ['1-2', 'Bills', true],
    ]);
    expect(screen.getByText(strings.many.on('Bills', 2))).toBeTruthy();
  });

  test('a_label_gets_another_name_or_goes', async () => {
    const rename = vi.spyOn(api, 'renameLabel').mockRejectedValueOnce('refused: there is a label with this name').mockResolvedValue('Money/Bills');
    const remove = vi.spyOn(api, 'deleteLabel').mockResolvedValue();
    render(App);
    await flush();
    await fireEvent.click(screen.getByRole('button', { name: 'Bills' }));
    const menu = async (entry: string, of: string) => {
      await fireEvent.contextMenu(screen.getByRole('button', { name: of }));
      await fireEvent.click(screen.getByRole('menuitem', { name: entry }));
      await flush();
    };
    await menu(text.rename, 'Bills');
    const field = screen.getByLabelText<HTMLInputElement>(text.name);
    expect(field.value).toBe('Bills');
    await fireEvent.input(field, { target: { value: 'Work' } });
    await fireEvent.click(screen.getByRole('button', { name: text.save }));
    await flush();
    expect(screen.getByRole('alert').textContent).toBe('there is a label with this name');
    vi.mocked(api.labels).mockResolvedValue(['Money/Bills', 'Work']);
    await fireEvent.input(field, { target: { value: 'Money/Bills' } });
    await fireEvent.click(screen.getByRole('button', { name: text.save }));
    await flush();
    expect(rename).toHaveBeenLastCalledWith(1, 'Bills', 'Money/Bills');
    expect(screen.queryByLabelText(text.name)).toBeNull();
    // The list that shows goes on with the new name.
    expect(screen.getByRole('heading', { level: 1, name: 'Money/Bills' })).toBeTruthy();

    await menu(text.delete, 'Money/Bills');
    await fireEvent.click(screen.getByRole('button', { name: strings.cancel }));
    await flush();
    expect(remove).not.toHaveBeenCalled();
    await menu(text.delete, 'Money/Bills');
    await fireEvent.click(within(screen.getByRole('alertdialog')).getByRole('button', { name: strings.delete }));
    await flush();
    expect(remove).toHaveBeenCalledExactlyOnceWith(1, 'Money/Bills');
    expect(screen.getByRole('heading', { level: 1, name: strings.views.inbox })).toBeTruthy();
  });

  test('microsoft_has_folders_and_no_promotions', async () => {
    vi.mocked(api.accounts).mockResolvedValue([{ number: 1, email: 'u@example.com', open: true, labels: false }]);
    render(App);
    await flush();
    await fireEvent.click(row(1));
    await flush();
    expect(within(screen.getByRole('list', { name: text.title })).getByText('Work')).toBeTruthy();
    expect(screen.queryByRole('button', { name: text.set })).toBeNull();
    expect(screen.queryByRole('button', { name: text.remove('Work') })).toBeNull();
    expect(screen.queryByRole('tab')).toBeNull();
    expect(screen.getByRole('button', { name: strings.onlyUnread })).toBeTruthy();
    expect(screen.getByRole('group', { name: strings.folders.title })).toBeTruthy();
  });

  test('a_folder_gets_another_name_or_goes_to_trash_with_its_mail', async () => {
    vi.mocked(api.accounts).mockResolvedValue([{ number: 1, email: 'u@example.com', open: true, labels: false }]);
    vi.mocked(api.labels).mockResolvedValue(['Work', 'Work/Travel']);
    const remove = vi.spyOn(api, 'deleteLabel').mockResolvedValue();
    const sync = vi.spyOn(api, 'syncNow').mockResolvedValue();
    const { folders } = strings;
    const menu = async (entry: string) => {
      await fireEvent.contextMenu(screen.getByRole('button', { name: 'Work' }));
      await fireEvent.click(screen.getByRole('menuitem', { name: entry }));
      await flush();
    };
    render(App);
    await flush();
    await fireEvent.click(screen.getByRole('button', { name: 'Work/Travel' }));
    await menu(folders.rename);
    expect(screen.getByRole('heading', { name: folders.renameTitle })).toBeTruthy();
    expect(screen.getByText(folders.nameNote)).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: strings.cancel }));
    await flush();
    await menu(folders.delete);
    const sure = within(screen.getByRole('alertdialog'));
    expect(sure.getByText(folders.deleteBody)).toBeTruthy();
    await fireEvent.click(sure.getByRole('button', { name: strings.delete }));
    await flush();
    expect(remove).toHaveBeenCalledExactlyOnceWith(1, 'Work');
    expect(sync).toHaveBeenCalledExactlyOnceWith(1);
    // The folder that showed was in it.
    expect(screen.getByRole('heading', { level: 1, name: strings.views.inbox })).toBeTruthy();
  });

  test('at_microsoft_a_mail_goes_to_a_folder', async () => {
    vi.mocked(api.accounts).mockResolvedValue([{ number: 1, email: 'u@example.com', open: true, labels: false }]);
    vi.spyOn(api, 'folders').mockResolvedValue(['Empty', 'Work']);
    const move = vi.spyOn(api, 'moveToFolder').mockResolvedValue(['9']);
    const undo = vi.spyOn(api, 'undo').mockResolvedValue();
    const { folders } = strings;
    const choose = async (typed: string) => {
      const field = screen.getByRole('combobox', { name: folders.choose });
      await fireEvent.input(field, { target: { value: typed } });
      await fireEvent.keyDown(field, { key: 'Enter' });
      await flush();
    };
    render(App);
    await flush();
    await fireEvent.click(row(1));
    await flush();
    await fireEvent.click(screen.getByRole('button', { name: folders.move }));
    await flush();
    await choose('empty');
    expect(move).toHaveBeenLastCalledWith('1', 'Empty');
    // As after "Archive", the mail closes.
    expect(screen.getByText(strings.nothingOpen)).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: strings.undo }));
    expect(undo).toHaveBeenLastCalledWith(['9']);

    await fireEvent.contextMenu(row(1));
    await fireEvent.click(screen.getByRole('menuitem', { name: folders.move }));
    await flush();
    move.mockResolvedValue([]);
    await choose('inbox');
    expect(move).toHaveBeenLastCalledWith('1', '\\Inbox');
    expect(screen.getByText(folders.there(strings.views.inbox))).toBeTruthy();

    // A new one is made first.
    const make = vi.spyOn(api, 'createFolder').mockRejectedValueOnce('refused: not a name for a folder').mockResolvedValue('Work/New');
    const moved = move.mock.calls.length;
    for (const typed of ['work//new', 'work/New']) {
      await fireEvent.contextMenu(row(1));
      await fireEvent.click(screen.getByRole('menuitem', { name: folders.move }));
      await flush();
      await choose(typed);
      expect(make).toHaveBeenLastCalledWith(1, typed);
      if (typed.includes('//')) {
        expect(screen.getByText(folders.createFailed(typed, 'not a name for a folder'))).toBeTruthy();
        expect(move).toHaveBeenCalledTimes(moved);
      }
    }
    expect(move).toHaveBeenLastCalledWith('1', 'Work/New');
  });
});

test('the_snoozed_view_says_when_mail_comes_back_and_can_stop_it', async () => {
  const back = Math.floor(new Date(2031, 0, 6, 8).getTime() / 1000);
  vi.spyOn(api, 'snooze').mockResolvedValue();
  render(App);
  await flush();
  vi.mocked(api.listThreads).mockResolvedValue([{ ...mail(1), snoozedUntil: back }]);
  await fireEvent.click(screen.getByRole('button', { name: strings.views.snoozed }));
  await flush();
  expect(api.listThreads).toHaveBeenLastCalledWith('snoozed', null, 100, null);
  expect(within(row(1)).getByText('Mon 6 Jan 2031, 08:00')).toBeTruthy();
  await fireEvent.contextMenu(row(1));
  await flush();
  await fireEvent.click(screen.getByText(strings.snooze.stop));
  await flush();
  expect(api.snooze).toHaveBeenLastCalledWith('1', null);
});

test('several_mails_are_picked_and_archived_with_one_undo', async () => {
  const act = vi.spyOn(api, 'act').mockImplementation(async (id) => [`1-9${id}`]);
  const undo = vi.spyOn(api, 'undo').mockResolvedValue();
  vi.mocked(api.listThreads).mockResolvedValue([1, 2, 3, 4, 5].map(mail));
  render(App);
  await flush();
  await fireEvent.click(row(2), { ctrlKey: true, metaKey: !linux });
  await fireEvent.click(row(4), { shiftKey: true });
  await flush();
  expect(screen.getByRole('heading', { level: 1 }).textContent).toBe(strings.many.picked(3));
  expect(title()).toBeUndefined();
  // A click on one takes it out again.
  await fireEvent.click(row(3), { ctrlKey: true, metaKey: !linux });
  await fireEvent.click(document.querySelector('.head')!.querySelector(`[title="${strings.actionTips.archive}"]`)!);
  await flush();
  expect(act.mock.calls).toEqual([
    ['2', 'mail', 'archive'],
    ['4', 'mail', 'archive'],
  ]);
  expect([screen.queryByText('Sender 2'), screen.queryByText('Sender 4')]).toEqual([null, null]);
  expect(screen.getByText(strings.many.done.archive(2))).toBeTruthy();
  expect(screen.getByRole('heading', { level: 1 }).textContent).toBe(strings.views.inbox);
  await fireEvent.click(screen.getByRole('button', { name: strings.undo }));
  expect(undo).toHaveBeenCalledExactlyOnceWith(['1-92', '1-94']);
});

test('a_picked_mail_that_leaves_and_comes_back_is_not_picked', async () => {
  const heading = () => screen.getByRole('heading', { level: 1 }).textContent;
  const show = async (...of: number[]) => {
    vi.mocked(api.listThreads).mockResolvedValue(of.map(mail));
    const [, changed] = vi.mocked(onEvent).mock.calls.filter((c) => c[0] === 'threads-changed').at(-1)!;
    changed({ account: 1 });
    await vi.waitFor(() => expect(!!screen.queryByText('Sender 2')).toBe(of.includes(2)));
    await flush();
  };
  vi.mocked(api.listThreads).mockResolvedValue([1, 2, 3].map(mail));
  render(App);
  await flush();
  for (const i of [2, 3]) await fireEvent.click(row(i), { ctrlKey: true, metaKey: !linux });
  await flush();
  expect(heading()).toBe(strings.many.picked(2));
  await show(1, 3);
  expect(heading()).toBe(strings.many.picked(1));
  await show(2, 1, 3);
  expect(heading()).toBe(strings.many.picked(1));
});

test('keys_pick_mails_and_escape_lets_them_go', async () => {
  const heading = () => screen.getByRole('heading', { level: 1 }).textContent;
  render(App);
  await flush();
  await fireEvent.keyDown(window, { key: 'ArrowDown' });
  await fireEvent.keyDown(window, { key: 'x' });
  await flush();
  expect(heading()).toBe(strings.many.picked(1));
  await fireEvent.keyDown(window, { key: 'a', ctrlKey: linux, metaKey: !linux });
  await flush();
  expect(heading()).not.toBe(strings.many.picked(1));
  await fireEvent.keyDown(window, { key: 'Escape' });
  await flush();
  expect(heading()).toBe(strings.views.inbox);
});
