// Stands in for the Rust side: what the window asks for, with made-up mail.
// In the address: density=compact, p=<unread promotions>, none (nothing unread), accounts=<how many> (0: signed out),
// update (a new version is there), model (asks about a language model; with `full` there is no space, on Linux only), drafts (one in each account).
import { mount } from 'svelte';
import '/src/lib/theme.css';
import App from '/src/App.svelte';
import { api, shownAccount } from '/src/lib/api.ts';
import { defaults } from '/src/lib/settings/testSettings.ts';

const q = new URLSearchParams(location.search);
const now = Math.floor(Date.now() / 1000);
const appearance = { theme: 'system', density: q.get('density') ?? 'comfortable', textSize: 'normal', mailWidth: 'comfortable' };
const snippet = 'The board has asked three firms for a price and needs an answer.';
const names = ['me', 'club', 'work', 'old'];
let accounts = names.slice(0, Number(q.get('accounts') ?? 1)).map((name, i) => ({ number: i + 1, email: `${name}@x.example`, open: true, labels: i !== 1 }));
let nextNumber = accounts.length + 1;
function signIn(number, email) {
  let account = accounts.find((a) => (number ? a.number === number : a.email === email));
  if (!account) accounts = [...accounts, (account = { number: nextNumber++, email, open: true, labels: true })];
  return account;
}
const mails = [
  ['Ann Berg', 'New roof for the boat house'],
  ['Harbour Office', 'Berth prices next year'],
  ['Ola Nordmann', 'Photos from Sunday'],
  ['Library', 'Your loan ends soon'],
  ['Kari Vik', 'Dinner on Friday?'],
  ['Rowing Club', 'Minutes of the meeting'],
];
/** Mail that waits for the time chosen for it. */
let scheduled = [];
const draftRow = (account) => ({ account, id: `${account}-900`, kind: 'new', to: ['a@x.example'], subject: `Draft of ${account}`, preview: snippet, attachments: 0, updatedAt: now - account * 60, rev: 1, local: false, synced: true, syncError: null, sendAt: null, outboxId: null });
const starred = new Set(['1-2', '1-5', '2-1']);
const unread = new Set(q.has('none') ? [] : ['1-2', '1-4', '2-3']);

// With several accounts the second is signed out.
const health = async (number = shownAccount()) => ({
  lastSuccessAt: now,
  connected: number !== 2,
  warning: null,
  pendingBodies: 0,
  syncBusy: false,
  pendingOps: 0,
  failedOps: 0,
  problem: number === 2 ? { kind: 'signed_out' } : null,
});
const senders = { 1: ['news@x.example'], 2: ['club@x.example'] };
let nextDraft = 1;
let saved;

/** The accounts whose mail the window shows: the first of its buttons is for all of them. */
const showing = () => {
  const all = document.querySelector('.accounts button')?.getAttribute('aria-pressed') === 'true';
  return all ? accounts.map((a) => a.number) : [shownAccount()];
};

const threads = (account) =>
  mails.map(([name, subject], i) => {
    const thrid = `${account}-${i + 1}`;
    return {
      account,
      thrid,
      subject,
      snippet,
      participants: [{ name, address: `a${i}@x.example`, raw: '' }],
      lastDate: now - i * 7000 - account * 1500,
      messageCount: i === 1 ? 3 : 1,
      unread: unread.has(thrid),
      hasAttachments: i === 1,
      labels: labelled[thrid] ?? [],
      starred: starred.has(thrid),
    };
  });

const colours = { 1: { Money: 'green', Club: 'orange' } };
const filters = { 1: [{ id: 1, from: 'news@shop.example', to: '', subject: '', text: 'invoice', label: 'Money', archive: true, read: true, star: false }] };
let folders = ['Archive 2025', 'Projects', 'Projects/Alpha'];
// In the address: labels=<how many more>.
const labelled = { '1-1': ['Club'], '1-2': ['Club/Boats', 'Money'], '1-4': ['Books to read this winter, or next summer'], '2-1': ['Archive 2025'] };
for (let i = 0; i < Number(q.get('labels') ?? 0); i++) (labelled['1-6'] ??= []).push(`Label ${i + 1}`);

const newest = (rows) => rows.sort((a, b) => b.lastDate - a.lastDate);

const found = (from, text) =>
  newest(from.flatMap(threads))
    .filter((t) => (t.subject + t.snippet).toLowerCase().includes(text.toLowerCase()))
    .map((t) => ({ account: t.account, thrid: t.thrid, msgid: `${t.thrid}1`, from: t.participants[0], date: t.lastDate, subject: [{ text: t.subject, hit: false }], snippet: [{ text: t.snippet, hit: false }], hasAttachments: false }));

function thread(id) {
  const [account, n] = id.split('-').map(Number);
  const t = threads(account)[n - 1];
  const message = (n, star) => ({
    msgid: `${id}${n}`,
    from: t.participants[0],
    to: ['Me <me@x.example>'],
    cc: [],
    date: t.lastDate,
    unread: false,
    draft: false,
    starred: star,
    snippet,
    hasAttachments: false,
    labels: labelled[id] ?? [],
  });
  const messages = t.messageCount === 1 ? [message(1, t.starred)] : [message(1, t.starred), message(2, false), message(3, false)];
  return { thrid: id, subject: t.subject, scope: 'mail', scopes: ['mail'], messages };
}

/** Until when. */
const snoozed = new Map();
const change = {
  star: (id) => starred.add(id),
  unstar: (id) => starred.delete(id),
  mark_read: (id) => unread.delete(id),
  mark_unread: (id) => unread.add(id),
};

const signature = { trust: 'good', name: 'Ada', email: 'ada@x.example', issuer: 'Demo CA' };
/** `?list=` with one of these names. */
const unsubscribe = {
  click: { way: 'oneClick', url: 'https://lists.x.example/u?id=1' },
  web: { way: 'web', url: 'https://lists.x.example/u?id=1' },
  mail: { way: 'mail', to: 'leave@x.example', subject: 'unsubscribe', body: '' },
};
const meeting = {
  kind: 'invitation',
  title: 'Planning for January',
  start: { is: 'at', value: now + 50 * 3600 },
  end: { is: 'at', value: now + 51 * 3600 },
  place: 'Room 2, second floor',
  organizer: 'Ada <ada@x.example>',
  repeats: false,
  answerable: true,
  answer: null,
};
/** `?invite=` with one of these names. */
const invite = {
  ask: meeting,
  series: { ...meeting, repeats: true, answer: 'accepted' },
  cancelled: { ...meeting, kind: 'cancelled', answerable: false },
  day: { ...meeting, kind: 'event', answerable: false, start: { is: 'day', value: '2027-01-04' }, end: { is: 'day', value: '2027-01-06' } },
};
/** `?smime=` with one of these names. */
const security = {
  locked: { encrypted: true, open: false, signature: null, problem: null },
  opened: { encrypted: true, open: true, signature, problem: null },
  signed: { encrypted: false, open: true, signature, problem: null },
  unknown: { encrypted: false, open: true, signature: { ...signature, trust: 'unknown-issuer' }, problem: null },
  broken: { encrypted: false, open: true, signature: { ...signature, trust: 'broken', name: '' }, problem: null },
};

Object.assign(api, {
  accounts: async () => accounts,
  signIn: async (number) => signIn(number, 'google@x.example'),
  signInWays: async () => ({ google: true, appPassword: false, microsoft: null }),
  signInMicrosoft: async (number) => signIn(number, 'microsoft@x.example'),
  signInAppPassword: async (number, email) => signIn(number, email),
  unsent: async (number) => ({ drafts: number === 1 ? ['Lunch on Sunday', ''] : [], sends: number === 1 ? ['Minutes'] : [], actions: 0 }),
  removeAccount: async (number) => void (accounts = accounts.filter((a) => a.number !== number)),
  changeSettings: async (part) => void Object.assign(defaults, part),
  settings: async () => [{ ...defaults, appearance }, { login: false, loginPossible: false, language: 'en', version: '0.1.0', updates: true }],
  health,
  diagnostics: async (number) => ({ health: await health(number), history: [], actions: [], notifications: 'allowed', version: '0.0.0' }),
  syncNow: async () => {},
  notificationPermission: async () => 'allowed',
  storage: async (number) => ({ messages: number * 1234, mailBytes: number * 5e8, imageBytes: 2e6, summaries: 12, translations: 0 }),
  clearKept: async () => {},
  allowedSenders: async (number) => senders[number] ?? [],
  filters: async (number) => filters[number] ?? [],
  saveFilter: async (number, filter) => {
    const all = filters[number] ?? [];
    filters[number] = filter.id ? all.map((f) => (f.id === filter.id ? filter : f)) : [...all, { ...filter, id: all.length + 1 }];
  },
  runFilter: async () => [['1'], 3],
  removeFilter: async (number, id) => void (filters[number] = filters[number].filter((f) => f.id !== id)),
  addSendAs: async (number, address) => void (accounts = accounts.map((a) => (a.number === number ? { ...a, sendAs: [...(a.sendAs ?? []), address] } : a))),
  removeSendAs: async (number, address) => void (accounts = accounts.map((a) => (a.number === number ? { ...a, sendAs: a.sendAs.filter((s) => s !== address) } : a))),
  setSignature: async (number, signature) => void (accounts = accounts.map((a) => (a.number === number ? { ...a, signature } : a))),
  forgetSender: async (number, sender) => void (senders[number] = senders[number].filter((s) => s !== sender)),
  unreadCounts: async (account = shownAccount()) => ({ primary: [...unread].filter((id) => id.startsWith(`${account}-`)).length, promotions: Number(q.get('p') ?? 1823), spam: 0 }),
  listThreads: async (view, _cursor, _limit, keep) =>
    newest(showing().flatMap(threads)).map((t) => ({ ...t, snoozedUntil: snoozed.get(t.thrid) ?? null })).filter((t) => (view === 'snoozed') === !!t.snoozedUntil && (!keep || t.unread || keep.includes(t.thrid)) && (view !== 'starred' || t.starred) && (!view.startsWith('label:') || labelled[t.thrid]?.includes(view.slice(6)))),
  snooze: async (id, until) => {
    if (until) snoozed.set(id, until);
    else snoozed.delete(id);
  },
  labels: async (account = shownAccount()) => [...new Set(Object.entries(labelled).filter(([id]) => id.startsWith(`${account}-`)).flatMap(([, names]) => names))].sort(),
  labelColours: async (n) => colours[n] ?? {},
  setLabelColour: async (n, name, colour) => void (colours[n] = { ...colours[n], [name]: colour ?? undefined }),
  setLabel: async (id, name, on) => {
    labelled[id] = (labelled[id] ?? []).filter((l) => l !== name).concat(on ? [name] : []);
    return ['1'];
  },
  folders: async () => folders,
  createFolder: async (account, name) => {
    folders = [...folders, name].sort();
    return name;
  },
  moveToFolder: async (id, folder) => {
    labelled[id] = folder.startsWith('\\') ? [] : [folder];
    return ['1'];
  },
  renameLabel: async (account, from, to) => {
    for (const id in labelled) if (id.startsWith(`${account}-`)) labelled[id] = labelled[id].map((l) => (l === from || l.startsWith(`${from}/`) ? to + l.slice(from.length) : l));
    return to;
  },
  deleteLabel: async (account, name) => {
    for (const id in labelled) if (id.startsWith(`${account}-`)) labelled[id] = labelled[id].filter((l) => l !== name);
  },
  getThread: async (id) => ({ ...thread(id), snoozedUntil: snoozed.get(id) ?? null }),
  searchLocal: async (q) => found(showing(), q).slice(0, 4),
  searchServer: async (account, q, _limit, exclude) => {
    if (account === 2) throw 'offline';
    return found([account], q).filter((h) => !exclude.includes(h.thrid));
  },
  unsubscribe: async () => {},
  answerInvitation: async (_id, answer) => {
    saved = { id: '1-900', account: 1, kind: 'new', cc: [], bcc: [], text: '', inReplyTo: null, references: null, forwardOf: null, attachments: [], updatedAt: now, rev: 1, from: null, removed: false, sign: false, encrypt: false, to: [meeting.organizer], subject: `${answer}: ${meeting.title}`, html: '' };
    return saved;
  },
  loadBody: async () => ({ invite: invite[q.get('invite')] ?? null, unsubscribe: unsubscribe[q.get('list')] ?? null, remoteCount: 0, spam: false, attachments: [], summaryRoom: null, security: security[q.get('smime')] ?? null }),
  openEncrypted: async (_id, key) => {
    if (key.pin !== '1234') throw key.pin ? 'smime:wrong-pin' : 'smime:pin';
    q.set('smime', 'opened');
  },
  trustSigner: async () => q.set('smime', 'signed'),
  cardLibrary: async () => ({ path: '/usr/lib/x86_64-linux-gnu/opensc-pkcs11.so', chosen: false }),
  chooseCardLibrary: async () => false,
  resetCardLibrary: async () => {},
  cardCertificates: async () => [{ name: 'Demo User', emails: ['me@x.example'], issuer: 'Demo CA', until: 1.9e9, signs: true, encrypts: true }],
  correspondents: async () => [{ email: 'ada@x.example', name: 'Ada', issuer: 'Demo CA', until: 1.9e9 }],
  forgetCorrespondent: async () => {},
  addCertificate: async () => [],
  markRead: async (id) => void unread.delete(id),
  act: async (id, _scope, action) => (change[action]?.(id), ['1']),
  star: async () => {},
  undo: async () => {},
  listDrafts: async (account = shownAccount()) => [...scheduled.filter((s) => s.account === account), ...(q.has('drafts') ? [draftRow(account)] : [])],
  send: async (id, _rev, _again, _key, at = null) => {
    if (at !== null) scheduled = [...scheduled, { ...draftRow(saved.account), id, to: saved.to, subject: saved.subject, sendAt: at, outboxId: `out-${id}` }];
    return [`out-${id}`, 10];
  },
  cancelSend: async (outbox) => {
    scheduled = scheduled.filter((s) => s.outboxId !== outbox);
    return true;
  },
  saveDraft: async (draft) => (saved = { ...draft, id: draft.id ?? `${draft.account}-${nextDraft++}`, rev: draft.rev + 1 }),
  moveDraft: async (_id, _rev, account) => (saved = { ...saved, account, id: `${account}-${nextDraft++}`, rev: 1, from: null }),
  getDraft: async (id) => (saved?.id === id ? saved : null),
  draftClosed: async () => {},
  discardDraft: async () => {},
  addressSuggestions: async () => [],
  threadOpen: async () => {},
  takeTarget: async () => null,
  summary: async () => ({ kind: 'none' }),
  summaryModel: async () => 'ready',
  installedLanguages: async () => ['en', 'nb'],
  localModels: async (address) =>
    /\/\/(localhost|127\.0\.0\.1)\b/.test(address)
      ? { kind: 'found', models: [{ name: 'gemma4:e2b', size: 4.6e9 }, { name: 'gemma3:1b', size: 8.2e8 }] }
      : { kind: 'elsewhere' },
  modelOffer: async () => ({
    ask: q.has('model'),
    models: [{ name: 'gemma4:e2b', bytes: 3.5e9, needs: 4.7e9 }, { name: 'gemma4:e4b', bytes: 5.5e9, needs: 6.6e9 }],
    program: { version: 'b13805', bytes: 3.3e7 },
    own: true,
    folder: '/home/me/.local/share/mailclient/llama',
    freeBytes: q.get('model') === 'full' ? 3e9 : 1.2e11,
    memoryBytes: 1.6e10,
    outdated: false,
  }),
  declineModel: async () => {},
  installModel: async () => new Promise(() => {}),
  cancelModel: async () => {},
  removeModel: async () => {},
  tryModel: async () => ({ mail: snippet, summary: 'Kari wants an answer about the roof.', translation: 'Styret har spurt tre firmaer om pris.', target: 'nb', summarySecs: 21.4, translationSecs: 39.8 }),
  stopSummary: async () => {},
  translationOffer: async () => null,
  newVersion: async () => (q.has('update') ? { version: '0.2.0', installs: true, page: 'https://x.example' } : null),
  installUpdate: async () => {},
  userCommands: async () => [[], []],
  userTheme: async () => ({ light: [], dark: [], sizes: [] }),
});
mount(App, { target: document.getElementById('app') });
