<script lang="ts">
  import type { Mail } from './actions';
  import { accountOf, api } from './api';
  import { setLabel } from './labels';
  import Palette, { type PaletteItem } from './Palette.svelte';
  import { strings } from './strings';

  let { mails, onclose }: { /** Of one account. */ mails: Mail[]; onclose: () => void } = $props();

  const text = strings.labels;
  let names = $state.raw<string[]>([]);
  /** On all of them. */
  let on = $state.raw(new Set<string>());
  let some = $state.raw(new Set<string>());

  $effect(() => {
    const of = mails;
    void Promise.all([api.labels(accountOf(of[0].thrid)), Promise.all(of.map((m) => api.getThread(m.thrid)))])
      .then(([all, threads]) => {
        if (of !== mails) return;
        names = all;
        const each = threads.map((t) => new Set(t.messages.flatMap((m) => m.labels)));
        some = new Set(each.flatMap((l) => [...l]));
        on = new Set([...some].filter((name) => each.every((l) => l.has(name))));
      })
      .catch(() => {});
  });

  // Taken now: when an entry runs, the list is closed and the props are gone.
  const put = $derived.by(() => {
    const of = mails;
    return (name: string, add: boolean) => () => void setLabel(of, name, add);
  });
  const item = (name: string): PaletteItem => ({
    id: `label-${name}`,
    title: name,
    hint: on.has(name) ? text.chosen : some.has(name) ? strings.many.some : undefined,
    run: put(name, !on.has(name)),
  });
  // Those that are on come first: to take one off is quick then.
  const items = $derived([...names.filter((n) => some.has(n)), ...names.filter((n) => !some.has(n))].map(item));

  function create(query: string): PaletteItem | null {
    const name = query.trim();
    if (!name || names.some((n) => n.toLowerCase() === name.toLowerCase())) return null;
    return { id: 'create', title: text.create(name), run: put(name, true) };
  }
</script>

<Palette {items} {create} title={text.title} placeholder={text.choose} none={text.none} {onclose} />
