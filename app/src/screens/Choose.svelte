<script lang="ts">
  // "Choose photos to clean": every grouped photo starts picked; the person unpicks the ones to
  // leave as they are. Picks live in the app, so coming back shows them as they were left.
  import { onMount } from 'svelte';
  import { boardState, imageUrl, listPhotos, setPicked } from '../lib/api';
  import { copy } from '../lib/copy';
  import type { BoardState, PhotoId, PhotoInfo } from '../lib/types';
  import type { Wizard } from '../lib/wizard.svelte';

  let { wizard }: { wizard: Wizard } = $props();

  const c = copy.choose;

  let board = $state.raw<BoardState | null>(null);
  let names: Map<PhotoId, PhotoInfo> = $state.raw(new Map());
  let error: string | null = $state(null);

  onMount(() => {
    void load();
  });

  async function load() {
    try {
      const [state, list] = await Promise.all([boardState(), listPhotos()]);
      names = new Map(list.map((p) => [p.id, p]));
      board = state;
    } catch {
      error = c.loadFailed;
    }
  }

  /** The groups that have photos, in board order. */
  const groups = $derived((board?.groups ?? []).filter((g) => g.photos.length > 0));
  const total = $derived(groups.reduce((n, g) => n + g.photos.filter((p) => p.picked).length, 0));
  const notGrouped = $derived(board?.notGrouped.length ?? 0);
  /** Listed on the board at the end of Not grouped; here on a line of their own. */
  const unreadable = $derived(board?.unreadable.length ?? 0);

  /** Sets the pick of `ids` in the app and on the screen; the screen goes back to the app's state on a failure. */
  async function pick(ids: PhotoId[], picked: boolean) {
    if (board === null || ids.length === 0) return;
    error = null;
    const was = board;
    board = {
      ...was,
      groups: was.groups.map((g) => ({
        ...g,
        photos: g.photos.map((p) => (ids.includes(p.id) ? { ...p, picked } : p)),
      })),
    };
    try {
      await setPicked(ids, picked);
    } catch {
      error = c.pickFailed;
      await load();
    }
  }
</script>

<section class="choose">
  <h1>{c.heading}</h1>
  <p>{c.intro}</p>

  {#if error !== null}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#each groups as g (g.number)}
    {@const ids = g.photos.map((p) => p.id)}
    <section class="block" aria-label={copy.board.groupLabel(g.number, g.savedName)}>
      <div class="head">
        <span class="title">{copy.board.groupLabel(g.number, g.savedName)}</span>
        <span>{c.picked(g.photos.filter((p) => p.picked).length, g.photos.length)}</span>
        <button type="button" onclick={() => pick(ids, true)}>{c.pickAll}</button>
        <button type="button" onclick={() => pick(ids, false)}>{c.pickNone}</button>
      </div>
      <ul class="thumbs">
        {#each g.photos as p (p.id)}
          <li>
            <button
              type="button"
              class="thumb"
              class:faded={!p.picked}
              aria-label={c.pickOne(names.get(p.id)?.name ?? '')}
              aria-pressed={p.picked}
              onclick={() => pick([p.id], !p.picked)}
            >
              <img src={imageUrl('thumb', p.id)} alt="" draggable="false" loading="lazy" />
            </button>
          </li>
        {/each}
      </ul>
    </section>
  {/each}

  {#if notGrouped > 0}
    <p class="note">{c.notGrouped(notGrouped)}</p>
  {/if}
  {#if unreadable > 0}
    <p class="note">{c.unreadable(unreadable)}</p>
  {/if}

  <footer>
    <button type="button" onclick={() => wizard.go('board')}>{copy.common.back}</button>
    <button type="button" class="primary" disabled={total === 0} onclick={() => wizard.go('remove')}>
      {c.clean(total)}
    </button>
  </footer>
</section>

<style>
  .choose {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    width: min(56rem, 100%);
    margin: 0 auto;
    padding: var(--space-5) var(--space-5) 0;
  }
  h1,
  p {
    margin: 0;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }
  .title {
    font-weight: 600;
  }
  .thumbs {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .thumb {
    padding: 0;
    border: 2px solid transparent;
    border-radius: var(--radius);
    background: none;
  }
  .thumb[aria-pressed='true'] {
    border-color: var(--accent, currentColor);
  }
  .thumb img {
    display: block;
    width: 96px;
    height: 72px;
    object-fit: cover;
    border-radius: var(--radius);
  }
  .thumb.faded img {
    opacity: 0.35;
  }
  .error {
    color: var(--danger);
  }
  .note {
    color: var(--text-muted);
  }
  footer {
    position: sticky;
    bottom: 0;
    display: flex;
    justify-content: space-between;
    gap: var(--space-2);
    padding: var(--space-3) 0;
    background: var(--bg);
  }
</style>
