<script lang="ts">
  import { typingIn } from './lib/keys';
  import { onMount, untrack } from 'svelte';
  import { loadAppearance } from './lib/appearance';
  import { custom, keySigns, loadCustom } from './lib/custom';
  import CommandHost, { runCommand } from './lib/CommandHost.svelte';
  import Palette, { type PaletteItem } from './lib/Palette.svelte';
  import {
    api,
    labelOf,
    labelView,
    onEvent,
    scopeOf,
    showAccount,
    type Account,
    type AccountNo,
    type Counts,
    type Folder,
    type OfAccount,
    type Page,
    type SyncBusy,
    type SyncStatus,
    type View,
  } from './lib/api';
  import { strings } from './lib/strings';
  import { draftsOf, loadAccounts, namesOf, openAccounts, signingIn } from './lib/accounts';
  import { worst } from './lib/healthStatus';
  import Banner from './lib/Banner.svelte';
  import Sidebar from './lib/Sidebar.svelte';
  import SignIn from './lib/SignIn.svelte';
  import SignInForm from './lib/SignInForm.svelte';
  import ThreadList from './lib/ThreadList.svelte';
  import ThreadView from './lib/ThreadView.svelte';
  import SearchView from './lib/SearchView.svelte';
  import { command, linux } from './lib/platform';
  import SearchField from './lib/SearchField.svelte';
  import Settings from './lib/settings/Settings.svelte';
  import Toast from './lib/Toast.svelte';
  import UpdateBanner from './lib/UpdateBanner.svelte';
  import ConfirmDialog, { confirm } from './lib/ConfirmDialog.svelte';
  import RenameLabel from './lib/RenameLabel.svelte';
  import { loadColours } from './lib/labelColours';
  import { labelsOf, reason, wording } from './lib/labels';
  import { newFilter } from './lib/newFilter';
  import PinDialog from './lib/PinDialog.svelte';
  import ModelDialog from './lib/ModelDialog.svelte';
  import ComposeHost from './lib/ComposeHost.svelte';
  import DraftsView from './lib/DraftsView.svelte';
  import Diagnostics from './lib/Diagnostics.svelte';
  import { composer, openComposer, saveAll } from './lib/composeStore';
  import { emptyDraft } from './lib/compose';
  import { showToast } from './lib/toast';

  /** The account whose mail shows; `null` when none is open, unset before that is known. */
  let account = $state<Account | null | undefined>(undefined);
  /** The mail of every open account shows; `account` is the one that showed last. */
  let all = $state(false);
  const shown = $derived(all ? $openAccounts : account ? [account] : []);
  const shownNumbers = $derived(shown.map((a) => a.number));
  /** Exchange sorts out no promotions. */
  const tabs = $derived(shown.some((a) => a.labels));
  const shows = (number: AccountNo) => shownNumbers.includes(number);
  /** Changes when the window goes on to other mail. */
  const place = $derived(all ? 'all' : account?.number);
  const names = $derived(all ? namesOf(shown) : null);
  /** Says whose trouble it is, where that is not clear. */
  const of = (a: Account, text: string) => (all ? strings.accounts.of(a.email, text) : text);

  /** Shows the mail of `next`, or with `inAll` that of every account. A mail being written stays: it keeps its own account. */
  function showMailOf(next: Account | null, inAll = false) {
    const other = inAll !== all || (!all && next?.number !== account?.number);
    if (next) showAccount(next.number, inAll);
    account = next;
    all = inAll;
    if (other) {
      counts = null;
      healths = {};
      draftCount = 0;
      labels = [];
      replying = false;
      palette = null;
      view = 'primary';
      show('list');
    }
    void refresh();
  }

  function switchTo(number: AccountNo) {
    const next = $openAccounts.find((a) => a.number === number);
    if (next) showMailOf(next);
  }

  // An account came, or one that shows was removed.
  $effect(() => {
    const open = $openAccounts;
    untrack(() => {
      if (!account) return;
      const here = open.find((a) => a.number === account?.number);
      const next = here ?? open[0] ?? null;
      if (all && open.length > 1) {
        showMailOf(next, true);
        changed++;
      } else if (all || !here) showMailOf(next);
    });
  });

  /** The sign-in dialog is through. One that the user left can still end well in the browser: then the account is there, but the window stays where it is. */
  const signedIn = (from: typeof $signingIn) => async (next: Account) => {
    const wanted = $signingIn === from;
    if (wanted) signingIn.set(null);
    await loadAccounts();
    // Signing in again is no reason to leave the mail of all accounts.
    const stay = all && (!wanted || from?.again);
    if (!stay && (wanted || next.number === account?.number || !account)) showMailOf(next);
    if (!wanted) showToast(strings.accounts.added(next.email), null);
  };

  let view = $state<View>('primary');
  let counts = $state<Counts | null>(null);
  /** Of the accounts that show. */
  let healths = $state<Record<AccountNo, SyncStatus>>({});
  const health = $derived(worst(Object.values(healths)));
  let query = $state('');
  let changed = $state(0);
  /** The thread shown over the list or the search results. */
  let open = $state<{ thrid: string } | null>(null);
  /** The submitted search; `null` shows the list. */
  let search = $state<string | null>(null);
  let width = $state(window.innerWidth);
  /** Room for a mail beside the list; otherwise it covers the list. */
  const split = $derived(width >= 860);
  /** Drafts replace the thread list; Diagnostics and Settings use the reading pane. */
  let page = $state<Page>('list');
  let draftCount = $state(0);
  /** Of the accounts that show; those with the same name are one. */
  let labels = $state.raw<string[]>([]);

  async function countDrafts() {
    const at = place;
    const { drafts } = await draftsOf(shownNumbers);
    if (at === place) draftCount = drafts?.filter((d) => !d.sendAt).length ?? 0;
  }

  function clearSearch() {
    search = null;
    query = '';
    open = null;
  }

  function show(p: Page) {
    page = p;
    peek = false;
    clearSearch();
  }

  $effect(() => {
    if ($newFilter) untrack(() => show('settings'));
  });

  /** Diagnostics or Settings show where a mail would. */
  const side = $derived(page === 'diagnostics' || page === 'settings');
  /** Narrow window: the search field was asked for while a mail lies over it. The mail stays, out of sight. */
  let peek = $state(false);
  const covered = $derived(!split && (open !== null || side) && !peek);
  let replying = $state(false);
  /** The arrow keys must not take the user away from a page or a reply they are at. */
  const listKeys = $derived(peek || (!side && !replying));

  $effect(() => {
    open;
    page;
    split;
    peek = false;
  });

  function openThread(t: { thrid: string }) {
    if (side) page = 'list';
    peek = false;
    if (t.thrid !== open?.thrid) open = t;
    // It may have been marked unread since.
    else api.markRead(t.thrid).catch(() => {});
  }

  let reader = $state<ReturnType<typeof ThreadView>>();
  /** The list of commands, as it was when it opened. */
  let palette = $state<PaletteItem[] | null>(null);

  function goTo(v: View) {
    view = v;
    show('list');
  }

  const labelText = $derived(wording(!account || shown.some((a) => a.labels)));
  const labelItems = () =>
    labels.map((name) => ({ id: `go-label-${name}`, title: name, hint: labelText.show, run: () => goTo(labelView(name)) }));
  /** The label that gets a new name. */
  let renaming = $state<string | null>(null);
  const canChange = $derived(!all && !!account);

  function renamed(from: string, to: string) {
    renaming = null;
    const now = labelOf(view);
    if (now === from || now?.startsWith(`${from}/`)) view = labelView(to + now.slice(from.length));
    changed++;
    void refresh();
  }

  async function deleteLabel(name: string) {
    const text = labelText;
    const { number: at, labels: stays } = account!;
    if (!(await confirm({ title: text.deleteTitle(name), body: text.deleteBody, ok: strings.delete }))) return;
    try {
      await api.deleteLabel(at, name);
    } catch (e) {
      return showToast(text.deleteFailed(name, reason(e)), null);
    }
    showToast(text.deleted(name), null);
    // The mail of a folder went to Trash.
    if (!stays) void api.syncNow(at).catch(() => {});
    if (at !== account?.number) return;
    const now = labelOf(view);
    if (now === name || (!stays && now?.startsWith(`${name}/`))) goTo('primary');
    changed++;
    void refresh();
  }

  /** For the label that shows; also where the sidebar has no names. */
  const labelCommands = (): PaletteItem[] => {
    const name = labelOf(view);
    if (!name || !canChange || page !== 'list') return [];
    return [
      { id: 'rename-label', title: labelText.renameNamed(name), run: () => (renaming = name) },
      { id: 'delete-label', title: labelText.deleteNamed(name), run: () => void deleteLabel(name) },
    ];
  };

  /** The labels alone. */
  let choosing = $state(false);

  function openPalette() {
    const commands = strings.commands;
    const go = (id: string, title: string, run: () => void) => ({ id: `go-${id}`, title, hint: commands.goTo, run });
    const folder = (v: Folder) => go(v, strings.views[v], () => goTo(v));
    const msgid = reader?.current();
    const own = msgid ? $custom.commands : [];
    palette = [
      ...(reader?.commands() ?? []),
      ...own.map((c) => ({
        id: `own-${c.id}`,
        title: c.title,
        hint: c.key ? `${commands.own} ${keySigns(c.key)}` : commands.own,
        run: () => void runCommand(c, msgid!),
      })),
      { id: 'new', title: strings.newMail, run: () => openComposer(emptyDraft()) },
      { id: 'sync', title: strings.diag.syncNow, run: () => void Promise.all(shownNumbers.map(api.syncNow)).catch(() => show('diagnostics')) },
      ...(['primary', ...(tabs ? (['promotions'] as const) : []), 'starred'] as const).map(folder),
      go('drafts', strings.drafts, () => show('drafts')),
      ...(['sent', 'all', 'spam', 'trash'] as const).map(folder),
      ...labelItems(),
      ...labelCommands(),
      ...(!all && $openAccounts.length > 1 ? [go('all-accounts', strings.accounts.all, () => showMailOf(account!, true))] : []),
      ...$openAccounts
        .filter((a) => all || a.number !== account?.number)
        .map((a) => go(`account-${a.number}`, a.email, () => switchTo(a.number))),
      { id: 'add-account', title: strings.accounts.add, run: () => signingIn.set({ again: null }) },
      go('settings', strings.settings, () => show('settings')),
      go('diagnostics', strings.diagnostics, () => show('diagnostics')),
    ];
  }

  /** The menu bar asks: for the list, or for one of the user's own commands. */
  function menuCommand(id: string | null) {
    if (!account || document.querySelector('dialog[open], [aria-modal="true"]')) return;
    if (id === null) return openPalette();
    const own = $custom.commands.find((c) => c.id === id);
    const msgid = reader?.current();
    if (own && msgid) void runCommand(own, msgid);
    else if (own) showToast(strings.commands.noMail, null);
  }

  function onkeydown(e: KeyboardEvent) {
    if (command(e) && e.key === ',') {
      e.preventDefault();
      return show('settings');
    }
    if (e.key !== 'Escape' || e.defaultPrevented || open || search === null) return;
    if (typingIn(e.target)) return;
    clearSearch();
  }

  async function refresh() {
    const at = place;
    if (at === undefined) return;
    void countDrafts();
    void loadColours(shownNumbers);
    void labelsOf(shownNumbers).then((names) => at === place && names && (labels = names));
    const read = async (account: AccountNo) =>
      [await api.unreadCounts(account), { ...(await api.health(account)), account }] as const;
    // One that cannot be read does not hide the others.
    const answers = await Promise.all(shownNumbers.map((n) => read(n).catch(() => null)));
    const good = answers.filter((a) => a !== null);
    if (at !== place || !good.length) return;
    const sum = (of: keyof Counts) => good.reduce((n, [c]) => n + c[of], 0);
    counts = { primary: sum('primary'), promotions: sum('promotions'), spam: sum('spam') };
    healths = Object.fromEntries(good.map(([, h]) => [h.account, h]));
  }

  /** Goes where a clicked notification or the tray menu leads. An open composer stays. */
  async function followTarget() {
    if (!account) return;
    const target = await api.takeTarget().catch(() => null);
    if (!target) return;
    // Its entries are for the mail that was open.
    palette = null;
    if (target.kind === 'diagnostics') return show('diagnostics');
    // The mail of all accounts holds it too.
    if (!all) switchTo(target.account);
    if (target.kind === 'account') return;
    show('list');
    view = 'primary';
    if (target.kind === 'thread') open = { thrid: target.thrid };
  }

  $effect(() => {
    api.threadOpen(open?.thrid ?? null).catch(() => {});
  });

  onMount(() => {
    void loadAppearance();
    void loadCustom();
    const offs = [
      onEvent<SyncBusy>('sync-busy', (p) => {
        const h = healths[p.account];
        if (h) healths[p.account] = { ...h, syncBusy: p.busy };
      }),
      onEvent<SyncStatus>('sync-status', (h) => {
        // It does not know whether another process syncs.
        if (shows(h.account)) healths[h.account] = { ...h, syncBusy: healths[h.account]?.syncBusy ?? false };
      }),
      onEvent<OfAccount>('threads-changed', (p) => {
        if (!shows(p.account)) return;
        changed++;
        refresh();
      }),
      onEvent<OfAccount>('new-mail', (p) => {
        if (shows(p.account)) refresh();
      }),
      onEvent('open-target', followTarget),
      onEvent('menu-command', menuCommand),
      onEvent('save-now', () => void saveAll().then(api.quitReady)),
      onEvent('outbox-changed', countDrafts),
      onEvent('drafts-changed', countDrafts),
      onEvent('send-failed', countDrafts),
      onEvent('sent', () => {
        showToast(strings.sent, null);
        countDrafts();
      }),
    ];
    const unsubComposer = composer.subscribe(() => void countDrafts());
    // Listen first: what happens before is in `health`, the rest is an event.
    Promise.allSettled(offs)
      .then(loadAccounts)
      .then((all) => {
        showMailOf(all.find((a) => a.open) ?? null);
        // The click may have launched the app.
        followTarget();
      });
    const tick = setInterval(() => (healths = Object.fromEntries(Object.entries(healths).map(([n, h]) => [n, { ...h }]))), 30_000);
    return () => {
      clearInterval(tick);
      unsubComposer();
      offs.forEach((p) => p.then((off) => off()));
    };
  });

  function modal(node: HTMLDialogElement) {
    node.showModal();
  }

  // The sign-in happens over the window: what is open stays.
  // While the dialog is open, no view behind it sees a key.
  $effect(() => {
    if (!$signingIn) return;
    const stop = (e: KeyboardEvent) => e.stopPropagation();
    window.addEventListener('keydown', stop, true);
    return () => window.removeEventListener('keydown', stop, true);
  });
</script>

{#snippet top()}
  <div class="top" data-tauri-drag-region>
    {#if !split}
      <button onclick={() => (page = 'list')} title={strings.back} aria-label={strings.back}>
        <svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 18l-6-6 6-6" /></svg>
      </button>
    {/if}
  </div>
{/snippet}

<!-- The user may come back from editing the files. -->
<svelte:window {onkeydown} onfocus={loadCustom} bind:innerWidth={width} />

{#if account === null}
  <SignIn
    onsignedin={async (a) => {
      await signedIn(null)(a);
      // Diagnostics may have been asked for in the tray meanwhile.
      followTarget();
    }}
  />
{:else if account}
  <div class="app">
    <Sidebar
      {view}
      {counts}
      {health}
      {page}
      {draftCount}
      {labels}
      {labelText}
      onlabels={() => (choosing = true)}
      onrename={canChange ? (name) => (renaming = name) : undefined}
      ondelete={canChange ? deleteLabel : undefined}
      accounts={$openAccounts}
      account={account.number}
      {all}
      onaccount={switchTo}
      onall={() => showMailOf(account!, true)}
      onadd={() => signingIn.set({ again: null })}
      oncompose={() => openComposer(emptyDraft())}
      ondrafts={() => show('drafts')}
      ondiagnostics={() => show('diagnostics')}
      onsettings={() => show('settings')}
      onselect={goTo}
    />
    <main>
      {#each shown as a (a.number)}
        {const problem = $derived(healths[a.number]?.problem)}
        {#if problem?.kind === 'signed_out'}
          <Banner>{of(a, strings.signedOut)}<button onclick={() => signingIn.set({ again: a })}>{strings.signInAgain}</button></Banner>
        {:else if problem?.kind === 'keychain'}
          <Banner>{of(a, strings.keychainFailed(problem.detail))}</Banner>
        {/if}
        {#if healths[a.number]?.syncBusy}
          <Banner>{of(a, strings.syncBusy)}</Banner>
        {/if}
      {/each}
      <Banner failures />
      <UpdateBanner />
      {#key place}
        <div class={['panes', { split }]}>
          <section class={['column', { covered }]}>
            <SearchField
              bind:value={query}
              placeholder={all ? strings.searchAll : undefined}
              onsubmit={(q) => {
                page = 'list';
                search = q;
                open = null;
              }}
              onescape={() => {
                if (peek) peek = false;
                else if (search !== null) clearSearch();
              }}
              onsummon={() => (peek = covered || peek)}
            />
            <div class="stage">
              {#if page === 'drafts'}
                <DraftsView accounts={shownNumbers} {names} />
              {:else}
                <ThreadList
                  {view}
                  {counts}
                  {changed}
                  active={search === null && !covered}
                  keys={listKeys}
                  follow={split}
                  openId={open?.thrid ?? null}
                  {names}
                  {tabs}
                  onview={(v) => {
                    view = v;
                    if (split) open = null;
                  }}
                  onopen={openThread}
                  onclosed={() => (open = null)}
                />
              {/if}
              {#if search !== null}
                <SearchView
                  query={search}
                  accounts={shownNumbers}
                  {names}
                  active={!covered}
                  keys={listKeys}
                  follow={split}
                  openId={open?.thrid ?? null}
                  onopen={openThread}
                />
              {/if}
            </div>
          </section>
          {#if split || open || side}
            <section class={['reading', { covered: !split && peek }]}>
              {#if page === 'diagnostics'}
                {@render top()}
                <div class="sheet"><Diagnostics first={health?.account} /></div>
              {:else if page === 'settings'}
                {@render top()}
                <div class="sheet"><Settings email={account.email} /></div>
              {:else if open}
                <ThreadView
                  bind:this={reader}
                  oncommands={openPalette}
                  thrid={open.thrid}
                  {changed}
                  back={!split}
                  scope={search === null ? scopeOf(view) : undefined}
                  onreply={(on) => (replying = on)}
                  onclose={() => (peek ? (peek = false) : (open = null))}
                  ongone={() => (open = null)}
                />
              {:else}
                {@render top()}
                <p class="nothing">{strings.nothingOpen}</p>
              {/if}
            </section>
          {/if}
        </div>
      {/key}
    </main>
  </div>
{/if}

{#if $signingIn && account}
  {const dialog = $derived($signingIn)}
  <dialog
    class="renew"
    aria-labelledby="renew-title"
    {@attach modal}
    onclose={() => signingIn.set(null)}
  >
    <h2 id="renew-title">{dialog.again ? strings.signInAgain : strings.accounts.add}</h2>
    <SignInForm again={dialog.again} onsignedin={signedIn(dialog)} />
    <button class="cancel" onclick={(e) => e.currentTarget.closest('dialog')?.close()}>{strings.cancel}</button>
  </dialog>
{/if}

{#if palette}
  <Palette items={palette} onclose={() => (palette = null)} />
{/if}

{#if choosing}
  <Palette items={labelItems()} title={labelText.title} placeholder={labelText.showTitle} none={labelText.none} onclose={() => (choosing = false)} />
{/if}

{#if renaming && account}
  {const name = $derived(renaming)}
  <RenameLabel account={account.number} labels={account.labels} {name} ondone={(to) => renamed(name, to)} onclose={() => (renaming = null)} />
{/if}

<CommandHost />
<Toast />
<ComposeHost />
{#if linux && account}<ModelDialog />{/if}
<ConfirmDialog />
<PinDialog />

<style>
  .renew {
    margin: auto;
    padding: 18px 20px;
    background: var(--bg);
    color: var(--ink);
    border: 1px solid var(--line);
    border-radius: 10px;
  }
  .renew::backdrop {
    background: rgba(0, 0, 0, 0.35);
  }
  .renew h2 {
    margin: 0 0 10px;
    font-size: 16px;
  }
  .cancel {
    width: 100%;
    margin-top: 8px;
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 8px 18px;
    background: var(--bg);
  }
  .app {
    height: 100vh;
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    background: var(--side);
  }
  main {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .panes {
    position: relative;
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
    min-height: 0;
    padding: 8px 8px 8px 0;
  }
  /* The list and the mail are panels on the ground of the sidebar. */
  .column,
  .reading {
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: 12px;
  }
  .panes.split {
    grid-template-columns: clamp(300px, 27vw, var(--list-width)) minmax(0, 1fr);
  }
  .column {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--list);
  }
  .covered {
    visibility: hidden;
  }
  .stage {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .reading {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bg);
  }
  .panes:not(.split) .reading {
    position: absolute;
    inset: 8px 8px 8px 0;
  }
  .reading > :global(article) {
    flex: 1;
    min-height: 0;
  }
  .top {
    flex: none;
    min-height: 28px;
  }
  .top button {
    width: 38px;
    height: 34px;
    margin: 9px 0 0 16px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--ink2);
  }
  .top button:hover {
    background: var(--hover);
  }
  .sheet {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .nothing {
    flex: 1;
    display: grid;
    place-items: center;
    margin: 0 0 60px;
    color: var(--mute);
  }
</style>
