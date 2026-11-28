import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { BoardState, DeviceStatus, SavedInfo, Spot } from '../lib/types';

vi.mock('../lib/api', () => ({
  boardState: vi.fn(),
  listPhotos: vi.fn(),
  setCurrent: vi.fn(),
  showPhoto: vi.fn(),
  movePhotos: vi.fn(),
  undoMove: vi.fn(),
  setSpot: vi.fn(),
  moveAll: vi.fn(),
  resetSpot: vi.fn(),
  getShape: vi.fn(),
  getSavedShape: vi.fn(),
  listSaved: vi.fn(),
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
import { scaleAbout } from '../lib/editor/affine';
import { boxFor, turnHandle } from '../lib/editor/moveBox';
import { finding, resetFinding } from '../lib/finding.svelte';
import { createWizard } from '../lib/wizard.svelte';
import Board from '../screens/Board.svelte';
import { assertPlainText } from './plainText';
import { bp, group, info, state } from './boardHelpers';

const boardState = vi.mocked(api.boardState);
const putShape = vi.mocked(api.putShape);
const getShape = vi.mocked(api.getShape);
const getSavedShape = vi.mocked(api.getSavedShape);
const listSaved = vi.mocked(api.listSaved);
const editSize = vi.mocked(api.editSize);
const setSpot = vi.mocked(api.setSpot);
const moveAll = vi.mocked(api.moveAll);
const resetSpot = vi.mocked(api.resetSpot);

const W = 200;
const H = 150;
const frame = { width: W, height: H };
/** The drawing: a block from (20, 20) to (180, 130). */
const BLOCK = { x: 20, y: 20, w: 160, h: 110 };
const block = (w = W, h = H) => {
  const a = new Uint8Array(w * h);
  for (let y = BLOCK.y; y < BLOCK.y + BLOCK.h; y++) for (let x = BLOCK.x; x < BLOCK.x + BLOCK.w; x++) a[y * w + x] = 255;
  return a;
};
const gpu: DeviceStatus = { state: 'gpu', reason: null, details: null, fixes: [] };
const saved: SavedInfo = { id: 's1', name: 'Logo', created: '2026-11-01T00:00:00Z', width: 100, height: 50 };
const DOUBLE = scaleAbout(2, 2, 0, 0);

function boardOf(spot2: Spot, over: Partial<BoardState> = {}, moved = false) {
  return state({
    groups: [
      group(1, [bp(1), bp(2, { spot: spot2, moved })], { frame }),
      group(2, [bp(3)], { frame: { width: 100, height: 50 } }),
      group(3, [bp(4)], { frame, hasDrawing: false }),
    ],
    notGrouped: [5],
    current: 1,
    ...over,
  });
}

const redLayer = () => document.querySelector<HTMLCanvasElement>('canvas[data-layer="red"]')!;
const sheet = () => document.querySelector<HTMLElement>('[data-layer="sheet"]')!;

function redPixels(w = W, h = H): Uint8Array {
  const image = (redLayer().getContext('2d') as unknown as { image: ImageData | null }).image;
  const out = new Uint8Array(w * h);
  if (image) for (let i = 0; i < out.length; i++) out[i] = image.data[i * 4 + 3] !== 0 ? 255 : 0;
  return out;
}

const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;
const thumb = (n: number) => screen.getByRole('button', { name: `p${n}.jpg` });
const settle = () => new Promise((r) => setTimeout(r, 20));
const ready = () => waitFor(() => expect(redLayer().style.visibility).toBe('visible'));

async function open(
  opts: { board?: BoardState; shown?: number; sizes?: Record<number, [number, number]>; drawing?: Uint8Array; others?: Uint8Array } = {},
) {
  getShape.mockImplementation(async (g) => (g === 1 ? (opts.drawing ?? block()) : (opts.others ?? new Uint8Array(100 * 50).fill(255))).slice());
  editSize.mockImplementation(async (id) => {
    const s = opts.sizes?.[id];
    return s ? { width: s[0], height: s[1] } : { width: W, height: H };
  });
  boardState.mockResolvedValue(opts.board ?? boardOf({ a: 1, b: 0, c: 0, d: 0, e: 1, f: 0 }));
  vi.mocked(api.listPhotos).mockResolvedValue([1, 2, 3, 4, 5].map((id) => info(id)));
  const wizard = createWizard();
  wizard.go('board');
  if (opts.shown !== undefined) wizard.shown = { group: 1, photo: opts.shown };
  const view = render(Board, { wizard });
  await screen.findByRole('button', { name: 'p1.jpg' });
  await ready();
  return { wizard, ...view };
}

/** The view the editor shows now. */
function viewNow() {
  const m = /translate\(([-\d.e]+)px, ([-\d.e]+)px\) scale\(([-\d.e]+)\)/.exec(sheet().style.transform)!;
  return { x: Number(m[1]), y: Number(m[2]), scale: Number(m[3]) };
}

/** Actual size, and the move box ready for pointers. */
async function box() {
  await fireEvent.keyDown(window, { key: '1' });
  await waitFor(() => expect(viewNow().scale).toBe(1));
  const svg = screen.getByTestId('move-box');
  svg.getBoundingClientRect = () => new DOMRect(0, 0, 1000, 1000);
  return svg;
}

/** Drags from photo point `from` by (dx, dy) screen pixels (zoom 100 %). */
async function dragBox(svg: Element, from: [number, number], dx: number, dy: number, shiftKey = false) {
  const v = viewNow();
  const at = (px: number, py: number) => ({
    pointerId: 5,
    button: 0,
    clientX: v.x + px * v.scale,
    clientY: v.y + py * v.scale,
    pointerType: 'mouse',
    shiftKey,
  });
  await fireEvent.pointerDown(svg, at(from[0], from[1]));
  await fireEvent.pointerMove(svg, at(from[0] + dx / 2, from[1] + dy / 2));
  await fireEvent.pointerMove(svg, at(from[0] + dx, from[1] + dy));
  await fireEvent.pointerUp(svg, at(from[0] + dx, from[1] + dy));
}

/** A short stroke near the top-left of the photo. */
async function paint() {
  const stage = screen.getByRole('application');
  const v = viewNow();
  const at = (px: number) => ({ pointerId: 1, button: 0, clientX: v.x + px * v.scale, clientY: v.y + px * v.scale, pointerType: 'mouse' });
  await fireEvent.pointerDown(stage, at(5));
  await fireEvent.pointerMove(stage, at(8));
  await fireEvent.pointerUp(stage, at(8));
}

const middle: [number, number] = [100, 75];
const bounds = (data: Uint8Array, w: number, h: number) => {
  let x0 = w;
  let y0 = h;
  let x1 = -1;
  let y1 = -1;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (data[y * w + x] === 0) continue;
      x0 = Math.min(x0, x);
      x1 = Math.max(x1, x);
      y0 = Math.min(y0, y);
      y1 = Math.max(y1, y);
    }
  }
  return { w: x1 - x0 + 1, h: y1 - y0 + 1 };
};

describe('Board move tools and copy', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    forgetDrawings();
    resetFinding();
    finding.running = false;
    vi.mocked(api.imageUrl).mockImplementation((route, id, v) => `puw://${route}/${id}${v === undefined ? '' : `?v=${v}`}`);
    vi.mocked(api.setCurrent).mockResolvedValue();
    vi.mocked(api.showPhoto).mockResolvedValue();
    putShape.mockResolvedValue();
    setSpot.mockResolvedValue();
    moveAll.mockResolvedValue();
    resetSpot.mockResolvedValue();
    listSaved.mockResolvedValue([saved]);
    getSavedShape.mockImplementation(async () => new Uint8Array(100 * 50).fill(255));
    vi.mocked(api.cancelJob).mockResolvedValue();
    vi.mocked(api.appStatus).mockResolvedValue({ modelsReady: true, missingBytes: 0, platform: 'windows', version: '0.1.0' });
    vi.mocked(api.deviceStatus).mockResolvedValue(gpu);
  });

  it('moveOnThisPhotoSetsItsSpot', async () => {
    await open();
    expect(button(copy.board.moveThis).getAttribute('aria-pressed')).toBe('false');
    await fireEvent.click(button(copy.board.moveThis));
    expect(button(copy.board.moveThis).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByText(copy.board.boxHint)).toBeTruthy();
    const before = boardState.mock.calls.length;
    await dragBox(await box(), middle, 10, 0);
    await waitFor(() => expect(setSpot).toHaveBeenCalledTimes(1));
    const [g, id, spot] = setSpot.mock.calls[0];
    expect([g, id]).toEqual([1, 1]);
    expect(spot.c).toBeCloseTo(10);
    expect(spot.f).toBeCloseTo(0);
    expect(spot.a).toBeCloseTo(1);
    expect(moveAll).not.toHaveBeenCalled();
    await waitFor(() => expect(boardState.mock.calls.length).toBeGreaterThan(before));
    // Off again: the box goes.
    await fireEvent.click(button(copy.board.moveThis));
    expect(screen.queryByTestId('move-box')).toBeNull();
    expect(screen.queryByText(copy.board.boxHint)).toBeNull();
  });

  it('moveOnAllPhotosSendsTheChangeInDrawingTerms', async () => {
    await open({ board: boardOf(DOUBLE), shown: 2, sizes: { 2: [400, 300] } });
    await fireEvent.click(button(copy.board.moveAll));
    await dragBox(await box(), [200, 150], 10, 0);
    await waitFor(() => expect(moveAll).toHaveBeenCalledTimes(1));
    const [g, delta] = moveAll.mock.calls[0];
    expect(g).toBe(1);
    expect(delta.c).toBeCloseTo(5);
    expect(delta.f).toBeCloseTo(0);
    expect(delta.a).toBeCloseTo(1);
    expect(delta.e).toBeCloseTo(1);
    expect(setSpot).not.toHaveBeenCalled();
  });

  it('turnHandleTurns', async () => {
    await open();
    await fireEvent.click(button(copy.board.moveThis));
    const svg = await box();
    const spot = { a: 1, b: 0, c: 0, d: 0, e: 1, f: 0 };
    const t = turnHandle(boxFor(BLOCK, spot), 10);
    await dragBox(svg, t, 120, 60);
    await waitFor(() => expect(setSpot).toHaveBeenCalledTimes(1));
    expect(Math.abs(setSpot.mock.calls[0][2].b)).toBeGreaterThan(0.01);
  });

  it('putBackResetsTheSpot', async () => {
    await open({ board: boardOf(DOUBLE, {}, true), shown: 2, sizes: { 2: [400, 300] } });
    await fireEvent.click(button(copy.board.putBack));
    await waitFor(() => expect(resetSpot).toHaveBeenCalledWith(1, 2));
    // A photo that was not moved has no such button.
    await fireEvent.click(thumb(1));
    await waitFor(() => expect(screen.queryByRole('button', { name: copy.board.putBack })).toBeNull());
  });

  it('paintingIsOffWhileMoving', async () => {
    await open();
    await fireEvent.click(button(copy.board.moveThis));
    await screen.findByText(copy.board.boxHint);
    await paint();
    await settle();
    expect(putShape).not.toHaveBeenCalled();
    // Off: painting works again.
    await fireEvent.click(button(copy.board.moveThis));
    await paint();
    await waitFor(() => expect(putShape).toHaveBeenCalledTimes(1));
  });

  it('copyFromListsGroupsWithADrawingAndSavedWatermarks', async () => {
    await open();
    await fireEvent.click(button(copy.board.copyFrom));
    const list = await screen.findByTestId('copy-from');
    const names = await waitFor(() => {
      const found = within(list)
        .getAllByRole('button')
        .map((b) => b.textContent?.trim());
      expect(found).toContain(copy.board.copySaved('Logo'));
      return found;
    });
    // Not the current group, not a group without a drawing.
    expect(names).toEqual([copy.board.groupLabel(2), copy.board.copySaved('Logo')]);
    const imgs = [...list.querySelectorAll('img')].map((i) => i.getAttribute('src'));
    expect(imgs[0]).toMatch(/^puw:\/\/shape\/2/);
    expect(imgs[1]).toBe('puw://saved/s1');
  });

  it('copyFromAddsAUnion', async () => {
    const mine = new Uint8Array(W * H);
    for (let y = 100; y < 140; y++) for (let x = 150; x < 190; x++) mine[y * W + x] = 255;
    await open({ drawing: mine, others: new Uint8Array(100 * 50).fill(255) });
    await fireEvent.click(button(copy.board.copyFrom));
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.groupLabel(2) }));
    await screen.findByRole('button', { name: copy.board.copyAdd });
    expect(screen.getByText(copy.board.boxHint)).toBeTruthy();
    // The red layer shows the copy with the drawing: centred, twice as big.
    const view = redPixels();
    expect(view[75 * W + 100]).toBe(255);
    expect(view[110 * W + 160]).toBe(255);
    await fireEvent.click(button(copy.board.copyAdd));
    await waitFor(() => expect(putShape).toHaveBeenCalledTimes(1));
    const [g, w, h, sent] = putShape.mock.calls[0];
    expect([g, w, h]).toEqual([1, W, H]);
    // Placed as big as fits: 200 x 100, centred (y from 25).
    const want = mine.slice();
    for (let y = 25; y < 125; y++) for (let x = 0; x < W; x++) want[y * W + x] = 255;
    expect(sent).toEqual(want);
    expect(screen.queryByTestId('move-box')).toBeNull();
  });

  it('copyFromCancelChangesNothing', async () => {
    await open();
    const before = redPixels();
    await fireEvent.click(button(copy.board.copyFrom));
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.groupLabel(2) }));
    await screen.findByRole('button', { name: copy.board.copyCancel });
    expect(redPixels()).not.toEqual(before);
    await fireEvent.click(button(copy.board.copyCancel));
    expect(redPixels()).toEqual(before);
    expect(screen.queryByTestId('move-box')).toBeNull();
    await settle();
    expect(putShape).not.toHaveBeenCalled();
  });

  it('copyKeepsProportionsUnlessShift', async () => {
    const run = async (shiftKey: boolean) => {
      putShape.mockClear();
      const r = await open({ drawing: new Uint8Array(W * H) });
      await fireEvent.click(button(copy.board.copyFrom));
      await fireEvent.click(await screen.findByRole('button', { name: copy.board.groupLabel(2) }));
      const svg = await box();
      // The copy sits at (0, 25) to (200, 125); its top-left corner moves 20 right, 25 down.
      await dragBox(svg, [0, 25], 20, 25, shiftKey);
      await fireEvent.click(button(copy.board.copyAdd));
      await waitFor(() => expect(putShape).toHaveBeenCalledTimes(1));
      const size = bounds(putShape.mock.calls[0][3], W, H);
      r.unmount();
      forgetDrawings();
      return size;
    };
    const kept = await run(false);
    expect(kept.w / kept.h).toBeCloseTo(2, 1);
    expect(kept.w).toBeLessThan(200);
    const stretched = await run(true);
    expect(stretched.w / stretched.h).toBeGreaterThan(2.2);
    expect(stretched.h).toBeLessThan(80);
  });

  it('copyIsACopy', async () => {
    await open();
    await fireEvent.click(button(copy.board.copyFrom));
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.groupLabel(2) }));
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.copyAdd }));
    await waitFor(() => expect(putShape).toHaveBeenCalled());
    await settle();
    expect(putShape.mock.calls.every((c) => c[0] === 1)).toBe(true);
  });

  it('copyFromSavedWaitsForTheSearch', async () => {
    finding.running = true;
    await open();
    await fireEvent.click(button(copy.board.copyFrom));
    const savedButton = await screen.findByRole('button', { name: copy.board.copySaved('Logo') });
    expect((savedButton as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getAllByText(copy.finding.waiting).length).toBeGreaterThan(0);
    // A group can be copied meanwhile.
    expect((button(copy.board.groupLabel(2)) as HTMLButtonElement).disabled).toBe(false);
    finding.running = false;
    await waitFor(() => expect((button(copy.board.copySaved('Logo')) as HTMLButtonElement).disabled).toBe(false));
    await fireEvent.click(button(copy.board.copySaved('Logo')));
    await screen.findByRole('button', { name: copy.board.copyAdd });
    expect(getSavedShape).toHaveBeenCalledWith('s1');
    expect(getShape).not.toHaveBeenCalledWith(3);
  });

  it('moveToolsWorkWhileFinding', async () => {
    finding.running = true;
    await open();
    await fireEvent.click(button(copy.board.moveThis));
    await dragBox(await box(), middle, 10, 0);
    await waitFor(() => expect(setSpot).toHaveBeenCalledTimes(1));
    await fireEvent.click(button(copy.board.moveAll));
    await dragBox(await box(), middle, 10, 0);
    await waitFor(() => expect(moveAll).toHaveBeenCalledTimes(1));
  });

  it('spotChangesRefreshTheThumbnails', async () => {
    await open();
    const src = () => thumb(1).querySelector('img')!.getAttribute('src');
    const before = src();
    await fireEvent.click(button(copy.board.moveThis));
    await dragBox(await box(), middle, 10, 0);
    await waitFor(() => expect(src()).not.toBe(before));
    const afterMove = src();
    await fireEvent.click(button(copy.board.moveAll));
    await dragBox(await box(), middle, 10, 0);
    await waitFor(() => expect(src()).not.toBe(afterMove));
  });

  it('undoOfAMoveRefreshesTheThumbnails', async () => {
    const still = { a: 1, b: 0, c: 0, d: 0, e: 1, f: 0 };
    const moved = { ...still, c: 10 };
    await open();
    const src = (n: number) => thumb(n).querySelector('img')!.getAttribute('src');
    await fireEvent.click(button(copy.board.moveAll));
    // The app has both photos moved by 10 px.
    boardState.mockResolvedValue(
      state({ ...boardOf(moved, { canUndo: true }), groups: [group(1, [bp(1, { spot: moved }), bp(2, { spot: moved })], { frame }), ...boardOf(still).groups.slice(1)] }),
    );
    await dragBox(await box(), middle, 10, 0);
    await waitFor(() => expect(moveAll).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(button(copy.board.undo).disabled).toBe(false));
    const afterMove = [src(1), src(2)];
    // Undo puts both spots back; nothing touched the group's drawing.
    vi.mocked(api.undoMove).mockResolvedValue(true);
    boardState.mockResolvedValue(boardOf(still));
    await fireEvent.click(button(copy.board.undo));
    await waitFor(() => expect(src(1)).not.toBe(afterMove[0]));
    await waitFor(() => expect(src(2)).not.toBe(afterMove[1]));
    expect(src(2)).toMatch(/^puw:\/\/board\/2\?v=\d+$/);
  });

  it('aFailedPutShapeTakesTheStepBack', async () => {
    await open({ drawing: new Uint8Array(W * H) });
    const empty = redPixels();
    putShape.mockRejectedValue(new Error('no'));
    await fireEvent.click(button(copy.board.copyFrom));
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.groupLabel(2) }));
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.copyAdd }));
    await screen.findByText(copy.board.shapeFailed);
    expect(redPixels()).toEqual(empty);
    // A stroke that fails goes too.
    await paint();
    await waitFor(() => expect(putShape).toHaveBeenCalledTimes(2));
    await settle();
    expect(redPixels()).toEqual(empty);
    // The drawing in memory is the old one: a stroke that works sends only itself.
    putShape.mockResolvedValue();
    await paint();
    await waitFor(() => expect(putShape).toHaveBeenCalledTimes(3));
    const sent = putShape.mock.calls[2][3];
    expect(bounds(sent, W, H).w).toBeLessThan(40);
  });

  it('noBannedWordsRendered', async () => {
    const { container } = await open({ board: boardOf(DOUBLE, {}, true), shown: 2, sizes: { 2: [400, 300] } });
    assertPlainText(container);
    await fireEvent.click(button(copy.board.copyFrom));
    await screen.findByRole('button', { name: copy.board.copySaved('Logo') });
    assertPlainText(container);
    await fireEvent.click(button(copy.board.copyFrom));
    await fireEvent.click(button(copy.board.moveAll));
    await screen.findByText(copy.board.boxHint);
    assertPlainText(container);
    await fireEvent.click(button(copy.board.moveAll));
    await fireEvent.click(button(copy.board.copyFrom));
    await fireEvent.click(await screen.findByRole('button', { name: copy.board.groupLabel(2) }));
    await screen.findByRole('button', { name: copy.board.copyAdd });
    assertPlainText(container);
  });
});
