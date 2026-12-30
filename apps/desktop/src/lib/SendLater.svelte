<script lang="ts">
  import Popover from './Popover.svelte';
  import { strings } from './strings';
  import TimePicker from './TimePicker.svelte';

  let { onpick, onclose }: { onpick: (at: number) => void; onclose: () => void } = $props();

  const text = strings.sendLater;
</script>

<Popover label={text.title} {onclose}>
  <TimePicker {onpick} button={text.schedule} note={text.note} />
</Popover>
