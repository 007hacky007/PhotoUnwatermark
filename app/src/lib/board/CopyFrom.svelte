<script lang="ts">
  // The list "Copy drawing from...": the other groups that have a drawing and the saved
  // watermarks. Reading the library is a job, so the saved ones wait while finding runs;
  // a group's drawing is already here and can always be copied.
  import { onMount } from 'svelte';
  import { imageUrl, listSaved } from '../api';
  import { copy } from '../copy';
  import { finding } from '../finding.svelte';
  import type { BoardGroup, SavedInfo } from '../types';
  import { versionOf } from './drawings.svelte';

  type Props = {
    groups: BoardGroup[];
    onGroup: (g: BoardGroup) => void;
    onSaved: (s: SavedInfo) => void;
  };

  let { groups, onGroup, onSaved }: Props = $props();

  let saved: SavedInfo[] = $state([]);

  onMount(() => {
    let gone = false;
    listSaved().then(
      (list) => {
        if (!gone) saved = list;
      },
      () => {},
    );
    return () => (gone = true);
  });
</script>

<ul class="list" data-testid="copy-from">
  {#each groups as g (g.number)}
    <li>
      <button type="button" onclick={() => onGroup(g)}>
        <img src={imageUrl('shape', g.number, versionOf(g.number))} alt="" draggable="false" />
        <span>{copy.board.groupLabel(g.number, g.savedName)}</span>
      </button>
    </li>
  {/each}
  {#each saved as s (s.id)}
    <li>
      <button
        type="button"
        disabled={finding.running}
        aria-describedby={finding.running ? 'copy-waiting' : undefined}
        onclick={() => onSaved(s)}
      >
        <img src={imageUrl('saved', s.id)} alt="" draggable="false" />
        <span>{copy.board.copySaved(s.name)}</span>
      </button>
    </li>
  {/each}
</ul>
{#if finding.running && saved.length > 0}
  <span class="reason" id="copy-waiting">{copy.finding.waiting}</span>
{/if}

<style>
  .list {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  button {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }
  img {
    height: 40px;
    max-width: 80px;
    object-fit: contain;
    background: var(--surface);
  }
  .reason {
    color: var(--text-muted);
  }
</style>
