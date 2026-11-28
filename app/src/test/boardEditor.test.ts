import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { BoardState, DeviceStatus, ProgressEvent } from '../lib/types';

vi.mock('../lib/api', () => ({
  boardState: vi.fn(),
  listPhotos: vi.fn(),
  setCurrent: vi.fn(),
  showPhoto: vi.fn(),
  movePhotos: vi.fn(),
  undoMove: vi.fn(),
  setSpot: vi.fn(),
  moveAll: vi.fn(),
  getShape: vi.fn(),
  putShape: vi.fn(),
  editSize: vi.fn(),
  putDraft: vi.fn(),
  preview: vi.fn(),
  lookForMore: vi.fn(),
  cancelJob: vi.fn(),
  appStatus: vi.fn(),
  deviceStatus: vi.fn(),
  deviceFix: vi.fn(),
  imageUrl: vi.fn(),
}));

import * as api from '../lib/api';
import { forgetDrawings } from '../lib/board/drawings.svelte';
import { copy } from '../lib/copy';
import { shift, scaleAbout } from '../lib/editor/affine';
import { SharedDrawing } from '../lib/editor/shared';
import { finding, resetFinding } from '../lib/finding.svelte';
import { tag } from '../lib/tickets';
import type { Spot } from '../lib/types';
import { createWizard } from '../lib/wizard.svelte';
import Board from '../screens/Board.svelte';
import { assertPlainText } from './plainText';
import { bp, group, info, state } from './boardHelpers';

const boardState = vi.mocked(api.boardState);
const showPhoto = vi.mocked(api.showPhoto);
const putShape = vi.mocked(api.putShape);
const getShape = vi.mocked(api.getShape);
const editSize = vi.mocked(api.editSize);
const putDraft = vi.mocked(api.putDraft);
const preview = vi.mocked(api.preview);
const lookForMore = vi.mocked(api.lookForMore);
const cancelJob = vi.mocked(api.cancelJob);
const undoMove = vi.mocked(api.undoMove);

const W = 4;
const H = 3;
const empty = () => new Uint8Array(W * H);
const someArea = () => {
  const a = empty();
  a[5] = 255;
  a[6] = 255;
  return a;
};
const gpu: DeviceStatus = { state: 'gpu', reason: null, details: null, fixes: [] };
const TICKET = 777;

/** Where photo 2 shows the drawing: moved one pixel to the right. */
const SHIFTED = shift(1, 0);
const DOUBLE = scaleAbout(2, 2, 0, 0);
const frame = { width: W, height: H };

/** Group 1 (photos 1 and 2), photos 5 and 6 in no group. */
function basic(over: Partial<BoardState> = {}, spot2: Spot = SHIFTED) {
  return state({
    groups: [group(1, [bp(1), bp(2, { spot: spot2 })], { frame })],
    notGrouped: [5, 6],
    current: 1,
    ...over,
  });
}

/** The view of `drawing` (frame size) on a w x h photo with spot `m`. */
const viewOf = (drawing: Uint8Array, m: Spot, w = W, h = H) =>
  new SharedDrawing({ w: W, h: H, data: drawing.slice() }).viewOn(m, w, h).data;

const redLayer = () => document.querySelector<HTMLCanvasElement>('canvas[data-layer="red"]')!;
const sheet = () => document.querySelector<HTMLElement>('[data-layer="sheet"]')!;

/** What the red layer shows on a w x h photo: 255 where it is red, else 0. */
function redPixels(w = W, h = H): Uint8Array {
  const image = (redLayer().getContext('2d') as unknown as { image: ImageData | null }).image;
  const out = new Uint8Array(w * h);
  if (image) for (let i = 0; i < out.length; i++) out[i] = image.data[i * 4 + 3] !== 0 ? 255 : 0;
  return out;
}

const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;
const thumb = (n: number) => screen.getByRole('button', { name: `p${n}.jpg` });
const pressed = (name: string) => screen.getByRole('button', { name }).getAttribute('aria-pressed');
const settle = () => new Promise((r) => setTimeout(r, 20));

/** Lets the editor show an area: the red layer is visible then. */
const ready = () => waitFor(() => expect(redLayer().style.visibility).toBe('visible'));

/** Space pressed and released where the focus is, as the keyboard does. */
const spaceDown = () => fireEvent.keyDown(document.activeElement ?? window, { key: ' ' });
const spaceUp = () => fireEvent.keyUp(document.activeElement ?? window, { key: ' ' });

/** Paints a short stroke at the top-left of the editor; with the default brush it covers a tiny test photo. */
async function paint() {
  const stage = screen.getByRole('application');
  await fireEvent.pointerDown(stage, { pointerId: 1, button: 0, clientX: 0, clientY: 0, pointerType: 'mouse' });
  await fireEvent.pointerMove(stage, { pointerId: 1, button: 0, clientX: 1, clientY: 1, pointerType: 'mouse' });
  await fireEvent.pointerUp(stage, { pointerId: 1, button: 0, clientX: 1, clientY: 1, pointerType: 'mouse' });
}

async function open(
  opts: {
    shape?: Uint8Array;
    board?: BoardState;
    shown?: { group: number | null; photo: number };
    sizes?: Record<number, [number, number]>;
    /** The thumbnail to wait for (p1.jpg). */
    wait?: string;
  } = {},
) {
  getShape.mockImplementation(async () => (opts.shape ?? someArea()).slice());
  editSize.mockImplementation(async (id) => {
    const s = opts.sizes?.[id];
    return s ? { width: s[0], height: s[1] } : { width: W, height: H };
  });
  boardState.mockResolvedValue(opts.board ?? basic());
  vi.mocked(api.listPhotos).mockResolvedValue([1, 2, 5, 6].map((id) => info(id)));
  const wizard = createWizard();
  wizard.go('board');
  if (opts.shown) wizard.shown = opts.shown;
  const view = render(Board, { wizard });
  await screen.findByRole('button', { name: opts.wait ?? 'p1.jpg' });
  await ready();
  return { wizard, ...view };
}

describe('Board editor', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    forgetDrawings();
    resetFinding();
    finding.running = false;
    vi.mocked(api.imageUrl).mockImplementation((route, id, v) => `puw://${route}/${id}${v === undefined ? '' : `?v=${v}`}`);
    vi.mocked(api.setCurrent).mockResolvedValue();
    showPhoto.mockResolvedValue();
    putShape.mockResolvedValue();
    putDraft.mockResolvedValue();
    cancelJob.mockResolvedValue();
    undoMove.mockResolvedValue(true);
    vi.mocked(api.appStatus).mockResolvedValue({ modelsReady: true, missingBytes: 0, platform: 'windows', version: '0.1.0' });
    vi.mocked(api.deviceStatus).mockResolvedValue(gpu);
  });

  it('editorShowsTheGroupOnTheShownPhoto', async () => {
    // With no photo shown, the group's first photo: the drawing as it is.
    const first = await open();
    expect(redPixels()).toEqual(someArea());
    expect(getShape).toHaveBeenCalledWith(1);
    first.unmount();
    forgetDrawings();
    // A shown photo with a spot: the drawing carried through it.
    const second = await open({ shown: { group: 1, photo: 2 } });
    expect(redPixels()).toEqual(viewOf(someArea(), SHIFTED));
    expect(redPixels()).not.toEqual(someArea());
    // A photo of another size: the drawing at that photo's edit size.
    second.unmount();
    forgetDrawings();
    await open({ board: basic({}, DOUBLE), shown: { group: 1, photo: 2 }, sizes: { 2: [8, 6] } });
    expect(redPixels(8, 6)).toEqual(viewOf(someArea(), DOUBLE, 8, 6));
  });

  it('paintingChangesTheDrawingForEveryPhoto', async () => {
    // Frame 40 x 30; photo 2 shows it twice as big.
    const w = 40;
    const h = 30;
    const f = { width: w, height: h };
    const board = state({
      groups: [group(1, [bp(1), bp(2, { spot: DOUBLE })], { frame: f })],
      notGrouped: [5],
      current: 1,
    });
    getShape.mockImplementation(async () => new Uint8Array(w * h));
    editSize.mockImplementation(async (id) => (id === 2 ? { width: 80, height: 60 } : { width: w, height: h }));
    boardState.mockResolvedValue(board);
    vi.mocked(api.listPhotos).mockResolvedValue([1, 2, 5].map((id) => info(id)));
    const wizard = createWizard();
    wizard.go('board');
    wizard.shown = { group: 1, photo: 2 };
    render(Board, { wizard });
    await ready();
    const before = thumb(1).querySelector('img')!.getAttribute('src');
    // Actual size, so the stroke lands in the middle of the photo.
    await fireEvent.keyDown(window, { key: '1' });
    await paint();
    await waitFor(() => expect(putShape).toHaveBeenCalledTimes(1));
    const [g, sw, sh, sent] = putShape.mock.calls[0];
    expect([g, sw, sh]).toEqual([1, w, h]);
    expect(sent.length).toBe(w * h);
    const view = redPixels(80, 60);
    const bounds = (data: Uint8Array, bw: number, bh: number) => {
      let x0 = bw;
      let y0 = bh;
      let x1 = -1;
      let y1 = -1;
      for (let y = 0; y < bh; y++) {
        for (let x = 0; x < bw; x++) {
          if (data[y * bw + x] === 0) continue;
          x0 = Math.min(x0, x);
          x1 = Math.max(x1, x);
          y0 = Math.min(y0, y);
          y1 = Math.max(y1, y);
        }
      }
      return { x0, y0, x1, y1 };
    };
    const onPhoto = bounds(view, 80, 60);
    const inFrame = bounds(sent, w, h);
    expect(onPhoto.x1).toBeGreaterThan(onPhoto.x0);
    // The stroke in the drawing is the stroke on the photo, halved.
    for (const [a, b] of [
      [inFrame.x0, onPhoto.x0],
      [inFrame.y0, onPhoto.y0],
      [inFrame.x1, onPhoto.x1],
      [inFrame.y1, onPhoto.y1],
    ]) {
      expect(Math.abs(a * 2 - b)).toBeLessThanOrEqual(2);
    }
    // The pictures of the board load again: the thumbnails and the row's shape.
    await waitFor(() => expect(thumb(1).querySelector('img')!.getAttribute('src')).not.toBe(before));
    expect(thumb(1).querySelector('img')!.getAttribute('src')).toMatch(/^puw:\/\/board\/1\?v=\d+$/);
    expect(document.querySelector('img.shape')!.getAttribute('src')).toMatch(/^puw:\/\/shape\/1\?v=\d+$/);
    // The board is read again after the drawing was kept.
    expect(boardState.mock.calls.length).toBeGreaterThanOrEqual(2);
    // The same drawing shows on the other photo.
    await fireEvent.click(thumb(1));
    await waitFor(() => expect(redPixels(w, h)).toEqual(sent));
  });

  it('bannerSaysOneDrawingForAll', async () => {
    const many = await open();
    expect(screen.getByText(copy.board.banner(1, 2))).toBeTruthy();
    expect(copy.board.banner(1, 2)).toContain('Painting on any of them changes it on every one of them.');
    many.unmount();
    forgetDrawings();
    await open({ board: state({ groups: [group(1, [bp(1)], { frame })], notGrouped: [5], current: 1 }) });
    expect(screen.getByText(copy.board.banner(1, 1))).toBeTruthy();
  });

  it('undoCoversStrokesOnAnyPhoto', async () => {
    await open({ shown: { group: 1, photo: 2 } });
    await paint();
    // Photo 2 shows the drawing one pixel to the right: the stroke fills what it covers.
    const changed = someArea();
    for (let y = 0; y < H; y++) for (let x = 0; x < W - 1; x++) changed[y * W + x] = 255;
    await waitFor(() => expect(putShape).toHaveBeenCalledTimes(1));
    expect(putShape.mock.calls[0][3]).toEqual(changed);
    // On photo 1 the same drawing shows as it is, and undo works from there.
    await fireEvent.click(thumb(1));
    await waitFor(() => expect(redPixels()).toEqual(changed));
    expect(button(copy.editor.undo).disabled).toBe(false);
    await fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    expect(redPixels()).toEqual(someArea());
    expect(button(copy.editor.undo).disabled).toBe(true);
    expect(button(copy.editor.redo).disabled).toBe(false);
    await waitFor(() => expect(putShape).toHaveBeenCalledTimes(2));
    expect(putShape.mock.calls[1][3]).toEqual(someArea());
    await fireEvent.click(button(copy.editor.redo));
    expect(redPixels()).toEqual(changed);
    await waitFor(() => expect(putShape).toHaveBeenCalledTimes(3));
    expect(putShape.mock.calls[2][3]).toEqual(changed);
  });

  it('notGroupedPhotoCannotBePainted', async () => {
    await open();
    await fireEvent.click(thumb(5));
    expect(await screen.findByText(copy.board.notGroupedPhoto)).toBeTruthy();
    await waitFor(() => expect(showPhoto).toHaveBeenCalledWith(5));
    await ready();
    expect(redPixels()).toEqual(empty());
    expect(screen.queryByText(copy.board.banner(1, 2))).toBeNull();
    await paint();
    await settle();
    expect(putShape).not.toHaveBeenCalled();
    expect(button(copy.editor.undo).disabled).toBe(true);
    expect(redPixels()).toEqual(empty());
    expect(screen.queryByRole('button', { name: copy.board.preview })).toBeNull();
  });

  it('emptyGroupShowsItsNote', async () => {
    await open({ board: state({ groups: [group(1, [bp(1)], { frame }), group(2, [], { frame })], notGrouped: [5], current: 1 }) });
    await fireEvent.click(screen.getByLabelText(copy.board.groupLabel(2)));
    await waitFor(() => expect(screen.getAllByText(copy.board.emptyGroup).length).toBeGreaterThanOrEqual(2));
    expect(screen.queryByRole('application')).toBeNull();
  });

  it('openingAPhotoSettlesIt', async () => {
    await open();
    // The photo the editor shows by itself (the row's first) is not settled: nobody opened it.
    await settle();
    expect(showPhoto).not.toHaveBeenCalled();
    await fireEvent.click(thumb(2));
    await waitFor(() => expect(showPhoto).toHaveBeenCalledWith(2));
    expect(showPhoto).toHaveBeenCalledTimes(1);
    // A ctrl-click only selects.
    await fireEvent.click(thumb(1), { ctrlKey: true });
    await settle();
    expect(showPhoto).toHaveBeenCalledTimes(1);
    // A click on the photo already shown opens it too.
    showPhoto.mockClear();
    await fireEvent.click(thumb(1));
    await waitFor(() => expect(showPhoto).toHaveBeenCalledWith(1));
    await fireEvent.click(thumb(1));
    await waitFor(() => expect(showPhoto).toHaveBeenCalledTimes(2));
  });

  it('photosJoiningBeforeTheShownOneKeepTheEditorOnIt', async () => {
    // The board opens on group 1 while it holds only its frame photo 2, a "?".
    const first = basic({ groups: [group(1, [bp(2, { unsure: true })], { frame })], unsure: 1 });
    const { wizard } = await open({ board: first, wait: 'p2.jpg' });
    await waitFor(() => expect(wizard.shown).toEqual({ group: 1, photo: 2 }));
    await fireEvent.keyDown(window, { key: '+' });
    await fireEvent.wheel(screen.getByRole('application'), { deltaX: 10, deltaY: 30 });
    const view = sheet().style.transform;
    const edits = () => vi.mocked(api.imageUrl).mock.calls.filter((c) => c[0] === 'edit').map((c) => c[1]);
    expect(edits()).toEqual([2]);
    // Finding joins photo 1, which comes first in the list, and then photo 6 after it.
    boardState.mockResolvedValue(
      basic({ groups: [group(1, [bp(1), bp(2, { unsure: true })], { frame })], notGrouped: [5, 6], unsure: 1, revision: 2 }),
    );
    finding.revision = 2;
    await waitFor(() => expect(screen.getByText(copy.board.banner(1, 2))).toBeTruthy());
    boardState.mockResolvedValue(
      basic({ groups: [group(1, [bp(1), bp(2, { unsure: true }), bp(6)], { frame })], notGrouped: [5], unsure: 1, revision: 3 }),
    );
    finding.revision = 3;
    await waitFor(() => expect(screen.getByText(copy.board.banner(1, 3))).toBeTruthy());
    await settle();
    // Still photo 2, at the same zoom and pan, and its "?" is still there.
    expect(wizard.shown).toEqual({ group: 1, photo: 2 });
    expect(edits()).toEqual([2]);
    expect(sheet().style.transform).toBe(view);
    expect(showPhoto).not.toHaveBeenCalled();
    expect(thumb(2).querySelector('[data-badge]')!.getAttribute('data-badge')).toBe('unsure');
    // Dragged out of the row, the shown photo stays shown where it went; the next photo is not shown.
    boardState.mockResolvedValue(
      basic({ groups: [group(1, [bp(1), bp(6)], { frame })], notGrouped: [2, 5], revision: 4 }),
    );
    finding.revision = 4;
    expect(await screen.findByText(copy.board.notGroupedPhoto)).toBeTruthy();
    expect(wizard.shown.photo).toBe(2);
    expect(edits()).toEqual([2]);
    expect(showPhoto).not.toHaveBeenCalled();
  });

  it('paintingNeverMovesPhotos', async () => {
    await open({ shown: { group: 1, photo: 2 } });
    await paint();
    await fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await fireEvent.click(button(copy.editor.redo));
    await fireEvent.click(thumb(1));
    await paint();
    await waitFor(() => expect(putShape.mock.calls.length).toBeGreaterThanOrEqual(3));
    expect(vi.mocked(api.movePhotos)).not.toHaveBeenCalled();
    expect(vi.mocked(api.setSpot)).not.toHaveBeenCalled();
    expect(vi.mocked(api.moveAll)).not.toHaveBeenCalled();
  });

  it('previewSendsTheView', async () => {
    preview.mockResolvedValue();
    await open({ shown: { group: 1, photo: 2 } });
    let emit: (e: ProgressEvent) => void = () => {};
    let finish: () => void = () => {};
    preview.mockImplementation((_id, onEvent) => {
      emit = onEvent;
      return new Promise<void>((resolve) => (finish = resolve));
    });
    await fireEvent.click(button(copy.board.preview));
    await waitFor(() => expect(preview).toHaveBeenCalledWith(2, expect.any(Function)));
    expect(putDraft).toHaveBeenCalledWith(2, W, H, viewOf(someArea(), SHIFTED));
    expect(putDraft.mock.invocationCallOrder[0]).toBeLessThan(preview.mock.invocationCallOrder[0]);
    emit({ phase: 'loadingModels', fraction: 0.3, which: 'remover' });
    expect(await screen.findByText(copy.loading.remover)).toBeTruthy();
    emit({ phase: 'preview', fraction: 0.5 });
    expect(await screen.findByText(copy.board.trying)).toBeTruthy();
    finish();
    const back = await screen.findByRole('button', { name: copy.board.backToEditing });
    const images = [...document.querySelectorAll('img')].map((i) => i.getAttribute('src'));
    expect(images).toContain('puw://edit/2');
    expect(images.some((src) => /^puw:\/\/preview\/2\?v=\d+$/.test(src ?? ''))).toBe(true);
    expect(screen.getByRole('slider', { name: copy.beforeAfter.divider })).toBeTruthy();
    await fireEvent.click(back);
    expect(screen.getByRole('button', { name: copy.tools.brush })).toBeTruthy();
    expect(redPixels()).toEqual(viewOf(someArea(), SHIFTED));
  });

  it('previewCanBeStopped', async () => {
    preview.mockImplementation(() => tag(new Promise<void>(() => {}), TICKET));
    await open();
    await fireEvent.click(button(copy.board.preview));
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.stop }));
    expect(cancelJob).toHaveBeenCalledWith(TICKET);
    expect(await screen.findByRole('button', { name: copy.tools.brush })).toBeTruthy();
  });

  it('previewOfAnEmptyDrawingAsksForOne', async () => {
    await open({ shape: empty() });
    await fireEvent.click(button(copy.board.preview));
    expect(await screen.findByText(copy.board.emptyArea)).toBeTruthy();
    expect(preview).not.toHaveBeenCalled();
  });

  it('lookForMoreRunsAndCanStop', async () => {
    let emit: (e: ProgressEvent) => void = () => {};
    let finish: (n: number) => void = () => {};
    let fail: (e: unknown) => void = () => {};
    lookForMore.mockImplementation((_g, onEvent) => {
      emit = onEvent;
      return tag(
        new Promise<number>((ok, no) => {
          finish = ok;
          fail = no;
        }),
        TICKET,
      );
    });
    await open();
    const reads = () => boardState.mock.calls.length;
    const start = () => fireEvent.click(button(copy.board.lookFor(2)));
    // Stop: nothing found yet, no error, the editor is back.
    await start();
    expect(lookForMore).toHaveBeenCalledWith(1, expect.any(Function));
    expect(screen.getByText(copy.board.looking(0, 2))).toBeTruthy();
    emit({ phase: 'matching', done: 1, total: 2 });
    expect(await screen.findByText(copy.board.looking(1, 2))).toBeTruthy();
    const before = reads();
    await fireEvent.click(button(copy.board.stop));
    expect(cancelJob).toHaveBeenCalledWith(TICKET);
    fail({ message: 'stopped', details: '' });
    expect(await screen.findByRole('button', { name: copy.tools.brush })).toBeTruthy();
    expect(screen.queryByText(copy.board.lookFailed)).toBeNull();
    await waitFor(() => expect(reads()).toBeGreaterThan(before));
    // Run to the end: the note says how many were added, and the board is read again.
    await start();
    finish(3);
    expect(await screen.findByText(copy.board.lookFound(3))).toBeTruthy();
    await waitFor(() => expect(reads()).toBeGreaterThan(before + 1));
    // A real failure says so.
    await start();
    fail({ message: '', details: 'x' });
    expect(await screen.findByText(copy.board.lookFailed)).toBeTruthy();
  });

  it('lookForMoreIsOfferedOnlyForAGroupWithADrawing', async () => {
    const none = await open({ board: basic({ groups: [group(1, [bp(1), bp(2)], { frame, hasDrawing: false })] }) });
    expect(screen.queryByRole('button', { name: copy.board.lookFor(2) })).toBeNull();
    none.unmount();
    forgetDrawings();
    await open({ board: basic({ notGrouped: [] }) });
    expect(screen.queryByRole('button', { name: /^Look for this watermark/ })).toBeNull();
  });

  it('previewAndLookForWaitForTheSearch', async () => {
    await open();
    expect(button(copy.board.preview).disabled).toBe(false);
    finding.running = true;
    await waitFor(() => expect(button(copy.board.preview).disabled).toBe(true));
    expect(button(copy.board.lookFor(2)).disabled).toBe(true);
    // The reason stands next to them (the footer says it too).
    expect(document.getElementById('editor-waiting')?.textContent).toBe(copy.finding.waiting);
    expect(button(copy.board.preview).getAttribute('aria-describedby')).toBe('editor-waiting');
    finding.running = false;
    await waitFor(() => expect(button(copy.board.preview).disabled).toBe(false));
    expect(button(copy.board.lookFor(2)).disabled).toBe(false);
    expect(document.getElementById('editor-waiting')).toBeNull();
  });

  it('liveUpdatesKeepTheEditorView', async () => {
    await open({ board: basic({ canUndo: true }) });
    // Zoom in and move the photo.
    await fireEvent.keyDown(window, { key: '+' });
    await fireEvent.wheel(screen.getByRole('application'), { deltaX: 10, deltaY: 30 });
    const view = sheet().style.transform;
    const red = redPixels();
    // An update that changes other photos: 6 joins group 1, 5 stays in no group.
    boardState.mockResolvedValue(
      basic({ groups: [group(1, [bp(1), bp(2, { spot: SHIFTED }), bp(6)], { frame })], notGrouped: [5], canUndo: true, revision: 3 }),
    );
    const reads = boardState.mock.calls.length;
    await fireEvent.click(button(copy.board.undo));
    await waitFor(() => expect(screen.getByText(copy.board.banner(1, 3))).toBeTruthy());
    await settle();
    expect(boardState.mock.calls.length).toBeGreaterThan(reads);
    expect(sheet().style.transform).toBe(view);
    expect(redPixels()).toEqual(red);
    expect(getShape).toHaveBeenCalledTimes(1);
    expect(editSize).toHaveBeenCalledTimes(1);
  });

  it('shownPhotoJoiningAGroupShowsItsDrawing', async () => {
    await open({ board: basic({ canUndo: true }) });
    await fireEvent.click(thumb(5));
    expect(await screen.findByText(copy.board.notGroupedPhoto)).toBeTruthy();
    await waitFor(() => expect(redPixels()).toEqual(empty()));
    await fireEvent.keyDown(window, { key: '+' });
    const scaleOf = () => Number(/scale\(([-\d.]+)\)/.exec(sheet().style.transform)![1]);
    const zoom = scaleOf();
    // Photo 5 joins group 1 in an update, placed one pixel to the right.
    boardState.mockResolvedValue(
      basic({
        groups: [group(1, [bp(1), bp(2, { spot: SHIFTED }), bp(5, { spot: SHIFTED })], { frame })],
        notGrouped: [6],
        canUndo: true,
        revision: 4,
      }),
    );
    await fireEvent.click(button(copy.board.undo));
    expect(await screen.findByText(copy.board.banner(1, 3))).toBeTruthy();
    expect(screen.queryByText(copy.board.notGroupedPhoto)).toBeNull();
    await waitFor(() => expect(redPixels()).toEqual(viewOf(someArea(), SHIFTED)));
    expect(scaleOf()).toBe(zoom);
    expect(getShape).toHaveBeenCalledTimes(1);
    // And it can be painted now.
    await paint();
    await waitFor(() => expect(putShape).toHaveBeenCalledTimes(1));
  });

  it('noBannedWordsRendered', async () => {
    preview.mockResolvedValue();
    let emit: (e: ProgressEvent) => void = () => {};
    lookForMore.mockImplementation((_g, onEvent) => {
      emit = onEvent;
      return tag(new Promise<number>(() => {}), TICKET);
    });
    const { container } = await open();
    assertPlainText(container);
    await fireEvent.click(thumb(5));
    await screen.findByText(copy.board.notGroupedPhoto);
    assertPlainText(container);
    await fireEvent.click(thumb(1));
    await waitFor(() => expect(screen.getByText(copy.board.banner(1, 2))).toBeTruthy());
    await fireEvent.click(button(copy.board.lookFor(2)));
    emit({ phase: 'matching', done: 1, total: 2 });
    await screen.findByText(copy.board.looking(1, 2));
    assertPlainText(container);
    await fireEvent.click(button(copy.board.stop));
  });

  // The editor's own behaviour, now on the board.

  it('toolShortcutsSwitchTool', async () => {
    await open();
    expect(pressed(copy.tools.brush)).toBe('true');
    await fireEvent.keyDown(window, { key: 'e' });
    expect(pressed(copy.tools.eraser)).toBe('true');
    expect(pressed(copy.tools.brush)).toBe('false');
    await fireEvent.keyDown(window, { key: 'R' });
    expect(pressed(copy.tools.rectangle)).toBe('true');
    await fireEvent.keyDown(window, { key: 'b' });
    expect(pressed(copy.tools.brush)).toBe('true');
    await fireEvent.click(screen.getByRole('button', { name: copy.tools.eraser }));
    expect(pressed(copy.tools.eraser)).toBe('true');
    // Size keys move the slider, within 2-200.
    const size = screen.getByRole('slider', { name: copy.editor.size }) as HTMLInputElement;
    expect(size.min).toBe('2');
    expect(size.max).toBe('200');
    const before = Number(size.value);
    await fireEvent.keyDown(window, { key: ']' });
    expect(Number(size.value)).toBeGreaterThan(before);
    await fireEvent.keyDown(window, { key: '[' });
    await fireEvent.keyDown(window, { key: '[' });
    expect(Number(size.value)).toBeLessThan(before);
  });

  it('magnifierToggleWithM', async () => {
    await open();
    expect(pressed(copy.editor.magnifier)).toBe('false');
    expect(screen.queryByRole('button', { name: copy.editor.times(4) })).toBeNull();
    await fireEvent.keyDown(window, { key: 'm' });
    expect(pressed(copy.editor.magnifier)).toBe('true');
    expect(pressed(copy.editor.times(4))).toBe('true');
    await fireEvent.click(screen.getByRole('button', { name: copy.editor.times(8) }));
    expect(pressed(copy.editor.times(8))).toBe('true');
    expect(pressed(copy.editor.times(4))).toBe('false');
    expect(screen.getByRole('button', { name: copy.editor.times(2) })).toBeTruthy();
    await fireEvent.keyDown(window, { key: 'M' });
    expect(pressed(copy.editor.magnifier)).toBe('false');
    // A held key repeats: the toggle happens once per press.
    await fireEvent.keyDown(window, { key: 'm', repeat: true });
    expect(pressed(copy.editor.magnifier)).toBe('false');
  });

  it('holdSpaceHidesRedAndReleaseShowsIt', async () => {
    await open();
    expect(redLayer().style.visibility).toBe('visible');
    await spaceDown();
    expect(redLayer().style.visibility).toBe('hidden');
    await spaceUp();
    expect(redLayer().style.visibility).toBe('visible');
  });

  it('spaceDragPansWithoutPainting', async () => {
    await open();
    const before = sheet().style.transform;
    const stage = screen.getByRole('application');
    await spaceDown();
    await fireEvent.pointerDown(stage, { pointerId: 1, button: 0, clientX: 0, clientY: 0, pointerType: 'mouse' });
    // While dragging the red layer shows again.
    expect(redLayer().style.visibility).toBe('visible');
    await fireEvent.pointerMove(stage, { pointerId: 1, button: 0, clientX: 30, clientY: 20, pointerType: 'mouse' });
    await fireEvent.pointerUp(stage, { pointerId: 1, button: 0, clientX: 30, clientY: 20, pointerType: 'mouse' });
    await spaceUp();
    expect(sheet().style.transform).not.toBe(before);
    expect(button(copy.editor.undo).disabled).toBe(true);
    await settle();
    expect(putShape).not.toHaveBeenCalled();
    expect(redPixels()).toEqual(someArea());
  });

  it('plainWheelMovesThePhotoAndCtrlWheelZooms', async () => {
    await open();
    const stage = screen.getByRole('application');
    const parse = () => /translate\((-?[\d.]+)px, (-?[\d.]+)px\) scale\((-?[\d.]+)\)/.exec(sheet().style.transform)!.slice(1).map(Number);
    const [x0, y0, s0] = parse();
    await fireEvent.wheel(stage, { deltaX: 10, deltaY: 30 });
    const [x1, y1, s1] = parse();
    expect(s1).toBeCloseTo(s0);
    expect(x1).toBeCloseTo(x0 - 10);
    expect(y1).toBeCloseTo(y0 - 30);
    // Shift turns up and down into sideways.
    await fireEvent.wheel(stage, { deltaX: 0, deltaY: 20, shiftKey: true });
    const [x2, y2] = parse();
    expect(x2).toBeCloseTo(x1 - 20);
    expect(y2).toBeCloseTo(y1);
    // Pinch (ctrlKey) and Cmd or Ctrl with the wheel zoom.
    await fireEvent.wheel(stage, { deltaY: -20, ctrlKey: true });
    const [, , s3] = parse();
    expect(s3).toBeGreaterThan(s0);
    await fireEvent.wheel(stage, { deltaY: 20, metaKey: true });
    expect(parse()[2]).toBeLessThan(s3);
  });

  it('safariPinchGesturesZoomOnceAndAreRemoved', async () => {
    const add = vi.spyOn(HTMLElement.prototype, 'addEventListener');
    const remove = vi.spyOn(HTMLElement.prototype, 'removeEventListener');
    const set = await open();
    const types = ['gesturestart', 'gesturechange', 'gestureend'];
    for (const t of types) expect(add.mock.calls.some((c) => c[0] === t)).toBe(true);
    const stage = screen.getByRole('application');
    const scaleOf = () => Number(/scale\(([-\d.]+)\)/.exec(sheet().style.transform)![1]);
    const send = (type: string, scale: number) => {
      const ev = Object.assign(new Event(type, { bubbles: true, cancelable: true }), { scale, clientX: 0, clientY: 0 });
      stage.dispatchEvent(ev);
      return ev;
    };
    const s0 = scaleOf();
    send('gesturestart', 1);
    const ev = send('gesturechange', 2);
    expect(ev.defaultPrevented).toBe(true);
    await waitFor(() => expect(scaleOf()).toBeCloseTo(s0 * 2));
    send('gesturechange', 3);
    await waitFor(() => expect(scaleOf()).toBeCloseTo(s0 * 3));
    // A ctrl wheel event of the same pinch is not applied again.
    await fireEvent.wheel(stage, { deltaY: -20, ctrlKey: true });
    await settle();
    expect(scaleOf()).toBeCloseTo(s0 * 3);
    send('gestureend', 3);
    await fireEvent.wheel(stage, { deltaY: -20, ctrlKey: true });
    await waitFor(() => expect(scaleOf()).toBeGreaterThan(s0 * 3));
    set.unmount();
    for (const t of types) expect(remove.mock.calls.some((c) => c[0] === t)).toBe(true);
    add.mockRestore();
    remove.mockRestore();
  });

  it('handToolDragsThePhotoWithoutPainting', async () => {
    await open();
    await fireEvent.keyDown(window, { key: 'h' });
    expect(pressed(copy.tools.hand)).toBe('true');
    expect(pressed(copy.tools.brush)).toBe('false');
    const before = sheet().style.transform;
    const stage = screen.getByRole('application');
    await fireEvent.pointerDown(stage, { pointerId: 1, button: 0, clientX: 0, clientY: 0, pointerType: 'mouse' });
    await fireEvent.pointerMove(stage, { pointerId: 1, button: 0, clientX: 30, clientY: 20, pointerType: 'mouse' });
    await fireEvent.pointerUp(stage, { pointerId: 1, button: 0, clientX: 30, clientY: 20, pointerType: 'mouse' });
    expect(sheet().style.transform).not.toBe(before);
    expect(button(copy.editor.undo).disabled).toBe(true);
    expect(redPixels()).toEqual(someArea());
    expect(putShape).not.toHaveBeenCalled();
    // The tool button works too.
    await fireEvent.click(button(copy.tools.brush));
    expect(pressed(copy.tools.hand)).toBe('false');
    await fireEvent.click(button(copy.tools.hand));
    expect(pressed(copy.tools.hand)).toBe('true');
  });

  it('noStrokesWhileTheNextPhotoLoads', async () => {
    await open();
    let resolve: (s: { width: number; height: number }) => void = () => {};
    editSize.mockImplementation(() => new Promise((r) => (resolve = r)));
    await fireEvent.click(thumb(2));
    // The first photo's red layer is not shown over the second photo, and painting does nothing.
    await waitFor(() => expect(redLayer().style.visibility).toBe('hidden'));
    await paint();
    await fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await settle();
    expect(putShape).not.toHaveBeenCalled();
    resolve({ width: W, height: H });
    await ready();
    expect(redPixels()).toEqual(viewOf(someArea(), SHIFTED));
    expect(button(copy.editor.undo).disabled).toBe(true);
    expect(putShape).not.toHaveBeenCalled();
  });

  it('spaceStillHidesRedAfterClickingButtons', async () => {
    preview.mockResolvedValue();
    await open();
    await spaceDown();
    expect(redLayer().style.visibility).toBe('hidden');
    await spaceUp();
    expect(redLayer().style.visibility).toBe('visible');
    // The same after Preview and "Back to editing".
    await fireEvent.click(button(copy.board.preview));
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.backToEditing }));
    await spaceDown();
    expect(redLayer().style.visibility).toBe('hidden');
    await spaceUp();
  });

  it('spaceIsReleasedOnWindowBlur', async () => {
    await open();
    await spaceDown();
    expect(redLayer().style.visibility).toBe('hidden');
    await fireEvent.blur(window);
    expect(redLayer().style.visibility).toBe('visible');
  });

  it('spaceDuringAStrokeKeepsRed', async () => {
    await open();
    const stage = screen.getByRole('application');
    await fireEvent.pointerDown(stage, { pointerId: 1, button: 0, clientX: 0, clientY: 0, pointerType: 'mouse' });
    await spaceDown();
    expect(redLayer().style.visibility).toBe('visible');
    await fireEvent.pointerUp(stage, { pointerId: 1, button: 0, clientX: 0, clientY: 0, pointerType: 'mouse' });
    await spaceUp();
    expect(button(copy.editor.undo).disabled).toBe(false);
  });

  it('previewUrlChangesAcrossMounts', async () => {
    preview.mockResolvedValue();
    const urls: string[] = [];
    for (let i = 0; i < 2; i++) {
      const view = await open();
      await fireEvent.click(button(copy.board.preview));
      await screen.findByRole('button', { name: copy.board.backToEditing });
      urls.push(screen.getByAltText(copy.beforeAfter.after).getAttribute('src')!);
      view.unmount();
      forgetDrawings();
    }
    expect(urls[0]).toMatch(/^puw:\/\/preview\/1\?v=\d+$/);
    expect(urls[1]).not.toBe(urls[0]);
  });

  it('handToolIsCalledHand', async () => {
    await open();
    expect(copy.tools.hand).toBe('Hand');
    expect(button(copy.tools.hand).title).toBe('Hand (H)');
    expect(screen.queryByRole('button', { name: 'Move' })).toBeNull();
  });

  it('failedDrawingLoadOffersTryAgain', async () => {
    getShape.mockRejectedValueOnce({ message: '', details: 'gone' });
    getShape.mockResolvedValue(someArea());
    editSize.mockResolvedValue({ width: W, height: H });
    boardState.mockResolvedValue(basic());
    vi.mocked(api.listPhotos).mockResolvedValue([1, 2, 5, 6].map((id) => info(id)));
    const wizard = createWizard();
    wizard.go('board');
    render(Board, { wizard });
    expect(await screen.findByText(copy.board.areaFailed)).toBeTruthy();
    await fireEvent.click(button(copy.board.tryAgain));
    await ready();
    expect(getShape).toHaveBeenCalledTimes(2);
    expect(screen.queryByText(copy.board.areaFailed)).toBeNull();
    expect(redPixels()).toEqual(someArea());
  });

  it('failedPhotoSizeOffersTryAgain', async () => {
    await open();
    editSize.mockRejectedValueOnce({ message: '', details: 'gone' });
    await fireEvent.click(thumb(2));
    expect(await screen.findByText(copy.board.areaFailed)).toBeTruthy();
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.tryAgain }));
    await ready();
    expect(editSize).toHaveBeenLastCalledWith(2);
    expect(screen.queryByText(copy.board.areaFailed)).toBeNull();
  });

  it('shortcutLabelsComeFromCopy', async () => {
    await open();
    const k = copy.editor.keys;
    const title = (name: string) => screen.getByRole('button', { name }).getAttribute('title');
    expect(title(copy.tools.brush)).toBe(copy.editor.withKey(copy.tools.brush, k.brush));
    expect(title(copy.tools.rectangle)).toBe(copy.editor.withKey(copy.tools.rectangle, k.rectangle));
    expect(title(copy.editor.undo)).toBe(copy.editor.withKey(copy.editor.undo, k.undo(false)));
    expect(title(copy.editor.redo)).toBe(copy.editor.withKey(copy.editor.redo, k.redo(false)));
    expect(title(copy.editor.magnifier)).toBe(copy.editor.withKey(copy.editor.magnifier, k.magnifier));
    expect(k.undo(true)).toBe('Cmd+Z');
    expect(k.redo(true)).toBe('Shift+Cmd+Z');
    expect(k.redo(false)).toBe('Ctrl+Y');
  });
});
