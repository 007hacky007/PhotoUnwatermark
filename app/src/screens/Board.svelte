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
    getSavedShape,
    imageUrl,
    listPhotos,
    lookForMore,
    moveAll,
    movePhotos,
    preview,
    putDraft,
    putShape,
    resetSpot,
    setCurrent,
    setSpot,
    showPhoto,
    undoMove,
  } from '../lib/api';
  import { drawingOf, touch } from '../lib/board/drawings.svelte';
  import CopyFrom from '../lib/board/CopyFrom.svelte';
  import FindingStrip from '../lib/board/FindingStrip.svelte';
  import MoveMenu from '../lib/board/MoveMenu.svelte';
  import Rows from '../lib/board/Rows.svelte';
  import { DragTracker, targetAt, type DropRow } from '../lib/board/drag';
  import { ARRIVAL_MS, arrivals, Refresher } from '../lib/board/live';
  import { NOTHING_SELECTED, select, type Selection } from '../lib/board/selection';
  import BeforeAfter from '../lib/components/BeforeAfter.svelte';
  import DeviceChip from '../lib/components/DeviceChip.svelte';
  import Waiting from '../lib/components/Waiting.svelte';
  import { andThen, IDENTITY_SPOT, invert, scaleAbout, shift, type Pt } from '../lib/editor/affine';
  import Editor from '../lib/editor/Editor.svelte';
  import { keepFocus } from '../lib/editor/keys';
  import MoveBox from '../lib/editor/MoveBox.svelte';
  import { boxFor } from '../lib/editor/moveBox';
  import { isEmpty, type Area, type Rect } from '../lib/editor/paint';
  import { SharedDrawing, type OuterHistory } from '../lib/editor/shared';
  import type { View } from '../lib/editor/view';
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
    SavedInfo,
    Spot,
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

  /**
   * The person opens photo `id` in the editor: it shows, and the app hears that the person looked
   * at it (its "?" is settled). Only this settles a "?"; a photo the editor shows by itself does not.
   */
  function show(id: PhotoId, group: number | null) {
    wizard.shown = { group, photo: id };
    showPhoto(id).then(
      () => refresher.now(),
      () => (error = copy.board.loadFailed),
    );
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
    // Released where the window did not see it (outside the window): the drag ends there.
    if (e.buttons === 0) return pointerCancel();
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
  let phase: 'edit' | 'previewing' | 'preview' | 'looking' | 'reading' = $state('edit');
  let sentence: string = $state(copy.board.trying);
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
      error = copy.board.areaFailed;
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
      // The board has the new spot (or another photo shows): what was held for the move box ends.
      override = null;
      live = null;
      copying = null;
      listOpen = false;
      if (id === null) {
        seq++;
        loaded = false;
        shared = null;
        return;
      }
      void display(target, keep);
    });
  });

  // A photo the editor shows because none was shown (the current row's first) becomes the shown
  // one, so a live update that puts another photo first in the row never switches the editor.
  $effect(() => {
    const id = photoKey;
    const t = target;
    untrack(() => {
      if (id === null || wizard.shown.photo === id) return;
      wizard.shown = { group: t?.kind === 'photo' ? t.group.number : null, photo: id };
    });
  });

  // Strokes, undo and redo are kept in order; each sends the drawing as it is when its turn comes.
  let saving: Promise<void> = Promise.resolve();

  /**
   * Sends the drawing; `back` takes the step just made out of it again when that fails and no
   * later step is waiting (a later step sends the whole drawing, this one with it).
   */
  function send(s: Shared, back: () => boolean) {
    const mine = s.drawing.revision;
    saving = saving.then(async () => {
      try {
        await putShape(s.group, s.width, s.height, s.drawing.area.data.slice());
        touch(s.group);
        refresher.now();
      } catch {
        if (s.drawing.revision === mine && back()) drawingChanged(s, false);
        error = copy.board.shapeFailed;
      }
    });
  }

  /** The drawing changed: it shows again on the photo on screen (zoom and pan kept), and goes to the app. */
  function drawingChanged(s: Shared, sendIt = true, back: () => boolean = () => s.drawing.undo()) {
    const t = target;
    const view = editor?.getArea();
    drawingRev++;
    if (t?.kind === 'photo' && t.group.number === s.group && view && editor) {
      editor.showArea(s.drawing.viewOn(t.photo.spot, view.w, view.h));
    }
    if (sendIt) send(s, back);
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
      if (s?.drawing.undo()) drawingChanged(s, true, () => s.drawing.redo());
    },
    redo: () => {
      const s = shared;
      if (s?.drawing.redo()) drawingChanged(s, true, () => s.drawing.undo());
    },
  };

  function setBusy(on: boolean) {
    if (busy === on) return;
    busy = on;
    wizard.busy = on;
  }

  const editing = $derived(phase === 'edit');
  // Move drawing tools and Copy drawing from.
  type Tool = 'this' | 'all' | null;
  /** A drawing being copied in: where it sits on the photo now (`m`, source pixels to photo edit pixels) and the change of a drag in progress. */
  type Copying = { source: Area; src: SharedDrawing; bounds: Rect; base: Uint8Array; m: Spot; live: Spot | null };
  let tool: Tool = $state(null);
  /** The change of a drag in progress, in the photo's edit pixels. */
  let live: Spot | null = $state.raw(null);
  /** The spot just sent, until the board has it. */
  let override: Spot | null = $state.raw(null);
  let copying: Copying | null = $state.raw(null);
  let listOpen = $state(false);
  /** Grows when the shared drawing changed, so what is derived from it is made again. */
  let drawingRev = $state(0);

  const shownBase = $derived(override ?? (target?.kind === 'photo' ? target.photo.spot : IDENTITY_SPOT));
  const shownSpot = $derived(live === null ? shownBase : andThen(shownBase, live));
  const toolOn = $derived.by(() => {
    const t = target;
    return tool !== null && t?.kind === 'photo' && paintable && loaded && editing && shared?.group === t.group.number;
  });
  const drawnBounds = $derived.by(() => {
    void drawingRev;
    return toolOn && shared ? shared.drawing.bounds() : null;
  });
  const moveBox = $derived(drawnBounds === null ? null : boxFor(drawnBounds, shownSpot));
  const copyBox = $derived.by(() => {
    const c: Copying | null = copying;
    return c === null ? null : boxFor(c.bounds, andThen(c.m, c.live ?? IDENTITY_SPOT));
  });
  const copyable = $derived.by(() => {
    const t = target;
    return t?.kind === 'photo' && board !== null ? board.groups.filter((g) => g.hasDrawing && g.number !== t.group.number) : [];
  });

  const isStill = (d: Spot) =>
    Math.abs(d.a - 1) + Math.abs(d.b) + Math.abs(d.c) + Math.abs(d.d) + Math.abs(d.e - 1) + Math.abs(d.f) < 1e-9;

  /** The shared drawing on the shown photo with spot `m`, zoom and pan kept. */
  function showSpot(m: Spot) {
    const s = shared;
    const view = editor?.getArea();
    if (s && view && editor) editor.showArea(s.drawing.viewOn(m, view.w, view.h));
  }

  function toggleTool(next: 'this' | 'all') {
    tool = tool === next ? null : next;
    if (tool !== null && copying !== null) cancelCopy();
    listOpen = false;
  }

  function toolChange(d: Spot) {
    live = d;
    showSpot(shownSpot);
  }

  async function toolEnd(d: Spot) {
    const t = target;
    live = null;
    if (t?.kind !== 'photo') return;
    const base = override ?? t.photo.spot;
    if (isStill(d)) return showSpot(base);
    const next = andThen(base, d);
    const delta = andThen(next, invert(base) ?? IDENTITY_SPOT);
    override = next;
    showSpot(next);
    error = null;
    try {
      if (tool === 'all') await moveAll(t.group.number, delta);
      else await setSpot(t.group.number, t.photo.id, next);
      touch(t.group.number);
      refresher.now();
    } catch (e) {
      override = null;
      showSpot(t.photo.spot);
      messageFor(null, e, copy.board.moveFailed);
    }
  }

  async function putBack() {
    const t = target;
    if (t?.kind !== 'photo') return;
    error = null;
    try {
      await resetSpot(t.group.number, t.photo.id);
      touch(t.group.number);
      refresher.now();
    } catch (e) {
      messageFor(null, e, copy.board.moveFailed);
    }
  }

  /** Places `source` (a drawing at its own size) on the shown photo, as big as fits and centred. */
  function startCopy(source: Area) {
    const t = target;
    const s = shared;
    const view = editor?.getArea();
    const src = new SharedDrawing(source);
    const bounds = src.bounds();
    if (t?.kind !== 'photo' || !s || !view || bounds === null) {
      error = copy.board.loadFailed;
      return;
    }
    const k = Math.min(view.w / source.w, view.h / source.h);
    const m = andThen(scaleAbout(k, k, 0, 0), shift((view.w - k * source.w) / 2, (view.h - k * source.h) / 2));
    tool = null;
    error = null;
    copying = { source, src, bounds, base: s.drawing.viewOn(t.photo.spot, view.w, view.h).data, m, live: null };
    showCopy();
  }

  /** The red layer: the drawing as it is, with the copy added where it sits now. */
  function showCopy() {
    const c = copying;
    const view = editor?.getArea();
    if (!c || !view || !editor) return;
    const extra = c.src.viewOn(andThen(c.m, c.live ?? IDENTITY_SPOT), view.w, view.h).data;
    const data = c.base.slice();
    for (let i = 0; i < data.length; i++) if (extra[i] !== 0) data[i] = 255;
    editor.showArea({ w: view.w, h: view.h, data });
  }

  function copyChange(d: Spot) {
    if (copying === null) return;
    copying = { ...copying, live: d };
    showCopy();
  }

  function copyEnd(d: Spot) {
    if (copying === null) return;
    copying = { ...copying, m: isStill(d) ? copying.m : andThen(copying.m, d), live: null };
    showCopy();
  }

  function cancelCopy() {
    copying = null;
    if (target?.kind === 'photo') showSpot(target.photo.spot);
  }

  function addCopy() {
    const c = copying;
    const t = target;
    const s = shared;
    const inv = t?.kind === 'photo' ? invert(t.photo.spot) : null;
    if (!c || t?.kind !== 'photo' || !s || !inv) return;
    copying = null;
    if (s.drawing.paste(c.source, andThen(c.m, inv))) drawingChanged(s);
    else showSpot(t.photo.spot);
  }

  function normalized(bytes: Uint8Array): Uint8Array {
    for (let i = 0; i < bytes.length; i++) if (bytes[i] !== 0) bytes[i] = 255;
    return bytes;
  }

  async function copyFromGroup(g: BoardGroup) {
    listOpen = false;
    try {
      const d = await drawingOf(g.number, g.frame.width, g.frame.height);
      startCopy(d.area);
    } catch {
      error = copy.board.loadFailed;
    }
  }

  async function copyFromSaved(info: SavedInfo) {
    listOpen = false;
    const mine = ++jobNumber;
    error = null;
    phase = 'reading';
    setBusy(true);
    try {
      const read = getSavedShape(info.id);
      running = read;
      const bytes = await read;
      if (mine !== jobNumber) return;
      if (bytes.length !== info.width * info.height) throw new Error('wrong size');
      phase = 'edit';
      setBusy(false);
      await tick();
      startCopy({ w: info.width, h: info.height, data: normalized(bytes) });
    } catch (e) {
      if (mine !== jobNumber) return;
      setBusy(false);
      phase = 'edit';
      messageFor(null, e, copy.board.loadFailed);
    }
  }

  const previewable = $derived(loaded && target?.kind === 'photo' && editing && !finding.running && copying === null);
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
    sentence = copy.board.trying;
    fraction = null;
    phase = 'previewing';
    setBusy(true);
    const onEvent = (e: ProgressEvent) => {
      if (mine !== jobNumber) return;
      if (e.phase === 'loadingModels') {
        sentence = copy.loading.remover;
        fraction = e.fraction;
      } else if (e.phase === 'preview') {
        sentence = copy.board.trying;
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
      messageFor(null, e, copy.board.previewFailed);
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
        if (mine !== jobNumber || e.phase !== 'matching') return;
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
    if (phase === 'previewing' || phase === 'looking' || phase === 'reading') {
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

{#snippet overlayBox(v: View)}
  {#if copyBox !== null}
    <MoveBox box={copyBox} view={v} onChange={copyChange} onEnd={copyEnd} />
  {:else if moveBox !== null}
    <MoveBox box={moveBox} view={v} onChange={toolChange} onEnd={(d) => void toolEnd(d)} />
  {/if}
{/snippet}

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
          overlay={copyBox !== null || toolOn ? overlayBox : undefined}
        />
      </div>
    {/if}
    {#if phase === 'reading'}
      <Waiting sentence={copy.board.readingSaved} fraction={null} cancelLabel={copy.board.stop} onCancel={stopPreview} />
    {:else if phase === 'previewing'}
      <Waiting {sentence} {fraction} cancelLabel={copy.board.stop} onCancel={stopPreview} />
    {:else if phase === 'looking'}
      <Waiting {sentence} {fraction} cancelLabel={copy.board.stop} onCancel={stopLooking} />
    {:else if phase === 'preview' && photoKey !== null}
      <div class="result">
        <div class="chip"><DeviceChip refresh={chip} /></div>
        <BeforeAfter before={imageUrl('edit', photoKey)} after={imageUrl('preview', photoKey, version)} />
        <button type="button" onmousedown={keepFocus} onclick={() => (phase = 'edit')}>{copy.board.backToEditing}</button>
      </div>
    {/if}
    {#if failed !== null}
      {@const again = failed}
      <button type="button" onclick={() => void display(again, false)}>{copy.board.tryAgain}</button>
    {/if}
    {#if hint}
      <p class="error" role="alert">{copy.board.emptyArea}</p>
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
    {#if editing && target?.kind === 'photo' && target.group.hasDrawing}
      <div class="actions">
        {#if copying === null}
          <button
            type="button"
            aria-pressed={tool === 'this'}
            disabled={!paintable || !loaded}
            onmousedown={keepFocus}
            onclick={() => toggleTool('this')}>{copy.board.moveThis}</button
          >
          <button
            type="button"
            aria-pressed={tool === 'all'}
            disabled={!paintable || !loaded}
            onmousedown={keepFocus}
            onclick={() => toggleTool('all')}>{copy.board.moveAll}</button
          >
        {/if}
        {#if target.photo.moved}
          <button type="button" onmousedown={keepFocus} onclick={putBack}>{copy.board.putBack}</button>
        {/if}
      </div>
    {/if}
    {#if editing && target?.kind === 'photo'}
      <div class="actions">
        {#if copying !== null}
          <button type="button" onmousedown={keepFocus} onclick={addCopy}>{copy.board.copyAdd}</button>
          <button type="button" onmousedown={keepFocus} onclick={cancelCopy}>{copy.board.copyCancel}</button>
        {:else}
          <button
            type="button"
            aria-expanded={listOpen}
            disabled={!paintable || !loaded}
            onmousedown={keepFocus}
            onclick={() => (listOpen = !listOpen)}>{copy.board.copyFrom}</button
          >
        {/if}
      </div>
      {#if listOpen && copying === null}
        <CopyFrom groups={copyable} onGroup={(g) => void copyFromGroup(g)} onSaved={(i) => void copyFromSaved(i)} />
      {/if}
    {/if}
    {#if toolOn || copying !== null}
      <p class="note">{copy.board.boxHint}</p>
    {/if}
  </div>

  <FindingStrip
    groups={board?.groups.filter((g) => g.photos.length > 0).length ?? 0}
    notGrouped={board?.notGrouped.length ?? 0}
  />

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
