<script lang="ts">
  import { onMount } from 'svelte';
  import {
    addPaths,
    boardState,
    chooseFolder,
    choosePhotos,
    imageUrl,
    listPhotos,
    onDragDrop,
    removePhoto,
  } from '../lib/api';
  import { copy } from '../lib/copy';
  import { startFinding } from '../lib/finding.svelte';
  import { sizeMeter } from '../lib/sizes';
  import type { PhotoInfo, Skipped, UserError } from '../lib/types';
  import type { Wizard } from '../lib/wizard.svelte';

  let { wizard }: { wizard: Wizard } = $props();

  let photos: PhotoInfo[] = $state([]);
  let skipped: Skipped[] = $state([]);
  let error: string | null = $state(null);
  let hovering = $state(false);
  /** True while photos are added or removed; the list must not change twice at once. */
  let adding = $state(false);
  /** True when the board already has groups: this screen then adds more photos to them. */
  let groupsExist = $state(false);
  /** True once the board has answered: Find waits for it to know where to go. */
  let boardKnown = $state(false);

  const meter = $derived(sizeMeter(photos));

  onMount(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    listPhotos()
      .then((list) => (photos = list))
      .catch(() => {});
    Promise.resolve()
      .then(() => boardState())
      .then((board) => (groupsExist = board.groups.length > 0))
      .catch(() => {})
      .finally(() => (boardKnown = true));
    onDragDrop((e) => {
      if (e.kind === 'drop') {
        hovering = false;
        void add(e.paths);
      } else {
        hovering = e.kind === 'hover';
      }
    })
      .then((unlisten) => (gone ? unlisten() : (stop = unlisten)))
      .catch(() => {});
    return () => {
      gone = true;
      stop?.();
    };
  });

  /** Reads the list again after a picture failed to load, to show why. */
  let rechecking = false;
  function pictureFailed() {
    if (rechecking) return;
    rechecking = true;
    queueMicrotask(() => {
      listPhotos()
        .then((list) => (photos = list))
        .catch(() => {})
        .finally(() => (rechecking = false));
    });
  }

  async function add(paths: string[]) {
    if (adding || paths.length === 0) return;
    adding = true;
    error = null;
    try {
      const result = await addPaths(paths);
      skipped = result.skipped;
      photos = await listPhotos();
    } catch (e) {
      error = (e as Partial<UserError> | null)?.message || copy.addPhotos.addFailed;
    } finally {
      adding = false;
    }
  }

  async function choose() {
    await add(await choosePhotos().catch(() => []));
  }

  async function chooseDir() {
    const folder = await chooseFolder().catch(() => null);
    if (folder !== null) await add([folder]);
  }

  async function remove(photo: PhotoInfo) {
    if (adding) return;
    adding = true;
    try {
      await removePhoto(photo.id);
      photos = photos.filter((p) => p.id !== photo.id);
    } catch (e) {
      error = (e as Partial<UserError> | null)?.message || copy.addPhotos.removeFailed;
    } finally {
      adding = false;
    }
  }

  /**
   * With no group yet, the Finding watermarks screen runs the search. With groups, the search
   * for the new photos runs in the background and the board shows its strip at once.
   */
  function find() {
    if (!groupsExist) {
      wizard.go('finding');
      return;
    }
    // A search that is refused (one already runs) leaves the board as it is.
    startFinding().catch(() => {});
    wizard.go('board');
  }
</script>

<section class="add">
  <h1>{copy.addPhotos.heading}</h1>
  <p class="intro">{copy.addPhotos.intro}</p>

  <div class="drop" class:hovering role="group" aria-label={copy.addPhotos.drop}>
    <p class="hint">{hovering ? copy.addPhotos.dropActive : copy.addPhotos.drop}</p>
    <div class="choosers">
      <button type="button" onclick={choose} disabled={adding}>{copy.addPhotos.choosePhotos}</button>
      <button type="button" onclick={chooseDir} disabled={adding}>{copy.addPhotos.chooseFolder}</button>
    </div>
  </div>

  {#if error !== null}
    <p class="error" role="alert">{error}</p>
  {/if}

  {#if skipped.length > 0}
    <div class="skipped" role="status">
      <p>{copy.addPhotos.skipped(skipped.length)}</p>
      <ul>
        {#each skipped as s}
          <li>{copy.addPhotos.skippedItem(s.name, s.reason)}</li>
        {/each}
      </ul>
    </div>
  {/if}

  {#if photos.length > 0}
    <p class="count">{copy.addPhotos.count(photos.length)}</p>
    {#if meter.length > 0}
      <ul class="sizes">
        {#each meter as line (`${line.width}x${line.height}`)}
          {@const label = copy.addPhotos.sizeLabel(line.width, line.height, line.count)}
          {@const verdict = copy.addPhotos.verdict[line.verdict]}
          <li data-verdict={line.verdict}>
            <span class="label">{label}</span>
            <div
              class="meter"
              role="meter"
              aria-label={label}
              aria-valuemin={0}
              aria-valuemax={1}
              aria-valuenow={line.fraction}
            >
              <div class="fill" style:width={`${Math.round(line.fraction * 100)}%`}></div>
            </div>
            <span class="verdict">{typeof verdict === 'function' ? verdict(line.more) : verdict}</span>
          </li>
        {/each}
      </ul>
      <p class="note">{copy.addPhotos.sizeNote}</p>
    {/if}
    <ul class="grid">
      {#each photos as photo (photo.id)}
        <li>
          {#if photo.problem}
            <div class="problem" role="img" aria-label={photo.name}>
              <span class="name">{photo.name}</span>
              <span>{copy.photoProblem[photo.problem]}</span>
            </div>
          {:else}
            <img src={imageUrl('thumb', photo.id)} alt={photo.name} loading="lazy" onerror={pictureFailed} />
          {/if}
          <button
            type="button"
            class="remove"
            aria-label={copy.addPhotos.remove(photo.name)}
            disabled={adding}
            onclick={() => remove(photo)}
          >
            ×
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  <footer>
    {#if groupsExist}
      <button type="button" onclick={() => wizard.go('board')}>{copy.addPhotos.backToGroups}</button>
    {/if}
    <button type="button" class="primary" disabled={photos.length === 0 || adding || !boardKnown} onclick={find}>
      {copy.addPhotos.findWatermarks}
    </button>
  </footer>
</section>

<style>
  .add {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: var(--space-5);
  }
  .drop {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-6) var(--space-4);
    border: 2px dashed var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .drop.hovering {
    border-color: var(--accent);
  }
  h1 {
    margin: 0;
    font-size: var(--text-large);
  }
  .intro,
  .note,
  .hint,
  .count,
  .skipped p {
    margin: 0;
  }
  .note {
    color: var(--text-muted);
  }
  .sizes {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .sizes li {
    display: grid;
    grid-template-columns: minmax(9rem, auto) minmax(6rem, 14rem) 1fr;
    align-items: center;
    gap: var(--space-3);
  }
  .meter {
    height: 8px;
    overflow: hidden;
    border-radius: 4px;
    background: var(--track);
  }
  .fill {
    height: 100%;
    background: var(--accent);
  }
  .verdict {
    color: var(--text-muted);
  }
  .hint {
    font-size: var(--text-large);
  }
  .choosers {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  .skipped ul {
    margin: var(--space-1) 0 0;
    padding-left: var(--space-5);
    color: var(--text-muted);
  }
  .error {
    margin: 0;
    color: var(--danger);
  }
  .problem {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: var(--space-1);
    box-sizing: border-box;
    width: 100%;
    aspect-ratio: 1;
    padding: var(--space-2);
    overflow: hidden;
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
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(110px, 1fr));
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .grid li {
    position: relative;
  }
  .grid img {
    display: block;
    width: 100%;
    aspect-ratio: 1;
    object-fit: cover;
    border-radius: var(--radius);
    background: var(--track);
  }
  .remove {
    position: absolute;
    top: var(--space-1);
    right: var(--space-1);
    min-width: 28px;
    padding: 0 var(--space-2);
    opacity: 0;
  }
  .grid li:hover .remove,
  .remove:focus-visible {
    opacity: 1;
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--space-2);
  }
  footer > :only-child {
    margin-left: auto;
  }
</style>
