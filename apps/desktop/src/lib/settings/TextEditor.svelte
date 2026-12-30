<script lang="ts">
  import { onMount } from 'svelte';
  import { createEditor } from '../editor';

  /** The editor of a mail, for a piece of text in Settings. */
  let { html, label, onchange }: { html: string; label: string; onchange: (html: string, text: string) => void } = $props();

  let el = $state<HTMLDivElement>();

  onMount(() => {
    if (!el) return;
    // Pictures would need a file in every mail.
    const editor = createEditor(el, html, onchange, { url: () => null, paste: () => {} }, label);
    return () => editor.destroy();
  });
</script>

<div class="editor" bind:this={el}></div>

<style>
  .editor {
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
    font-size: 14px;
  }
  .editor :global(.editor-body) {
    min-height: 72px;
    max-height: 240px;
    overflow-y: auto;
    padding: 10px 12px;
    outline: none;
  }
  .editor:focus-within {
    border-color: var(--acc);
  }
  .editor :global(p) {
    margin: 0;
  }
</style>
