import { fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { vi } from 'vitest';
import { accounts } from './accounts';
import { api, type Mac, type SavedText, type Settings } from './api';
import { emptyDraft } from './compose';
import Composer from './Composer.svelte';
import { withText } from './savedTexts';
import SavedTexts from './settings/SavedTexts.svelte';
import { defaults } from './settings/testSettings';
import { strings } from './strings';

const text = strings.savedTexts;
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
Range.prototype.getBoundingClientRect ??= () => new DOMRect();
HTMLElement.prototype.scrollIntoView ??= () => {};

const flush = async () => {
  for (let i = 0; i < 12; i++) {
    await Promise.resolve();
    await tick();
  }
};
const hours: SavedText = { name: 'Hours', html: '<p>Open until four.</p>' };
let saved: SavedText[];

beforeEach(() => {
  saved = [hours];
  accounts.set([{ number: 1, email: 'ada@example.com', open: true, labels: true, sendAs: [], signature: '<p>Ada</p>' }]);
  vi.spyOn(api, 'settings').mockImplementation(async () => [{ ...defaults, savedTexts: saved }, {} as Mac]);
  vi.spyOn(api, 'changeSettings').mockImplementation(async (c) => void (saved = c.savedTexts!));
  vi.spyOn(api, 'draftClosed').mockResolvedValue();
  vi.spyOn(api, 'saveDraft').mockImplementation(async (d) => ({ ...d, id: '7' }));
  vi.spyOn(api, 'onFileDrop').mockResolvedValue(() => {});
});
afterEach(() => {
  vi.restoreAllMocks();
  accounts.set([]);
});

async function compose(html: string) {
  render(Composer, { draft: { ...emptyDraft(), account: 1, html }, onClose: vi.fn() });
  await flush();
  await fireEvent.click(screen.getByLabelText(text.title));
  await flush();
}

test('a_saved_text_goes_into_the_mail_over_the_signature', async () => {
  await compose('<p></p><p></p><p>Ada</p>');
  await fireEvent.click(screen.getByRole('button', { name: 'Hours' }));
  await flush();
  expect(document.querySelector('.editor-body')!.textContent).toBe('Open until four.Ada');
  expect(screen.queryByRole('dialog', { name: text.title })).toBeNull();
});

test('a_mail_is_saved_without_its_signature', async () => {
  await compose('<p>See you <strong>soon</strong>.</p><p></p><p>Ada</p>');
  const name = screen.getByPlaceholderText(text.name);
  await fireEvent.input(name, { target: { value: 'hours' } });
  await fireEvent.click(screen.getByText(text.save));
  await flush();
  expect(screen.getByRole('alert').textContent).toBe(text.taken);
  await fireEvent.input(name, { target: { value: ' Bye ' } });
  await fireEvent.click(screen.getByText(text.save));
  await flush();
  expect(saved).toEqual([{ name: 'Bye', html: '<p>See you <strong>soon</strong>.</p>' }, hours]);
});

test('a_text_has_words_and_no_pictures', () => {
  expect(withText([], null, 'A', '<p>One<img src="cid:x"></p>')).toEqual([{ name: 'A', html: '<p>One</p>' }]);
  expect(() => withText([], null, 'A', '<p><img src="cid:x"></p>')).toThrow(text.empty);
  expect(withText([hours], hours, 'HOURS', '<p>New</p>')).toEqual([{ name: 'HOURS', html: '<p>New</p>' }]);
});

test('settings_change_and_remove_a_text', async () => {
  const change = vi.fn(async () => {});
  const settings: Settings = { ...defaults, savedTexts: [hours] };
  render(SavedTexts, { settings, change, run: async (c: () => Promise<unknown>) => void (await c()) });
  await fireEvent.click(screen.getByLabelText(`${text.edit}: Hours`));
  await fireEvent.input(screen.getByLabelText(text.name), { target: { value: 'Opening hours' } });
  await fireEvent.click(screen.getByText(text.save));
  await flush();
  expect(change).toHaveBeenLastCalledWith({ savedTexts: [{ ...hours, name: 'Opening hours' }] });
  await fireEvent.click(screen.getByLabelText(`${text.remove}: Hours`));
  expect(change).toHaveBeenLastCalledWith({ savedTexts: [] });
});
