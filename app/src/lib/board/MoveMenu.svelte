<script lang="ts">
  // "Move to group...": a menu of every place the selected photos can go.
  import { onMount } from 'svelte';
  import { copy } from '../copy';
  import type { BoardGroup, MoveTo } from '../types';

  type Props = {
    groups: BoardGroup[];
    onChoose: (to: MoveTo) => void;
    /** Escape, or a click outside: the caller puts the focus back. */
    onClose: () => void;
  };

  let { groups, onChoose, onClose }: Props = $props();

  let menu: HTMLDivElement;

  const items = () => [...menu.querySelectorAll<HTMLElement>('[role="menuitem"]')];

  onMount(() => {
    items()[0]?.focus();
  });

  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      onClose();
      return;
    }
    const all = items();
    const at = all.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      all[(at + 1) % all.length]?.focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      all[(at - 1 + all.length) % all.length]?.focus();
    } else if (e.key === 'Tab') {
      e.preventDefault();
      onClose();
    }
  }

  function outside(e: PointerEvent) {
    const target = e.target as Element;
    if (!menu.contains(target) && !target.closest('[data-menu-trigger]')) onClose();
  }
</script>

<svelte:window onpointerdown={outside} />

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="menu" role="menu" aria-label={copy.board.moveTo} bind:this={menu} onkeydown={keydown}>
  {#each groups as g (g.number)}
    <button type="button" role="menuitem" onclick={() => onChoose({ group: g.number })}>
      {copy.board.groupLabel(g.number, g.savedName)}
    </button>
  {/each}
  <button type="button" role="menuitem" onclick={() => onChoose('notGrouped')}>{copy.board.notGrouped}</button>
  <button type="button" role="menuitem" onclick={() => onChoose('newGroup')}>{copy.board.moveToNew}</button>
</div>

<style>
  .menu {
    position: absolute;
    top: calc(100% + var(--space-1));
    left: 0;
    z-index: 10;
    display: flex;
    flex-direction: column;
    min-width: 200px;
    max-height: 50vh;
    overflow: auto;
    padding: var(--space-1);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: 0 4px 16px rgb(0 0 0 / 20%);
  }
  button {
    text-align: left;
    border: 0;
    background: transparent;
  }
  button:hover,
  button:focus-visible {
    background: var(--track);
  }
</style>
