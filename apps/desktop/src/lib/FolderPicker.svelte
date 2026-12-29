<script lang="ts">
  import { accountOf, api, type Id } from './api';
  import { moveTo } from './labels';
  import Palette, { type PaletteItem } from './Palette.svelte';
  import { strings } from './strings';

  let { thrid, subject, onmoved = () => {}, onclose }: { thrid: Id; subject: string; onmoved?: (thrid: Id) => void; onclose: () => void } = $props();

  const text = strings.folders;
  let names = $state.raw<string[]>([]);
  let none = $state<string>(text.loading);

  $effect(() => {
    const account = accountOf(thrid);
    // Those with mail are known without a connection.
    api.folders(account).catch(() => api.labels(account)).then(
      (all) => {
        names = all;
        none = text.none;
      },
      () => (none = text.none),
    );
  });

  // Taken now: when an entry runs, the list is closed and the props are gone.
  const items = $derived.by((): PaletteItem[] => {
    const [id, of, moved] = [thrid, subject, onmoved];
    const go = (folder: string, title: string) => ({
      id: folder,
      title,
      run: () => void moveTo(id, folder, title, of).then((done) => done && moved(id)),
    });
    return [go('\\Inbox', strings.views.inbox), ...names.map((n) => go(n, n))];
  });
</script>

<Palette {items} title={text.title} placeholder={text.choose} {none} {onclose} />
