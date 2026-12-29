import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { tick } from 'svelte';
import { get } from 'svelte/store';
import { vi } from 'vitest';

vi.mock('../platform', async (orig) => ({ ...(await orig<typeof import('../platform')>()), linux: true }));
vi.mock('../api', async (orig) => ({ ...(await orig<typeof import('../api')>()), onEvent: vi.fn(async () => () => {}) }));

import { api, type Models, type Settings as Data } from '../api';
import ConfirmDialog from '../ConfirmDialog.svelte';
import { installing, modelDialog } from '../modelInstall';
import { strings } from '../strings';
import Settings from './Settings.svelte';
import { defaults } from './testSettings';

const text = strings.prefs.localModel;
const address = defaults.localModel.address;
let saved: Data;
let there: Models;

const flush = async () => {
  for (let i = 0; i < 20; i++) {
    await Promise.resolve();
    await tick();
  }
};

beforeEach(() => {
  saved = structuredClone(defaults);
  there = { kind: 'found', models: [{ name: 'a:4b', size: 3e9 }] };
  vi.spyOn(api, 'settings').mockImplementation(async () => [saved, { login: false, loginPossible: true, language: 'tr', version: '0.1.0', updates: true }]);
  vi.spyOn(api, 'changeSettings').mockImplementation(async (change) => {
    saved = { ...saved, ...change };
  });
  vi.spyOn(api, 'notificationPermission').mockResolvedValue('allowed');
  vi.spyOn(api, 'localModels').mockImplementation(async () => there);
  vi.spyOn(api, 'summaryModel');
  vi.spyOn(api, 'modelOffer').mockResolvedValue(null);
  vi.spyOn(api, 'installedLanguages');
});
afterEach(() => {
  vi.restoreAllMocks();
  modelDialog.set(null);
  installing.set(null);
});

async function open(page: 'summaries' | 'translation') {
  render(Settings, { email: 'u@example.com' });
  await flush();
  await fireEvent.click(screen.getByRole('tab', { name: strings.prefs.pages[page] }));
  await flush();
}
const model = () => screen.getByRole('combobox', { name: text.model }) as HTMLSelectElement;
const choose = async (value: string) => {
  await fireEvent.change(model(), { target: { value } });
  await flush();
};

test.each(['summaries', 'translation'] as const)('a_model_is_chosen_under_%s', async (page) => {
  await open(page);
  expect(model().value).toBe('');
  expect(screen.queryByText(strings.prefs.systemSettings)).toBeNull();
  await choose('a:4b');
  expect(saved.localModel).toEqual({ address, name: 'a:4b', own: false });
  await choose('');
  expect(saved.localModel).toEqual({ address, name: null, own: false });
  // Both are questions to macOS.
  expect(api.summaryModel).not.toHaveBeenCalled();
  expect(api.installedLanguages).not.toHaveBeenCalled();
});

test('an_address_of_another_computer_is_not_saved', async () => {
  await open('summaries');
  const field = screen.getByRole('textbox', { name: text.address }) as HTMLInputElement;
  there = { kind: 'elsewhere' };
  await fireEvent.change(field, { target: { value: 'http://models.example.com' } });
  await flush();
  expect(screen.getByText(text.elsewhere)).toBeTruthy();
  expect(field.value).toBe('http://models.example.com');
  expect(api.changeSettings).not.toHaveBeenCalled();

  there = { kind: 'noAnswer' };
  await fireEvent.change(field, { target: { value: 'http://localhost:1234' } });
  await flush();
  expect(screen.queryByText(text.elsewhere)).toBeNull();
  expect(screen.getByText(text.noAnswer)).toBeTruthy();
  expect(saved.localModel.address).toBe('http://localhost:1234');
});

test('a_model_that_is_gone_stays_chosen_and_says_so', async () => {
  saved.localModel = { address, name: 'b', own: false };
  await open('translation');
  expect(model().value).toBe('b');
  expect(screen.getByText(text.missing)).toBeTruthy();
  there = { kind: 'found', models: [] };
  await choose('');
  await fireEvent.focus(window);
  await flush();
  expect(screen.getByText(text.noModels)).toBeTruthy();
});

test('a_model_can_be_installed_later', async () => {
  vi.mocked(api.modelOffer).mockResolvedValue({ ask: false, models: [], program: null, own: true, folder: '', freeBytes: 0, memoryBytes: 0, outdated: false });
  await open('translation');
  await fireEvent.click(screen.getByText(text.installButton));
  expect(get(modelDialog)).toBe('offer');

  // Goes on in the background.
  installing.set({ step: 'model', done: 1e9, total: 4e9 });
  await flush();
  expect(screen.getByText(/1\.0 GB of 4\.0 GB/)).toBeTruthy();
  expect(screen.queryByText(text.installButton)).toBeNull();
});

test('the_model_that_roligmail_installed_can_be_tried_and_deleted', async () => {
  saved.localModel = { address, name: 'gemma4:e2b', own: true };
  const remove = vi.spyOn(api, 'removeModel').mockResolvedValue();
  await open('summaries');
  expect(screen.getByText(text.installed('Gemma 4 E2B'))).toBeTruthy();
  expect(screen.queryByRole('textbox', { name: text.address })).toBeNull();
  await fireEvent.click(screen.getByText(text.tryIt));
  expect(get(modelDialog)).toBe('try');

  render(ConfirmDialog);
  const ask = async (answer: string) => {
    await fireEvent.click(screen.getByText(text.removeButton));
    await flush();
    const dialog = screen.getByRole('alertdialog');
    await fireEvent.click(within(dialog).getByText(answer));
    await flush();
  };
  await ask(strings.cancel);
  expect(remove).not.toHaveBeenCalled();
  await ask(text.removeButton);
  expect(remove).toHaveBeenCalledOnce();
});
