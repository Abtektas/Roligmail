import { get, writable } from 'svelte/store';
import { api, type ModelProgress } from './api';
import { strings } from './strings';
import { showToast } from './toast';

/** What the dialog about the model shows: the offer with the installation, or a test. */
export const modelDialog = writable<'offer' | 'try' | null>(null);
/** `null`: nothing is being installed. */
export const installing = writable<ModelProgress | null>(null);

/** Goes on when the dialog is closed. `false`: cancelled. Rejects with a sentence. */
export async function installModel(name: string): Promise<boolean> {
  if (get(installing)) return false;
  installing.set({ step: 'start', done: 0, total: 0 });
  try {
    const done = await api.installModel(name);
    if (done && !get(modelDialog)) showToast(strings.model.ready, null);
    return done;
  } finally {
    installing.set(null);
  }
}
