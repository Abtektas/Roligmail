<script lang="ts">
  /** Whose mail a row is, where the list holds that of several accounts. */
  let { name }: { name: string | undefined } = $props();
</script>

{#if name}<span class="tag" title={name}>{name}</span>{/if}

<style>
  .tag {
    flex: none;
    max-width: 40%;
    padding: 0 6px;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: 6px;
    font-size: 11px;
    font-weight: 450;
    line-height: 16px;
    color: var(--ink2);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
