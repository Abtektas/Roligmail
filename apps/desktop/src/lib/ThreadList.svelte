<script lang="ts">
  import { command } from './platform';
  import { focusSelected, inOverlay, onOwnButton, typingIn } from './keys';
  import { onDestroy, untrack } from 'svelte';
  import { createVirtualizer } from '@tanstack/svelte-virtual';
  import { accountOf, api, labelOf, scopeOf, type Folder, type ActionName, type Counts, type Id, type Thread, type View } from './api';
  import { menuActions, performAll, rowActions } from './actions';
  import { ACTION_ICONS } from './actionIcons';
  import { appearance } from './appearance';
  import type { Names } from './accounts';
  import AccountTag from './AccountTag.svelte';
  import Avatar from './Avatar.svelte';
  import { groupByDay } from './dayGroups';
  import { formatRowDate, senderName } from './format';
  import Icon from './Icon.svelte';
  import FolderPicker from './FolderPicker.svelte';
  import LabelPicker from './LabelPicker.svelte';
  import { labelColours, paint } from './labelColours';
  import { canLabel, canMove } from './labels';
  import { filterLikeThread } from './newFilter';
  import RowMenu from './RowMenu.svelte';
  import { formatSendTime } from './sendLater';
  import { unsnooze } from './snooze';
  import SnoozeDialog from './SnoozeDialog.svelte';
  import { soon } from './soon';
  import { isInboxView, isNavKey, nextAfterRemoval, nextIndex, removesRow, reselect } from './listNav';
  import { strings } from './strings';
  import { today } from './today';

  const PAGE = 100;
  const HEADING = 34;
  const ROW = { comfortable: 78, compact: 50 };

  let {
    view,
    counts,
    changed,
    active,
    keys = true,
    follow = false,
    openId = null,
    names = null,
    tabs = true,
    onview,
    onopen,
    onclosed = () => {},
  }: {
    view: View;
    counts: Counts | null;
    /** Bumped on `threads-changed`. */
    changed: number;
    /** False while something covers the list. */
    active: boolean;
    /** False while the arrow keys belong to what is beside the list. */
    keys?: boolean;
    /** The reading pane is beside the list: moving with the keys opens the mail. */
    follow?: boolean;
    /** The thread in the reading pane. */
    openId?: Id | null;
    /** Names the account in each row. */
    names?: Names | null;
    /** The Inbox has promotions apart. */
    tabs?: boolean;
    onview: (v: View) => void;
    onopen: (t: Thread) => void;
    /** An action on its row took the open thread out of the list. */
    onclosed?: () => void;
  } = $props();

  let rows = $state.raw<Thread[]>([]);
  let done = $state(false);
  let loading = false;
  let selected = $state(-1);
  let scroller = $state<HTMLDivElement | null>(null);
  const now = $derived(new Date($today));
  let generation = 0;

  const inbox = $derived(isInboxView(view));
  let unreadOnly = $state(false);
  const filtered = $derived(inbox && unreadOnly);
  /** Read while the filter is on: they stay until it is off. */
  const kept = new Set<Id>();

  /** Chosen for an action on all of them. */
  let picked = $state.raw<ReadonlySet<Id>>(new Set());
  const picks = $derived(rows.filter((t) => picked.has(t.thrid)));
  /** Where a range with Shift begins. */
  let anchor: Id | null = null;

  function toggle(t: Thread) {
    const set = new Set(picked);
    if (!set.delete(t.thrid)) set.add(t.thrid);
    picked = set;
    anchor = t.thrid;
  }

  function pickTo(index: number) {
    const from = rows.findIndex((t) => t.thrid === (anchor ?? rows[selected]?.thrid));
    const [a, b] = from < 0 ? [index, index] : [Math.min(from, index), Math.max(from, index)];
    picked = new Set([...picked, ...rows.slice(a, b + 1).map((t) => t.thrid)]);
    anchor ??= rows[from < 0 ? index : from].thrid;
  }

  function clearPicks() {
    picked = new Set();
    anchor = null;
  }

  const virtualizer = createVirtualizer<HTMLDivElement, HTMLDivElement>({
    count: 0,
    getScrollElement: () => scroller,
    estimateSize: () => ROW.comfortable,
    overscan: 12,
  });

  const groups = $derived(
    groupByDay(
      rows.map((t) => t.lastDate),
      now,
    ),
  );
  const compact = $derived($appearance.density === 'compact');

  $effect(() => {
    const { items } = groups;
    const row = ROW[$appearance.density];
    const el = scroller;
    untrack(() => {
      $virtualizer.setOptions({
        count: items.length,
        getScrollElement: () => el,
        estimateSize: (i) => (items[i]?.kind === 'day' ? HEADING : row),
      });
      // Sizes are kept by place, and a heading may now be where a mail was.
      $virtualizer.measure();
    });
  });

  // Also a thread opened by a notification gets its row marked: once, or a
  // page coming in would pull the selection back while the keys move it.
  let marked: Id | null = null;
  $effect(() => {
    if (openId === marked) return;
    const at = openId ? rows.findIndex((t) => t.thrid === openId) : -1;
    if (openId && at < 0) return; // not loaded yet
    marked = openId;
    if (at >= 0) selected = at;
  });

  const opening = soon();
  onDestroy(opening.cancel);
  // What the reading pane shows now was chosen later than the pending mail.
  $effect(() => {
    openId;
    keys;
    opening.cancel();
  });

  function openRow(t: Thread) {
    opening.cancel();
    onopen(t);
  }

  /** A row stays the same element when mail above it comes or goes. */
  function keyAt(place: number): string {
    const item = groups.items[place];
    return (item?.kind === 'mail' && rows[item.index]?.thrid) || `place-${place}`;
  }

  /** The last mail at or above a place in the list. */
  function mailAt(place: number): number {
    for (let i = place; i >= 0; i--) {
      const item = groups.items[i];
      if (item?.kind === 'mail') return item.index;
    }
    return 0;
  }

  function fetchRows(after: Thread | undefined, n: number): Promise<Thread[]> {
    const cursor = after ? { lastDate: after.lastDate, thrid: after.thrid } : null;
    return api.listThreads(view, cursor, n, filtered ? [...kept] : null);
  }

  // Opening a mail marks it as read.
  $effect(() => {
    if (openId && filtered && rows.some((t) => t.thrid === openId)) kept.add(openId);
  });

  async function loadMore() {
    if (loading || done) return;
    loading = true;
    const gen = generation;
    try {
      const page = await fetchRows(rows.at(-1), PAGE);
      if (gen !== generation) return;
      rows = rows.concat(page);
      done = page.length < PAGE;
    } finally {
      loading = false;
    }
  }

  // A new view starts from the top. The filter ends with the Inbox.
  $effect(() => {
    view;
    filtered;
    untrack(() => {
      if (!inbox) unreadOnly = false;
      kept.clear();
      clearPicks();
      generation++;
      opening.cancel();
      rows = [];
      done = false;
      loading = false;
      selected = -1;
      scroller?.scrollTo(0, 0);
      loadMore();
    });
  });

  // New or changed mail: re-read from the top through what is on screen,
  // so moved and new threads land in the right place.
  $effect(() => {
    if (changed === 0) return;
    untrack(refetchVisible);
  });

  function refetchVisible() {
    const items = $virtualizer.getVirtualItems();
    const lastVisible = mailAt(items.at(-1)?.index ?? 0);
    const lastPicked = rows.map((t) => picked.has(t.thrid)).lastIndexOf(true);
    const n = Math.max(PAGE, lastPicked < 0 ? 0 : lastPicked + PAGE, Math.min(rows.length, lastVisible + 50));
    const keep = rows[selected]?.thrid;
    const gen = ++generation;
    fetchRows(undefined, n).then((fresh) => {
      if (gen !== generation) return;
      rows = fresh;
      // One that left must not be chosen still when it comes back.
      if (picked.size) picked = new Set(fresh.map((t) => t.thrid).filter((id) => picked.has(id)));
      done = fresh.length < n;
      selected = reselect(fresh, keep, selected);
    });
  }

  // Page in when the visible range nears the end.
  $effect(() => {
    const last = $virtualizer.getVirtualItems().at(-1);
    const n = groups.items.length;
    if (last && last.index >= n - 20) untrack(loadMore);
  });

  function onkeydown(e: KeyboardEvent) {
    if (!active || e.defaultPrevented || e.altKey || typingIn(e.target) || inOverlay(e.target)) return;
    if (e.key === 'Escape' && picks.length && !menu) {
      e.preventDefault();
      return clearPicks();
    }
    if (!keys) return;
    if (command(e) && e.key === 'a' && rows.length) {
      e.preventDefault();
      picked = new Set(rows.map((t) => t.thrid));
      return;
    }
    if (e.metaKey || e.ctrlKey) return;
    if (e.key === 'x' && rows[selected]) {
      e.preventDefault();
      return toggle(rows[selected]);
    }
    if (isNavKey(e.key)) {
      e.preventDefault();
      const before = selected;
      selected = nextIndex(selected, e.key, rows.length);
      if (selected < 0) return;
      // The first mail brings its heading along.
      if (selected === 0) $virtualizer.scrollToOffset(0);
      else $virtualizer.scrollToIndex(groups.at[selected], { align: 'auto' });
      void focusSelected(scroller);
      const t = rows[selected];
      if (follow && selected !== before) opening.run(() => onopen(t));
    } else if (e.key === 'Enter' && rows[selected] && !onOwnButton(e.target)) {
      e.preventDefault();
      openRow(rows[selected]);
    }
  }

  const scope = $derived(scopeOf(view));

  let menu = $state<{ x: number; y: number; threads: Thread[] } | null>(null);

  /** The conversations that get a label. */
  let labelling = $state.raw<Thread[] | null>(null);
  /** Those that go to another folder. */
  let moving = $state.raw<Thread[] | null>(null);
  /** Those that leave the Inbox for a while. */
  let snoozing = $state.raw<Thread[] | null>(null);
  const more = (of: Thread[]) => {
    const then = (run: () => void) => () => {
      run();
      menu = null;
    };
    const [t] = of;
    const one = of.length === 1;
    const pick = one ? [{ title: picked.has(t.thrid) ? strings.many.unpick : strings.many.pick, run: then(() => toggle(t)) }] : [];
    if (scope !== 'mail') return pick;
    // Labels and folders belong to an account.
    const together = of.every((o) => accountOf(o.thrid) === accountOf(t.thrid));
    return [
      { title: strings.snooze.set, run: then(() => (snoozing = of)) },
      ...(view === 'snoozed' ? [{ title: strings.snooze.stop, run: then(() => of.forEach((o) => void unsnooze(o.thrid))) }] : []),
      ...(together && canLabel(t.thrid) ? [{ title: strings.labels.set, run: then(() => (labelling = of)) }] : []),
      ...(together && canMove(t.thrid) ? [{ title: strings.folders.move, run: then(() => (moving = of)) }] : []),
      ...(one ? [{ title: strings.prefs.filters.like, run: then(() => void filterLikeThread(t.thrid)) }] : []),
      ...pick,
    ];
  };

  /** Up to three labels of the row that have a colour. */
  const coloured = (t: Thread) =>
    t.labels
      .map((name) => ({ name, paint: paint($labelColours, [t.account], name) }))
      .filter((l) => l.paint)
      .slice(0, 3);

  async function act(of: Thread[], action: ActionName) {
    menu = null;
    if (action === 'mark_read' && filtered) for (const t of of) kept.add(t.thrid);
    const done = new Set((await performAll(of, scope, action)).map((t) => t.thrid));
    if (!done.size) return;
    const removes = removesRow(view, action);
    if (openId && done.has(openId) && (action === 'delete_forever' || removes)) onclosed();
    const change = (part: Partial<Thread>) => (rows = rows.map((r) => (done.has(r.thrid) ? { ...r, ...part } : r)));
    if (action === 'mark_read' || action === 'mark_unread') change({ unread: action === 'mark_unread' });
    else if (action === 'star' || (action === 'unstar' && !removes)) change({ starred: action === 'star' });
    else if (removes) {
      selected = nextAfterRemoval(rows, done, selected);
      rows = rows.filter((r) => !done.has(r.thrid));
    }
  }

  function oncontextmenu(e: MouseEvent, t: Thread) {
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, threads: picked.has(t.thrid) ? picks : [t] };
  }

  function onclick(e: MouseEvent, t: Thread, index: number) {
    if (command(e) || (e.target as Element).closest('.pick')) return toggle(t);
    if (e.shiftKey) return pickTo(index);
    selected = index;
    anchor = null;
    openRow(t);
  }

  const unread = (of: Thread[]) => of.some((t) => t.unread);
  const starred = (of: Thread[]) => of.every((t) => t.starred);
</script>

<svelte:window {onkeydown} />

<div class={['list', { hidden: !active }]}>
  <div class="head" data-tauri-drag-region>
    {#if picks.length}
      <button class="ic" title={strings.many.clear} aria-label={strings.many.clear} onclick={clearPicks}><Icon name="close" /></button>
      <h1 class="picks tabular" aria-live="polite">{strings.many.picked(picks.length)}</h1>
      {#each rowActions(scope, unread(picks), starred(picks)).filter((a) => a !== 'star' && a !== 'unstar') as a (a)}
        <button class="ic" title={strings.actionTips[a]} aria-label={strings.actionTips[a]} onclick={() => act(picks, a)}>
          <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">{#each ACTION_ICONS[a] as d}<path {d} />{/each}</svg>
        </button>
      {/each}
      <button
        class="ic"
        title={strings.many.more}
        aria-label={strings.many.more}
        onclick={(e) => {
          const at = e.currentTarget.getBoundingClientRect();
          menu = { x: at.left, y: at.bottom + 4, threads: picks };
        }}><Icon name="more" /></button
      >
    {:else}
      <h1 title={labelOf(view)}>{filtered ? strings.unread : inbox ? strings.views.inbox : (labelOf(view) ?? strings.views[view as Folder])}</h1>
      {#if inbox && tabs}
        <div class="tabs" role="tablist">
          <button role="tab" aria-selected={view === 'primary'} onclick={() => onview('primary')}>
            {strings.views.primary}
          </button>
          <button role="tab" aria-selected={view === 'promotions'} onclick={() => onview('promotions')}>
            {strings.views.promotions}
            {#if counts?.promotions}<small class="tabular">{counts.promotions}</small>{/if}
          </button>
        </div>
      {/if}
      {#if inbox}
        <button class="ic filter" aria-pressed={unreadOnly} title={strings.onlyUnread} aria-label={strings.onlyUnread} onclick={() => (unreadOnly = !unreadOnly)}>
          <Icon name="filter" />
        </button>
      {/if}
    {/if}
  </div>
  <div class="scroll" bind:this={scroller}>
    {#if done && rows.length === 0}
      <p class="empty">{filtered ? strings.noUnread : strings.emptyView}</p>
    {/if}
    <div class="inner" style:height="{$virtualizer.getTotalSize()}px">
      {#each $virtualizer.getVirtualItems() as place (keyAt(place.index))}
        {const item = $derived(groups.items[place.index])}
        {#if item?.kind === 'day'}
          <h2 style:transform="translateY({place.start}px)" style:height="{HEADING}px">{item.label}</h2>
        {:else if item && rows[item.index]}
          {const t = $derived(rows[item.index])}
          {const current = $derived(item.index === selected)}
          {const isPicked = $derived(picked.has(t.thrid))}
          <div
            class={['row', { u: t.unread, sel: current, compact, picked: isPicked }]}
            style:transform="translateY({place.start}px)"
            style:height="{place.size}px"
          >
            <button
              class="open"
              tabindex={current || (selected < 0 && item.index === 0) ? 0 : -1}
              aria-current={current ? 'true' : undefined}
              onclick={(e) => onclick(e, t, item.index)}
              oncontextmenu={(e) => oncontextmenu(e, t)}
            >
              {#if t.unread && !(compact && isPicked)}<span class="dot" role="img" aria-label={strings.unread}></span>{/if}
              {#if !compact || isPicked}
                <!-- A click on the picture picks the mail. For the keyboard there is `x`. -->
                <span class="pick" role={isPicked ? 'img' : undefined} aria-label={isPicked ? strings.many.isPicked : undefined}>
                  {#if !compact}<Avatar sender={t.participants[0]} />{/if}
                  <span class="check"><Icon name="check" /></span>
                </span>
              {/if}
              <span class="text">
                <span class="line">
                  <span class="f">{t.participants.map(senderName).join(', ')}</span>
                  {#if t.messageCount > 1}<span class="n tabular">{t.messageCount}</span>{/if}
                  <span class="gap"></span>
                  {#if t.hasAttachments}<svg class="clip" viewBox="0 0 24 24" role="img" aria-label={strings.hasAttachment}
                      ><path d="m21 11-8.6 8.6a5 5 0 0 1-7-7L14 4a3.3 3.3 0 0 1 4.7 4.7L10 17.3a1.7 1.7 0 0 1-2.3-2.3l8-8" /></svg
                    >{/if}
                  <span class="d tabular">{view === 'snoozed' && t.snoozedUntil ? formatSendTime(t.snoozedUntil, now) : formatRowDate(t.lastDate, now)}</span>
                </span>
                <span class="line">
                  <span class="s">{t.subject || strings.noSubject}</span>
                  {#each coloured(t) as l (l.name)}
                    <span class="colour" role="img" aria-label={l.name} title={l.name} style:background={l.paint}></span>
                  {/each}
                  {#if names}<AccountTag name={names[t.account]} />{/if}
                  {#if t.starred}<span class="starred" role="img" aria-label={strings.starred}><Icon name="star" /></span>{/if}
                </span>
                {#if !compact}<span class="snip">{t.snippet ?? ''}</span>{/if}
              </span>
            </button>
            <div class="acts">
              {#each rowActions(scope, t.unread, t.starred) as a (a)}
                <button class={['ic', { starred: a === 'unstar' }]} title={strings.actionTips[a]} aria-label={strings.actionTips[a]} onclick={() => act([t], a)}>
                  <svg class="icon" viewBox="0 0 24 24" aria-hidden="true">{#each ACTION_ICONS[a] as d}<path {d} />{/each}</svg>
                </button>
              {/each}
            </div>
          </div>
        {/if}
      {/each}
    </div>
  </div>
</div>

{#if menu}
  {const m = $derived(menu)}
  <RowMenu
    x={m.x}
    y={m.y}
    actions={menuActions(scope, unread(m.threads), starred(m.threads))}
    onpick={(a) => act(m.threads, a)}
    more={more(m.threads)}
    onclose={() => (menu = null)}
  />
{/if}

{#if moving}
  <FolderPicker
    mails={moving}
    onmoved={(ids) => {
      if (openId && ids.includes(openId)) onclosed();
    }}
    onclose={() => (moving = null)}
  />
{/if}

{#if snoozing}
  <SnoozeDialog
    mails={snoozing}
    onsnoozed={(ids) => {
      if (inbox && openId && ids.includes(openId)) onclosed();
    }}
    onclose={() => (snoozing = null)}
  />
{/if}

{#if labelling}
  <LabelPicker mails={labelling} onclose={() => (labelling = null)} />
{/if}

<style>
  .list {
    flex: 1;
    container-type: inline-size;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .hidden {
    visibility: hidden; /* keeps the scroll position under what covers it */
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 46px;
    padding: 0 14px 0 20px;
  }
  h1 {
    flex: 1;
    margin: 0;
    font-size: 21px;
    font-weight: 700;
    letter-spacing: -0.01em;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .head .picks {
    font-size: 15px;
  }
  .head > .ic {
    flex: none;
  }
  .tabs {
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: var(--field);
    font-size: 12.5px;
  }
  .tabs button {
    height: 26px;
    padding: 0 10px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--ink2);
    white-space: nowrap;
  }
  .tabs button[aria-selected='true'] {
    background: var(--bg);
    color: var(--ink);
    font-weight: 600;
  }
  .tabs small {
    margin-left: 3px;
    font-size: 11.5px;
    color: var(--mute);
  }
  /* The heading needs the room of the count. */
  @container (max-width: 355px) {
    h1 {
      font-size: 18px;
    }
    .tabs button {
      padding: 0 8px;
    }
    .tabs small {
      display: none;
    }
  }
  .scroll {
    flex: 1;
    overflow-y: auto;
    min-height: 0;
  }
  .inner {
    position: relative;
    width: 100%;
  }
  .empty {
    margin: 0;
    padding: 16px 20px;
    color: var(--mute);
  }
  h2 {
    position: absolute;
    top: 0;
    left: 0;
    margin: 0;
    padding: 12px 20px 0 28px;
    font-size: 12px;
    font-weight: 600;
    color: var(--mute);
  }
  .row {
    position: absolute;
    top: 0;
    left: 8px;
    width: calc(100% - 16px);
  }
  .open {
    position: relative;
    width: 100%;
    height: calc(100% - 4px);
    margin: 2px 0;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 12px 0 20px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    text-align: left;
  }
  /* Unread mail stands out from the list; read mail lies in it. */
  .u .open {
    background: var(--bg);
    box-shadow: 0 0 0 1px var(--line);
  }
  .row:hover .open {
    background: var(--hover);
  }
  .row.picked .open {
    background: var(--accbg);
  }
  .pick {
    position: relative;
    flex: none;
  }
  /* Over the picture of the sender, or where the dot of unread mail is. */
  .check {
    position: absolute;
    inset: 0;
    display: none;
    place-items: center;
    border: 2px solid var(--acc);
    border-radius: 50%;
    background: var(--bg);
    color: transparent;
  }
  .pick:hover .check,
  .picked .check {
    display: grid;
  }
  .picked .check {
    background: var(--acc);
    color: var(--onacc);
  }
  .compact .pick {
    position: absolute;
    left: 2px;
    width: 16px;
    height: 16px;
  }
  .compact .check {
    border: 0;
  }
  .compact .check :global(.icon) {
    width: 12px;
    height: 12px;
  }
  .row.sel .open {
    background: var(--sel);
    box-shadow: none;
  }
  /* A soft line, so that one read mail ends where the next begins. */
  .row::after {
    content: '';
    position: absolute;
    right: 12px;
    bottom: 0;
    left: 20px;
    height: 1px;
    background: var(--line);
    opacity: 0.6;
    pointer-events: none;
  }
  .row.sel::after,
  .row.u::after,
  .row:has(+ .sel)::after,
  .row:has(+ .u)::after {
    display: none;
  }
  .text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .f,
  .s,
  .snip {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gap {
    flex: 1;
  }
  .n,
  .d {
    flex: none;
    font-size: 12px;
    color: var(--mute);
  }
  .s {
    flex: 1;
    font-size: 13.5px;
    color: var(--ink2);
  }
  .snip {
    min-height: 1.45em;
    font-size: 13px;
    color: var(--mute);
  }
  .sel .snip,
  .sel .n,
  .sel .d {
    color: var(--ink2);
  }
  .f {
    color: var(--ink);
    font-weight: 500;
  }
  .u .f,
  .u .s {
    color: var(--ink);
    font-weight: 700;
  }
  .line .starred {
    flex: none;
    display: flex;
  }
  .line .starred :global(.icon) {
    width: 14px;
    height: 14px;
  }
  .colour {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  /* Before the sender, where the eye runs down the list. */
  .dot {
    position: absolute;
    top: 50%;
    left: 6px;
    margin-top: -4px;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--acc2);
  }
  .clip {
    flex: none;
    width: 13px;
    height: 13px;
    color: var(--mute);
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
  }
  /* Over the date, for the mouse and for the keyboard. */
  .acts {
    position: absolute;
    top: 6px;
    right: 6px;
    display: none;
    gap: 2px;
    border-radius: 7px;
    background: var(--hover);
  }
  .sel .acts {
    background: var(--sel);
  }
  .row:hover .acts,
  .row:has(:focus-visible) .acts {
    display: flex;
  }
  .ic {
    width: 28px;
    height: 26px;
    padding: 0;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--ink2);
  }
  .ic:hover {
    background: var(--field);
    color: var(--ink);
  }
  .filter {
    flex: none;
  }
  .filter[aria-pressed='true'] {
    background: var(--accbg);
    color: var(--accink);
  }
  .ic.starred {
    color: var(--star);
  }
</style>
