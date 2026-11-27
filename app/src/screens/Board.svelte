<script module lang="ts">
  /** The number in each preview's URL; it only grows, so a new preview never reuses a loaded picture's URL. */
  let previews = 0;
</script>

<script lang="ts">
  // "Check the groups": one row per watermark group with its photos, moves by drag and drop or
  // by the keyboard, and live updates while the finding runs in the background.
  import { onMount, tick, untrack } from 'svelte';
  import {
    boardState,
    editSize,
    imageUrl,
    listPhotos,
    lookForMore,
    movePhotos,
    preview,
    putDraft,
    putShape,
    setCurrent,
    showPhoto,
    undoMove,
  } from '../lib/api';
  import { drawingOf, touch } from '../lib/board/drawings.svelte';
  import FindingStrip from '../lib/board/FindingStrip.svelte';
  import MoveMenu from '../lib/board/MoveMenu.svelte';
  import Rows from '../lib/board/Rows.svelte';
  import { DragTracker, targetAt, type DropRow } from '../lib/board/drag';
  import { ARRIVAL_MS, arrivals, Refresher } from '../lib/board/live';
  import { NOTHING_SELECTED, select, type Selection } from '../lib/board/selection';
  import BeforeAfter from '../lib/components/BeforeAfter.svelte';
  import DeviceChip from '../lib/components/DeviceChip.svelte';
  import Waiting from '../lib/components/Waiting.svelte';
  import { invert, type Pt } from '../lib/editor/affine';
  import Editor from '../lib/editor/Editor.svelte';
  import { keepFocus } from '../lib/editor/keys';
  import { isEmpty, type Area, type Rect } from '../lib/editor/paint';
  import type { OuterHistory, SharedDrawing } from '../lib/editor/shared';
  import { copy } from '../lib/copy';
  import { finding } from '../lib/finding.svelte';
  import { stopJob } from '../lib/jobs.svelte';
  import type {
    BoardGroup,
    BoardPhoto,
    BoardState,
    EditSize,
    MoveTo,
    PhotoId,
    PhotoInfo,
    ProgressEvent,
    UserError,
  } from '../lib/types';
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
    show(id, group);
  }

  /** The editor shows photo `id`; the effect below tells the app the person looked at it. */
  function show(id: PhotoId, group: number | null) {
    wizard.shown = { group, photo: id };
  }

  /** A click on a row (not on a photo): the editor shows that row's first photo, unless it already shows one of its photos. */
  function chooseRow(group: number | null) {
    const id = wizard.shown.photo;
    if (id === null || board === null || groupOf(board, id) !== group) wizard.shown = { group, photo: null };
    void makeCurrent(group);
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
        show(ids[0], made);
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

  // The editor: the group's one drawing shown on the selected photo through that photo's spot.
  type Target =
    | { kind: 'photo'; group: BoardGroup; photo: BoardPhoto }
    | { kind: 'notGrouped'; id: PhotoId }
    | { kind: 'empty'; group: BoardGroup }
    | null;
  /** A group's drawing, with the frame size it is kept at. */
  type Shared = { group: number; width: number; height: number; drawing: SharedDrawing };

  function groupOf(b: BoardState, id: PhotoId): number | null | undefined {
    for (const g of b.groups) if (g.photos.some((p) => p.id === id)) return g.number;
    return b.notGrouped.includes(id) ? null : undefined;
  }

  function locate(b: BoardState, id: PhotoId): Target {
    for (const g of b.groups) {
      const photo = g.photos.find((p) => p.id === id);
      if (photo) return { kind: 'photo', group: g, photo };
    }
    return b.notGrouped.includes(id) ? { kind: 'notGrouped', id } : null;
  }

  /** The shown photo wherever it is now, else the first photo of the current row. */
  const target: Target = $derived.by(() => {
    const b = board;
    if (b === null) return null;
    const id = wizard.shown.photo;
    const at = id === null ? null : locate(b, id);
    if (at !== null) return at;
    if (current === null) {
      const first = b.notGrouped[0];
      return first === undefined ? null : { kind: 'notGrouped', id: first };
    }
    const g = b.groups.find((x) => x.number === current);
    if (!g) return null;
    const first = g.photos[0];
    return first ? { kind: 'photo', group: g, photo: first } : { kind: 'empty', group: g };
  });

  const photoKey = $derived(target?.kind === 'photo' ? target.photo.id : target?.kind === 'notGrouped' ? target.id : null);
  /** Changes when the shown photo's own entry changes: its group, its spot or the frame. */
  const entryKey = $derived(
    target?.kind === 'photo'
      ? `${target.group.number}:${target.group.frame.width}x${target.group.frame.height}:${JSON.stringify(target.photo.spot)}`
      : target?.kind === 'notGrouped'
        ? 'notGrouped'
        : '',
  );
  /** Painting is on for a member photo whose spot can be undone. */
  const paintable = $derived(target?.kind === 'photo' && invert(target.photo.spot) !== null);
  const currentGroup = $derived(board?.groups.find((g) => g.number === current) ?? null);

  let editor: Editor | undefined = $state();
  let shared: Shared | null = $state.raw(null);
  /** The editor shows the drawing on the shown photo. */
  let loaded = $state(false);
  let failed: Target = $state.raw(null);
  let hint = $state(false);
  /** edit: painting; previewing and looking: a job runs; preview: before and after. */
  let phase: 'edit' | 'previewing' | 'preview' | 'looking' = $state('edit');
  let sentence: string = $state(copy.checkWatermark.trying);
  let fraction: number | null = $state(null);
  let version = $state(0);
  let chip = $state(0);
  let lookNote: string | null = $state(null);
  let busy = false;
  let running: Promise<unknown> | null = null;
  let jobNumber = 0;
  let lookStopped = false;
  let seq = 0;
  const sizes = new Map<PhotoId, EditSize>();
  /** What was last sent to the editor, so a live update that changes nothing about the shown photo does nothing. */
  let lastPhoto: PhotoId | null = null;
  let lastEntry = '';
  let lastLooked: PhotoId | null = null;

  const blank = (w: number, h: number): Area => ({ w, h, data: new Uint8Array(w * h) });

  async function sizeOf(id: PhotoId): Promise<EditSize> {
    const known = sizes.get(id);
    if (known) return known;
    const size = await editSize(id);
    sizes.set(id, size);
    return size;
  }

  /** Shows the drawing on the shown photo; `keep`: the same photo again, so zoom and pan stay. */
  async function display(t: Target, keep: boolean) {
    if (t === null || t.kind === 'empty') return;
    const mine = ++seq;
    error = null;
    failed = null;
    hint = false;
    if (!keep) {
      loaded = false;
      shared = null;
    }
    try {
      const id = t.kind === 'photo' ? t.photo.id : t.id;
      let drawing: SharedDrawing | null = null;
      if (t.kind === 'photo') drawing = await drawingOf(t.group.number, t.group.frame.width, t.group.frame.height);
      const size = await sizeOf(id);
      if (mine !== seq) return;
      // The editor takes the new photo first, then its area.
      await tick();
      if (mine !== seq || !editor) return;
      const area = t.kind === 'photo' && drawing ? drawing.viewOn(t.photo.spot, size.width, size.height) : blank(size.width, size.height);
      if (keep) editor.showArea(area);
      else editor.setArea(area);
      shared = t.kind === 'photo' && drawing ? { group: t.group.number, width: t.group.frame.width, height: t.group.frame.height, drawing } : null;
      loaded = true;
    } catch {
      if (mine !== seq) return;
      error = copy.checkWatermark.areaFailed;
      failed = t;
    }
  }

  $effect(() => {
    const id = photoKey;
    const entry = entryKey;
    untrack(() => {
      if (id === lastPhoto && entry === lastEntry) return;
      const keep = id !== null && id === lastPhoto;
      lastPhoto = id;
      lastEntry = entry;
      if (id === null) {
        seq++;
        loaded = false;
        shared = null;
        return;
      }
      void display(target, keep);
    });
  });

  // Showing a photo in the editor is looking at it: the app settles its "?".
  $effect(() => {
    const id = photoKey;
    untrack(() => {
      if (id === lastLooked) return;
      lastLooked = id;
      if (id === null) return;
      showPhoto(id).then(
        () => refresher.now(),
        () => (error = copy.board.loadFailed),
      );
    });
  });

  // Strokes, undo and redo are kept in order; each sends the drawing as it is when its turn comes.
  let saving: Promise<void> = Promise.resolve();

  function send(s: Shared) {
    saving = saving.then(async () => {
      try {
        await putShape(s.group, s.width, s.height, s.drawing.area.data.slice());
        touch(s.group);
        refresher.now();
      } catch {
        error = copy.board.shapeFailed;
      }
    });
  }

  /** The drawing changed: it shows again on the photo on screen (zoom and pan kept), and goes to the app. */
  function drawingChanged(s: Shared, sendIt = true) {
    const t = target;
    const view = editor?.getArea();
    if (t?.kind === 'photo' && t.group.number === s.group && view && editor) {
      editor.showArea(s.drawing.viewOn(t.photo.spot, view.w, view.h));
    }
    if (sendIt) send(s);
  }

  function commit(dirty: Rect) {
    const t = target;
    const s = shared;
    const view = editor?.getArea();
    if (t?.kind !== 'photo' || !s || !view || s.group !== t.group.number || !paintable) return;
    drawingChanged(s, s.drawing.carryBack(t.photo.spot, view, dirty));
  }

  /** Undo and redo act on the group's drawing, whichever of its photos is on screen. */
  const outer: OuterHistory = {
    canUndo: () => shared?.drawing.canUndo() ?? false,
    canRedo: () => shared?.drawing.canRedo() ?? false,
    undo: () => {
      const s = shared;
      if (s?.drawing.undo()) drawingChanged(s);
    },
    redo: () => {
      const s = shared;
      if (s?.drawing.redo()) drawingChanged(s);
    },
  };

  function setBusy(on: boolean) {
    if (busy === on) return;
    busy = on;
    wizard.busy = on;
  }

  const editing = $derived(phase === 'edit');
  const previewable = $derived(loaded && target?.kind === 'photo' && editing && !finding.running);
  const canLookFor = $derived(currentGroup !== null && currentGroup.hasDrawing && (board?.notGrouped.length ?? 0) > 0);

  async function runPreview() {
    const id = photoKey;
    const area = loaded ? (editor?.getArea() ?? null) : null;
    if (id === null || !area) return;
    if (isEmpty(area)) {
      hint = true;
      return;
    }
    const mine = ++jobNumber;
    error = null;
    sentence = copy.checkWatermark.trying;
    fraction = null;
    phase = 'previewing';
    setBusy(true);
    const onEvent = (e: ProgressEvent) => {
      if (mine !== jobNumber) return;
      if (e.phase === 'loadingModels') {
        sentence = copy.loading.remover;
        fraction = e.fraction;
      } else if (e.phase === 'preview') {
        sentence = copy.checkWatermark.trying;
        fraction = e.fraction;
      } else if (e.phase === 'fellBackToProcessor') {
        chip++;
      }
    };
    try {
      await putDraft(id, area.w, area.h, area.data);
      // Stopped while the drawing was on its way: the preview never starts.
      if (mine !== jobNumber) return;
      running = preview(id, onEvent);
      await running;
    } catch (e) {
      if (mine !== jobNumber) return;
      setBusy(false);
      phase = 'edit';
      messageFor(null, e, copy.checkWatermark.previewFailed);
      return;
    }
    if (mine !== jobNumber) return;
    setBusy(false);
    version = ++previews;
    chip++;
    phase = 'preview';
  }

  function stopPreview() {
    jobNumber++;
    setBusy(false);
    phase = 'edit';
    // The job reports how it ended; its answer is dropped either way.
    if (running !== null) void stopJob(running);
  }

  async function runLookFor() {
    const g = currentGroup;
    if (g === null) return;
    const mine = ++jobNumber;
    error = null;
    lookNote = null;
    lookStopped = false;
    sentence = copy.board.looking(0, board?.notGrouped.length ?? 0);
    fraction = null;
    phase = 'looking';
    setBusy(true);
    try {
      running = lookForMore(g.number, (e) => {
        if (mine !== jobNumber || e.phase !== 'looking') return;
        sentence = copy.board.looking(e.done, e.total);
        fraction = e.total > 0 ? e.done / e.total : null;
      });
      const found = await running;
      lookNote = copy.board.lookFound(typeof found === 'number' ? found : 0);
    } catch (e) {
      // A stop the person asked for is not an error; the photos found before it stay.
      if (!lookStopped) messageFor(null, e, copy.board.lookFailed);
    } finally {
      if (mine === jobNumber) {
        setBusy(false);
        phase = 'edit';
      }
      refresher.now();
    }
  }

  function stopLooking() {
    lookStopped = true;
    if (running !== null) void stopJob(running);
  }

  onMount(() => () => {
    jobNumber++;
    if (phase === 'previewing' || phase === 'looking') {
      if (running !== null) void stopJob(running);
    }
    setBusy(false);
  });

  const noDrawing = $derived(board?.noDrawing ?? []);
  const unsure = $derived(board?.unsure ?? 0);
  const waiting = $derived(finding.running);
  const nextBlocked = $derived(board === null || awaitingEnd || waiting || unsure > 0 || noDrawing.length > 0);
</script>

<svelte:window onpointermove={pointerMove} onpointerup={pointerUp} onpointercancel={pointerCancel} />

<section class="board">
  <div class="editor" data-region="editor">
    {#if target?.kind === 'photo' || target?.kind === 'empty'}
      <p class="banner">{copy.board.banner(target.group.number, target.group.photos.length)}</p>
    {/if}
    {#if target?.kind === 'empty'}
      <p class="note">{copy.board.emptyGroup}</p>
    {:else if target?.kind === 'notGrouped'}
      <p class="note">{copy.board.notGroupedPhoto}</p>
    {/if}
    {#if photoKey !== null}
      <div class="pane" hidden={!editing}>
        <Editor
          bind:this={editor}
          photoId={photoKey}
          active={editing && loaded}
          onChange={() => (hint = false)}
          {outer}
          onCommit={commit}
          paintable={paintable && loaded}
        />
      </div>
    {/if}
    {#if phase === 'previewing'}
      <Waiting {sentence} {fraction} cancelLabel={copy.board.stop} onCancel={stopPreview} />
    {:else if phase === 'looking'}
      <Waiting {sentence} {fraction} cancelLabel={copy.board.stop} onCancel={stopLooking} />
    {:else if phase === 'preview' && photoKey !== null}
      <div class="result">
        <div class="chip"><DeviceChip refresh={chip} /></div>
        <BeforeAfter before={imageUrl('edit', photoKey)} after={imageUrl('preview', photoKey, version)} />
        <button type="button" onmousedown={keepFocus} onclick={() => (phase = 'edit')}>{copy.checkWatermark.backToEditing}</button>
      </div>
    {/if}
    {#if failed !== null}
      {@const again = failed}
      <button type="button" onclick={() => void display(again, false)}>{copy.checkWatermark.tryAgain}</button>
    {/if}
    {#if hint}
      <p class="error" role="alert">{copy.checkWatermark.emptyArea}</p>
    {/if}
    {#if lookNote !== null && editing}
      <p class="note" role="status">{lookNote}</p>
    {/if}
    {#if editing && (target?.kind === 'photo' || canLookFor)}
      <div class="actions">
        {#if target?.kind === 'photo'}
          <button
            type="button"
            disabled={!previewable}
            aria-describedby={finding.running ? 'editor-waiting' : undefined}
            onmousedown={keepFocus}
            onclick={runPreview}>{copy.board.preview}</button
          >
        {/if}
        {#if canLookFor && board !== null}
          <button
            type="button"
            disabled={finding.running}
            aria-describedby={finding.running ? 'editor-waiting' : undefined}
            onmousedown={keepFocus}
            onclick={runLookFor}>{copy.board.lookFor(board.notGrouped.length)}</button
          >
        {/if}
        {#if finding.running}
          <span class="reason" id="editor-waiting">{copy.finding.waiting}</span>
        {/if}
      </div>
    {/if}
  </div>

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
        onRow={chooseRow}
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
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }
  .editor:empty {
    display: none;
  }
  .banner,
  .note {
    margin: 0;
  }
  .pane {
    height: clamp(260px, 50vh, 520px);
  }
  .pane[hidden] {
    display: none;
  }
  .result {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
  }
  .chip {
    align-self: flex-end;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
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
