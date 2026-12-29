import { fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { get } from 'svelte/store';
import { vi } from 'vitest';

const { onEvent } = vi.hoisted(() => ({ onEvent: vi.fn() }));
vi.mock('./api', async (orig) => ({ ...(await orig<typeof import('./api')>()), onEvent }));

import { api, type ModelOffer, type ModelProgress, type ModelTrial } from './api';
import { installing, modelDialog } from './modelInstall';
import ModelDialog from './ModelDialog.svelte';
import { strings } from './strings';
import { toastState } from './toast';

const text = strings.model;
const offer: ModelOffer = {
  ask: true,
  models: [
    { name: 'gemma4:e2b', bytes: 3.5e9, needs: 4.7e9 },
    { name: 'gemma4:e4b', bytes: 5.5e9, needs: 7.8e9 },
  ],
  program: { version: 'b13805', bytes: 3.3e7 },
  own: true,
  folder: '/home/me/llama',
  freeBytes: 7e9,
  memoryBytes: 16e9,
  outdated: false,
};
const trial: ModelTrial = { mail: 'Hei', summary: 'About a roof', translation: 'Hello', target: 'en', summarySecs: 20, translationSecs: 40 };
let progress: (p: ModelProgress) => void;
let end: { resolve: (done: boolean) => void; reject: (why: string) => void };

const flush = async () => {
  for (let i = 0; i < 20; i++) {
    await Promise.resolve();
    await tick();
  }
};
const click = async (label: string) => {
  await fireEvent.click(screen.getByText(label));
  await flush();
};
const shown = () => screen.queryByRole('dialog');

beforeEach(async () => {
  // jsdom has neither.
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function () {
    this.open = false;
    this.dispatchEvent(new Event('close'));
  };
  onEvent.mockImplementation(async (_: string, cb: typeof progress) => {
    progress = cb;
    return () => {};
  });
  vi.spyOn(api, 'modelOffer').mockResolvedValue(offer);
  vi.spyOn(api, 'declineModel').mockResolvedValue();
  vi.spyOn(api, 'cancelModel').mockResolvedValue();
  vi.spyOn(api, 'tryModel').mockResolvedValue(trial);
  vi.spyOn(api, 'installModel').mockImplementation(() => new Promise((resolve, reject) => (end = { resolve, reject })));
});
afterEach(() => {
  vi.restoreAllMocks();
  modelDialog.set(null);
  installing.set(null);
  toastState.set(null);
});

async function open(change: Partial<ModelOffer> = {}) {
  vi.mocked(api.modelOffer).mockResolvedValue({ ...offer, ...change });
  render(ModelDialog);
  await flush();
}

test('it_says_what_comes_and_a_no_is_kept', async () => {
  await open();
  const said = shown()!.textContent;
  for (const part of ['Gemma 4 E2B', '3.5 GB', 'llama.cpp b13805', '33 MB', '3.5 GB in all', '/home/me/llama', '7.0 GB free', 'this computer has 16.0 GB']) {
    expect(said).toContain(part);
  }
  await click(text.no);
  expect(api.declineModel).toHaveBeenCalledOnce();
  expect(api.installModel).not.toHaveBeenCalled();
  expect(shown()).toBeNull();
});

test('it_does_not_ask_again', async () => {
  await open({ ask: false });
  expect(shown()).toBeNull();
  modelDialog.set('offer');
  await flush();
  await click(text.no);
  expect(api.declineModel).not.toHaveBeenCalled();
});

test('a_model_is_installed_and_tested', async () => {
  await open();
  await click(text.install);
  expect(api.installModel).toHaveBeenCalledExactlyOnceWith('gemma4:e2b');
  progress({ step: 'model', done: 1e9, total: 4.6e9 });
  await flush();
  expect(shown()!.textContent).toContain(text.of('1.0 GB', '4.6 GB'));
  end.resolve(true);
  await flush();
  expect(shown()!.textContent).toContain(trial.summary);
  expect(shown()!.textContent).toContain(trial.translation);
  await click(text.close);
  expect(shown()).toBeNull();
});

test('it_goes_on_in_the_background', async () => {
  await open();
  await click(text.install);
  await click(text.background);
  expect(shown()).toBeNull();
  expect(api.cancelModel).not.toHaveBeenCalled();
  expect(api.declineModel).not.toHaveBeenCalled();
  end.resolve(true);
  await flush();
  expect(get(toastState)?.text).toBe(text.ready);
  expect(api.tryModel).not.toHaveBeenCalled();
});

test('a_cancel_closes_it', async () => {
  await open();
  await click(text.install);
  await click(text.cancel);
  expect(api.cancelModel).toHaveBeenCalledOnce();
  end.resolve(false);
  await flush();
  expect(shown()).toBeNull();
});

test('a_failure_can_be_tried_again', async () => {
  await open();
  await click(text.install);
  end.reject('The connection was lost.');
  await flush();
  expect(screen.getByRole('alert').textContent).toBe('The connection was lost.');
  await click(text.again);
  expect(api.installModel).toHaveBeenCalledTimes(2);
});

test('without_space_the_model_cannot_be_installed', async () => {
  await open();
  const install = () => screen.getByText(text.install) as HTMLButtonElement;
  expect(install().disabled).toBe(false);
  await fireEvent.click(screen.getByRole('radio', { name: /E4B/ }));
  await flush();
  expect(install().disabled).toBe(true);
  expect(screen.getByRole('alert').textContent).toBe(text.noSpace('7.8 GB'));
});
