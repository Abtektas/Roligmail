<script lang="ts">
  import { accountOf, api, type Id } from './api';
  import { setLabel } from './labels';
  import Palette, { type PaletteItem } from './Palette.svelte';
  import { strings } from './strings';

  let { thrid, subject, onclose }: { thrid: Id; subject: string; onclose: () => void } = $props();

  const text = strings.labels;
  let names = $state.raw<string[]>([]);
  let on = $state.raw(new Set<string>());

  $effect(() => {
    const id = thrid;
    void Promise.all([api.labels(accountOf(id)), api.getThread(id)])
      .then(([all, thread]) => {
        if (id !== thrid) return;
        names = all;
        on = new Set(thread.messages.flatMap((m) => m.labels));
      })
      .catch(() => {});
  });

  // Taken now: when an entry runs, the list is closed and the props are gone.
  const put = $derived.by(() => {
    const [id, of] = [thrid, subject];
    return (name: string, add: boolean) => () => void setLabel(id, name, add, of);
  });
  const item = (name: string): PaletteItem => ({
    id: `label-${name}`,
    title: name,
    hint: on.has(name) ? text.chosen : undefined,
    run: put(name, !on.has(name)),
  });
  // Those that are on come first: to take one off is quick then.
  const items = $derived([...names.filter((n) => on.has(n)), ...names.filter((n) => !on.has(n))].map(item));

  function create(query: string): PaletteItem | null {
    const name = query.trim();
    if (!name || names.some((n) => n.toLowerCase() === name.toLowerCase())) return null;
    return { id: 'create', title: text.create(name), run: put(name, true) };
  }
</script>

<Palette {items} {create} title={text.title} placeholder={text.choose} none={text.none} {onclose} />
