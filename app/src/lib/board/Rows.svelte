<script lang="ts">
  // One row per watermark group, then Not grouped, then the dashed row that starts a new group.
  import { imageUrl } from '../api';
  import { copy } from '../copy';
  import { pictureVersion, versionOf } from './drawings.svelte';
  import type { BoardPhoto, BoardState, PhotoId, PhotoInfo } from '../types';

  type Props = {
    board: BoardState;
    names: Map<PhotoId, PhotoInfo>;
    selected: PhotoId[];
    /** The group whose row is current: a number, or null for Not grouped. */
    current: number | null;
    arrivedGroups: number[];
    arrivedPhotos: PhotoId[];
    /** A drag is in progress: every row is a drop target. */
    dragging: boolean;
    /** The row under the pointer while dragging: "g:2", "notGrouped" or "newGroup". */
    over: string | null;
    onRow: (group: number | null) => void;
    onThumb: (id: PhotoId, group: number | null, e: MouseEvent) => void;
    onPress: (id: PhotoId, e: PointerEvent) => void;
  };

  let { board, names, selected, current, arrivedGroups, arrivedPhotos, dragging, over, onRow, onThumb, onPress }: Props =
    $props();

  const nameOf = (id: PhotoId) => names.get(id)?.name ?? '';
  const photoCount = (n: number) => copy.addPhotos.count(n);
</script>

{#snippet thumb(id: PhotoId, group: number | null, p: BoardPhoto | null)}
  <li data-arrived={arrivedPhotos.includes(id) ? '' : undefined}>
    <button
      type="button"
      class="thumb"
      aria-label={nameOf(id)}
      aria-pressed={selected.includes(id)}
      data-photo={id}
      onclick={(e) => onThumb(id, group, e)}
      onpointerdown={(e) => onPress(id, e)}
    >
      <img src={imageUrl('board', id, pictureVersion(id, group, p?.spot ?? null))} alt="" draggable="false" loading="lazy" />
      {#if p}
        {#if p.unsure}
          <span class="badge" data-badge="unsure" title={copy.board.unsureLabel}>{copy.board.unsure}</span>
        {:else if p.likely}
          <span class="badge" data-badge="likely" title={copy.board.likelyTip}>&#10003;</span>
        {:else}
          <span class="badge" data-badge="sure" aria-hidden="true">&#10003;</span>
        {/if}
      {/if}
    </button>
    {#if p?.moved}
      <span class="moved">{copy.board.moved}</span>
    {/if}
  </li>
{/snippet}

<!-- A row is a click target for the pointer; the keyboard reaches the same through its head button. -->
<div class="rows">
  {#each board.groups as g (g.number)}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <section
      class="row"
      aria-label={copy.board.groupLabel(g.number, g.savedName)}
      data-row="g:{g.number}"
      data-current={current === g.number ? '' : undefined}
      data-arrived={arrivedGroups.includes(g.number) ? '' : undefined}
      data-drop-target={dragging ? '' : undefined}
      data-over={over === `g:${g.number}` ? '' : undefined}
      onclick={() => onRow(g.number)}
    >
      <button type="button" class="head" aria-pressed={current === g.number}>
        {#if g.hasDrawing}
          <img class="shape" src={imageUrl('shape', g.number, versionOf(g.number))} alt="" draggable="false" />
        {/if}
        <span class="title">{copy.board.groupLabel(g.number, g.savedName)}</span>
        <span>{photoCount(g.photos.length)}</span>
        <span>{g.hasDrawing ? copy.board.hasDrawing : copy.board.noDrawing}</span>
        {#if g.likely > 0}
          <span class="likely">{copy.board.likely(g.likely)}</span>
        {/if}
      </button>
      <ul class="thumbs">
        {#each g.photos as p (p.id)}
          {@render thumb(p.id, g.number, p)}
        {:else}
          <li class="empty">{copy.board.emptyGroup}</li>
        {/each}
      </ul>
    </section>
  {/each}

  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
  <section
    class="row"
    aria-label={copy.board.notGrouped}
    data-row="notGrouped"
    data-current={current === null ? '' : undefined}
    data-drop-target={dragging ? '' : undefined}
    data-over={over === 'notGrouped' ? '' : undefined}
    onclick={() => onRow(null)}
  >
    <div class="head">
      <span class="title">{copy.board.notGrouped}</span>
      <span>{photoCount(board.notGrouped.length)}</span>
      {#if board.stillLooking.length > 0}
        <span class="looking">{copy.board.stillLooking(board.stillLooking.length)}</span>
      {/if}
    </div>
    <ul class="thumbs">
      {#each board.notGrouped as id (id)}
        {@render thumb(id, null, null)}
      {/each}
      {#each board.unreadable as id (id)}
        <li class="problem">
          <span class="name">{nameOf(id)}</span>
          <span>{copy.photoProblem[names.get(id)?.problem ?? 'damaged']}</span>
        </li>
      {/each}
    </ul>
  </section>

  <section
    class="row new"
    aria-label={copy.board.newGroupRow}
    data-row="newGroup"
    data-drop-target={dragging ? '' : undefined}
    data-over={over === 'newGroup' ? '' : undefined}
  >
    <p>{copy.board.newGroupRow}</p>
  </section>
</div>

<style>
  .rows {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .row {
    padding: var(--space-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .row[data-current] {
    border-color: var(--accent);
  }
  .row[data-arrived] {
    animation: arrive 2s ease-out;
  }
  .row[data-drop-target] {
    border-style: dashed;
    border-color: var(--accent);
  }
  .row[data-over] {
    background: color-mix(in srgb, var(--accent) 15%, var(--surface));
  }
  .new {
    border-style: dashed;
    color: var(--text-muted);
    text-align: center;
  }
  .new p {
    margin: 0;
    padding: var(--space-2);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    margin-bottom: var(--space-2);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
  }
  .title {
    font-weight: 600;
  }
  .shape {
    height: 32px;
    border-radius: 4px;
    background: var(--track);
  }
  .likely {
    color: var(--warning);
  }
  .looking {
    color: var(--text-muted);
  }
  .thumbs {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .thumbs li {
    position: relative;
    display: flex;
    flex-direction: column;
    width: 96px;
  }
  .thumbs li[data-arrived] {
    animation: arrive 2s ease-out;
  }
  .empty {
    width: auto;
    color: var(--text-muted);
  }
  .thumb {
    position: relative;
    display: block;
    width: 96px;
    height: 96px;
    padding: 0;
    overflow: hidden;
    border: 2px solid transparent;
    border-radius: var(--radius);
    background: var(--track);
    touch-action: none;
    user-select: none;
  }
  .thumb[aria-pressed='true'] {
    border-color: var(--accent);
  }
  .thumb img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .badge {
    position: absolute;
    top: 2px;
    right: 2px;
    min-width: 20px;
    padding: 0 4px;
    border-radius: 10px;
    background: var(--surface);
    font-size: var(--text-small);
    font-weight: 700;
    line-height: 20px;
    text-align: center;
  }
  .badge[data-badge='sure'] {
    color: #1f9d55;
  }
  .badge[data-badge='likely'] {
    color: #c99a00;
  }
  .badge[data-badge='unsure'] {
    background: var(--warning);
    color: #1c1f24;
  }
  .moved {
    color: var(--text-muted);
    font-size: var(--text-small);
  }
  .problem {
    justify-content: center;
    gap: var(--space-1);
    min-height: 96px;
    padding: var(--space-2);
    border-radius: var(--radius);
    background: var(--track);
    color: var(--text-muted);
    font-size: var(--text-small);
    overflow-wrap: anywhere;
  }
  .problem .name {
    color: var(--text);
    font-weight: 600;
  }
  @keyframes arrive {
    from {
      background: color-mix(in srgb, var(--accent) 30%, var(--surface));
    }
  }
</style>
