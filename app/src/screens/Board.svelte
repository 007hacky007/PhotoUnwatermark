<script lang="ts">
  // "Check the groups": one row per watermark group with its photos, moves by drag and drop or
  // by the keyboard, and live updates while the finding runs in the background.
  import { onMount } from 'svelte';
  import { boardState, listPhotos, movePhotos, setCurrent, showPhoto, undoMove } from '../lib/api';
  import FindingStrip from '../lib/board/FindingStrip.svelte';
  import MoveMenu from '../lib/board/MoveMenu.svelte';
  import Rows from '../lib/board/Rows.svelte';
  import { DragTracker, targetAt, type DropRow } from '../lib/board/drag';
  import { ARRIVAL_MS, arrivals, Refresher } from '../lib/board/live';
  import { NOTHING_SELECTED, select, type Selection } from '../lib/board/selection';
  import type { Pt } from '../lib/editor/affine';
  import { copy } from '../lib/copy';
  import { finding } from '../lib/finding.svelte';
  import type { BoardState, MoveTo, PhotoId, PhotoInfo, UserError } from '../lib/types';
  import type { Wizard } from '../lib/wizard.svelte';

  let { wizard }: { wizard: Wizard } = $props();

  let board = $state.raw<BoardState | null>(null);
  let names: Map<PhotoId, PhotoInfo> = $state.raw(new Map());
  let selection: Selection = $state.raw(NOTHING_SELECTED);
  /** The group whose row is current; null is Not grouped. */
  let current: number | null = $state(null);
  /** The person chose the current row: a refresh keeps it while its group is still there. */
  let chosen = false;
  let loadError: string | null = $state(null);
  let error: string | null = $state(null);
  /** A job refused because finding runs: its reason, next to the button that started it. */
  let refused: { move: string | null; undo: string | null } = $state({ move: null, undo: null });

  let menuOpen = $state(false);
  let trigger: HTMLButtonElement | undefined = $state();
  let rowsBox: HTMLDivElement | undefined = $state();

  const tracker = new DragTracker();
  let dragging = $state(false);
  let over: string | null = $state(null);
  /** The click that ends a drag is not a click on a thumbnail. */
  let suppressClick = false;

  let arrivedGroups: number[] = $state([]);
  let arrivedPhotos: PhotoId[] = $state([]);
  const timers = new Set<ReturnType<typeof setTimeout>>();

  async function load(): Promise<BoardState> {
    try {
      const state = await boardState();
      loadError = null;
      return state;
    } catch (e) {
      loadError = copy.board.loadFailed;
      throw e;
    }
  }

  function onBoard(s: BoardState, id: PhotoId): boolean {
    return s.notGrouped.includes(id) || s.groups.some((g) => g.photos.some((p) => p.id === id));
  }

  /** After finding ends, Next waits for a board loaded after the end (load number `freshFrom` or later). */
  let awaitingEnd = $state(false);
  let freshFrom = 0;
  let wasRunning = false;

  function apply(s: BoardState, seq: number) {
    if (seq >= freshFrom) awaitingEnd = false;
    const found = arrivals(board, s);
    const first = board === null;
    board = s;
    const ids = selection.ids.filter((id) => onBoard(s, id));
    if (ids.length !== selection.ids.length) {
      selection = { ids, anchor: selection.anchor !== null && onBoard(s, selection.anchor) ? selection.anchor : null };
    }
    if (first || !chosen || (current !== null && !s.groups.some((g) => g.number === current))) {
      current = s.current;
      chosen = false;
    }
    if (found.groups.length > 0 || found.photos.length > 0) {
      arrivedGroups = [...arrivedGroups, ...found.groups];
      arrivedPhotos = [...arrivedPhotos, ...found.photos];
      const timer = setTimeout(() => {
        timers.delete(timer);
        arrivedGroups = arrivedGroups.filter((n) => !found.groups.includes(n));
        arrivedPhotos = arrivedPhotos.filter((id) => !found.photos.includes(id));
      }, ARRIVAL_MS);
      timers.add(timer);
    }
  }

  const refresher = new Refresher(load, apply);

  onMount(() => {
    listPhotos().then(
      (list) => (names = new Map(list.map((p) => [p.id, p]))),
      () => {},
    );
    return () => {
      refresher.stop();
      for (const t of timers) clearTimeout(t);
    };
  });

  // Every finding event with a newer revision, and the end of the call, change the board.
  $effect(() => {
    const running = finding.running;
    refresher.want(finding.revision);
    if (wasRunning && !running) {
      awaitingEnd = true;
      freshFrom = refresher.now();
    }
    wasRunning = running;
  });

  function messageFor(slot: 'move' | 'undo' | null, e: unknown, fallback: string) {
    const err = e as Partial<UserError> | null;
    if (err?.findingRuns === true && slot !== null) {
      refused[slot] = err.message || copy.finding.waiting;
    } else {
      error = fallback;
    }
  }

  const order = $derived(board === null ? [] : [...board.groups.flatMap((g) => g.photos.map((p) => p.id)), ...board.notGrouped]);

  // A click on a row or a thumbnail makes its group current; the photo is shown in the editor.
  async function makeCurrent(group: number | null) {
    current = group;
    chosen = true;
    try {
      await setCurrent(group);
    } catch {
      error = copy.board.loadFailed;
    }
  }

  async function thumbClick(id: PhotoId, group: number | null, e: MouseEvent) {
    e.stopPropagation();
    if (suppressClick) return;
    const toggle = e.metaKey || e.ctrlKey;
    const range = e.shiftKey;
    selection = select(selection, id, order, { toggle, range });
    await makeCurrent(group);
    if (toggle || range) return;
    await show(id, group);
  }

  async function show(id: PhotoId, group: number | null) {
    wizard.shown = { group, photo: id };
    try {
      await showPhoto(id);
      refresher.now();
    } catch {
      error = copy.board.loadFailed;
    }
  }

  async function moveTo(ids: PhotoId[], to: MoveTo) {
    error = null;
    refused.move = null;
    try {
      const made = await movePhotos(ids, to);
      if (to === 'newGroup' && made != null) {
        current = made;
        chosen = true;
        await setCurrent(made);
        await show(ids[0], made);
      }
      refresher.now();
    } catch (e) {
      messageFor('move', e, copy.board.moveFailed);
    }
  }

  async function undo() {
    error = null;
    refused.undo = null;
    try {
      await undoMove();
      refresher.now();
    } catch (e) {
      messageFor('undo', e, copy.board.moveFailed);
    }
  }

  function choose(to: MoveTo) {
    menuOpen = false;
    trigger?.focus();
    void moveTo(selection.ids, to);
  }

  function closeMenu() {
    menuOpen = false;
    trigger?.focus();
  }

  // Drags: the tracker and the rows live outside the board state, so an update never ends one.
  const keyOf = (to: MoveTo) => (typeof to === 'object' ? `g:${to.group}` : to);

  function dropRows(): DropRow[] {
    if (!rowsBox) return [];
    return [...rowsBox.querySelectorAll<HTMLElement>('[data-row]')].map((el) => {
      const key = el.dataset.row ?? '';
      const to: MoveTo = key.startsWith('g:') ? { group: Number(key.slice(2)) } : (key as 'notGrouped' | 'newGroup');
      const r = el.getBoundingClientRect();
      return { to, rect: { left: r.left, top: r.top, right: r.right, bottom: r.bottom } };
    });
  }

  const pointOf = (e: PointerEvent | MouseEvent): Pt => [e.clientX ?? 0, e.clientY ?? 0];

  function press(id: PhotoId, e: PointerEvent) {
    if (e.button !== 0 && e.button !== undefined) return;
    tracker.down(id, pointOf(e), selection);
  }

  function pointerMove(e: PointerEvent) {
    if (!tracker.pressed) return;
    const at = pointOf(e);
    dragging = tracker.move(at);
    const to = dragging ? targetAt(dropRows(), at) : null;
    over = to === null ? null : keyOf(to);
  }

  function pointerUp(e: PointerEvent) {
    if (!tracker.pressed) return;
    const ids = tracker.up();
    dragging = false;
    over = null;
    if (ids === null) return;
    suppressClick = true;
    setTimeout(() => (suppressClick = false), 0);
    const to = targetAt(dropRows(), pointOf(e));
    if (to !== null) void moveTo(ids, to);
  }

  function pointerCancel() {
    tracker.up();
    dragging = false;
    over = null;
  }

  const noDrawing = $derived(board?.noDrawing ?? []);
  const unsure = $derived(board?.unsure ?? 0);
  const waiting = $derived(finding.running);
  const nextBlocked = $derived(board === null || awaitingEnd || waiting || unsure > 0 || noDrawing.length > 0);
</script>

<svelte:window onpointermove={pointerMove} onpointerup={pointerUp} onpointercancel={pointerCancel} />

<section class="board">
  <!-- The editor for the current group and photo goes here (Task 11). -->
  <div class="editor" data-region="editor"></div>

  <FindingStrip groups={board?.groups.length ?? 0} notGrouped={board?.notGrouped.length ?? 0} />

  {#if loadError !== null}
    <p class="error" role="alert">{loadError}</p>
  {/if}
  {#if error !== null}
    <p class="error" role="alert">{error}</p>
  {/if}

  <div class="tools">
    <div class="menu-anchor">
      <button
        type="button"
        data-menu-trigger
        bind:this={trigger}
        disabled={selection.ids.length === 0}
        aria-haspopup="menu"
        aria-expanded={menuOpen}
        onclick={() => (menuOpen = !menuOpen)}
      >
        {copy.board.moveTo}
      </button>
      {#if menuOpen && board !== null}
        <MoveMenu groups={board.groups} onChoose={choose} onClose={closeMenu} />
      {/if}
    </div>
    {#if selection.ids.length > 0}
      <span class="selected">{copy.board.selected(selection.ids.length)}</span>
    {/if}
    {#if refused.move !== null}
      <span class="refused" role="status">{refused.move}</span>
    {/if}
    <button type="button" onclick={undo} disabled={!board?.canUndo}>{copy.board.undo}</button>
    {#if refused.undo !== null}
      <span class="refused" role="status">{refused.undo}</span>
    {/if}
  </div>

  <div class="rows-box" bind:this={rowsBox}>
    {#if board !== null}
      <Rows
        {board}
        {names}
        selected={selection.ids}
        {current}
        {arrivedGroups}
        {arrivedPhotos}
        {dragging}
        {over}
        onRow={(g) => void makeCurrent(g)}
        onThumb={(id, g, e) => void thumbClick(id, g, e)}
        onPress={press}
      />
    {/if}
  </div>

  <footer>
    <div class="side">
      <button type="button" onclick={() => wizard.go('add')} disabled={waiting} aria-describedby={waiting ? 'board-waiting' : undefined}>
        {copy.common.back}
      </button>
      <button type="button" onclick={() => wizard.go('add')} disabled={waiting} aria-describedby={waiting ? 'board-waiting' : undefined}>
        {copy.board.addMore}
      </button>
    </div>
    <div class="side">
      {#if waiting}
        <span class="reason" id="board-waiting">{copy.finding.waiting}</span>
      {/if}
      {#if unsure > 0}
        <span class="reason">{copy.board.needLook(unsure)}</span>
      {/if}
      {#if noDrawing.length > 0}
        <span class="reason">{copy.board.needDrawing(noDrawing)}</span>
      {/if}
      <button
        type="button"
        class="primary"
        onclick={() => wizard.go('choose')}
        disabled={nextBlocked}
        aria-describedby={waiting ? 'board-waiting' : undefined}
      >
        {copy.board.next}
      </button>
    </div>
  </footer>
</section>

<style>
  .board {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4);
  }
  .editor:empty {
    display: none;
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }
  .menu-anchor {
    position: relative;
  }
  .selected {
    color: var(--text-muted);
  }
  .refused,
  .reason {
    color: var(--text-muted);
  }
  .error {
    margin: 0;
    color: var(--danger);
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
  }
  .side {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
</style>
