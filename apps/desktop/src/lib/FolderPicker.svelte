<script lang="ts">
  import type { Mail } from './actions';
  import { accountOf, api, type Id } from './api';
  import { moveTo, moveToNew } from './labels';
  import Palette, { type PaletteItem } from './Palette.svelte';
  import { strings } from './strings';

  let { mails, onmoved = () => {}, onclose }: { /** Of one account. */ mails: Mail[]; onmoved?: (ids: Id[]) => void; onclose: () => void } = $props();

  const text = strings.folders;
  let names = $state.raw<string[]>([]);
  let none = $state<string>(text.loading);
  /** The folders were read: before that one could be made that is there. */
  let known = $state(false);

  $effect(() => {
    const account = accountOf(mails[0].thrid);
    // Those with mail are known without a connection.
    api.folders(account).catch(() => api.labels(account)).then(
      (all) => {
        names = all;
        none = text.none;
        known = true;
      },
      () => (none = text.none),
    );
  });

  // Taken now: when an entry runs, the list is closed and the props are gone.
  const items = $derived.by((): PaletteItem[] => {
    const [of, moved] = [mails, onmoved];
    const go = (folder: string, title: string) => ({
      id: folder,
      title,
      run: () => void moveTo(of, folder, title).then(moved),
    });
    return [go('\\Inbox', strings.views.inbox), ...names.map((n) => go(n, n))];
  });

  const make = $derived.by(() => {
    const [of, moved] = [mails, onmoved];
    return (name: string) => () => void moveToNew(of, name).then(moved);
  });
  function create(query: string): PaletteItem | null {
    const name = query.trim();
    const there = [strings.views.inbox, ...names].some((n) => n.toLowerCase() === name.toLowerCase());
    return !name || there || !known ? null : { id: 'create', title: text.create(name), run: make(name) };
  }
</script>

<Palette {items} {create} title={text.title} placeholder={text.choose} {none} {onclose} />
