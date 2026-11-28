import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../lib/api', () => ({
  boardState: vi.fn(),
  listPhotos: vi.fn(),
  setCurrent: vi.fn(),
  showPhoto: vi.fn(),
  movePhotos: vi.fn(),
  undoMove: vi.fn(),
  cancelJob: vi.fn(),
  getShape: vi.fn(),
  putShape: vi.fn(),
  editSize: vi.fn(),
  putDraft: vi.fn(),
  preview: vi.fn(),
  lookForMore: vi.fn(),
  appStatus: vi.fn(),
  deviceStatus: vi.fn(),
  imageUrl: vi.fn((route: string, id: number | string) => `puw://${route}/${id}`),
}));

import * as api from '../lib/api';
import { copy } from '../lib/copy';
import { resetFinding } from '../lib/finding.svelte';
import { createWizard } from '../lib/wizard.svelte';
import Board from '../screens/Board.svelte';
import { assertPlainText } from './plainText';
import { bp, dragTo, group, info, layOut, pointer, rowY, state } from './boardHelpers';

const boardState = vi.mocked(api.boardState);
const listPhotos = vi.mocked(api.listPhotos);
const setCurrent = vi.mocked(api.setCurrent);
const showPhoto = vi.mocked(api.showPhoto);
const movePhotos = vi.mocked(api.movePhotos);
const undoMove = vi.mocked(api.undoMove);

/** Group 1 (photos 1 to 3, saved as Logo), group 2 (photo 4), photo 5 in no group, photo 6 unreadable. */
function basic(over = {}) {
  return state({
    groups: [group(1, [bp(1), bp(2), bp(3)], { savedName: 'Logo' }), group(2, [bp(4)])],
    notGrouped: [5],
    unreadable: [6],
    current: 1,
    ...over,
  });
}

async function show(board = basic()) {
  boardState.mockResolvedValue(board);
  listPhotos.mockResolvedValue([1, 2, 3, 4, 5].map((id) => info(id)).concat(info(6, { problem: 'damaged' })));
  const wizard = createWizard();
  wizard.go('board');
  const view = render(Board, { wizard });
  await screen.findByRole('button', { name: 'p1.jpg' });
  layOut(view.container);
  return { wizard, ...view };
}

const thumb = (n: number) => screen.getByRole('button', { name: `p${n}.jpg` });
const ctrl = { ctrlKey: true };

describe('Board rows', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    resetFinding();
    vi.mocked(api.imageUrl).mockImplementation((route, id) => `puw://${route}/${id}`);
    setCurrent.mockResolvedValue();
    vi.mocked(api.getShape).mockImplementation(async () => new Uint8Array(100 * 100));
    vi.mocked(api.editSize).mockResolvedValue({ width: 100, height: 100 });
    vi.mocked(api.putShape).mockResolvedValue();
    showPhoto.mockResolvedValue();
    movePhotos.mockResolvedValue(null);
    undoMove.mockResolvedValue(true);
  });

  it('rowsInOrderThenNotGroupedThenNew', async () => {
    const { container } = await show();
    const keys = [...container.querySelectorAll<HTMLElement>('[data-row]')].map((el) => el.dataset.row);
    expect(keys).toEqual(['g:1', 'g:2', 'notGrouped', 'newGroup']);
    expect(screen.getByText(copy.board.newGroupRow)).toBeTruthy();
    // Unreadable photos end the Not grouped row with their problem sentence.
    const notGrouped = container.querySelector<HTMLElement>('[data-row="notGrouped"]')!;
    expect(within(notGrouped).getByText(copy.photoProblem.damaged)).toBeTruthy();
    expect(within(notGrouped).getByText('p6.jpg')).toBeTruthy();
    expect(within(notGrouped).getByRole('button', { name: 'p5.jpg' })).toBeTruthy();
  });

  it('labelShowsCountDrawingAndSavedName', async () => {
    const { container } = await show(
      basic({ groups: [group(1, [bp(1), bp(2), bp(3)], { savedName: 'Logo' }), group(2, [bp(4)], { hasDrawing: false })] }),
    );
    const one = container.querySelector<HTMLElement>('[data-row="g:1"]')!;
    expect(within(one).getByText(copy.board.groupLabel(1, 'Logo'))).toBeTruthy();
    expect(within(one).getByText('3 photos')).toBeTruthy();
    expect(within(one).getByText(copy.board.hasDrawing)).toBeTruthy();
    expect(one.querySelector('img.shape')?.getAttribute('src')).toBe('puw://shape/1');
    const two = container.querySelector<HTMLElement>('[data-row="g:2"]')!;
    expect(within(two).getByText(copy.board.noDrawing)).toBeTruthy();
    expect(two.querySelector('img.shape')).toBeNull();
    expect(within(two).getByText('1 photo')).toBeTruthy();
  });

  it('unsureBadgeAndMovedNote', async () => {
    await show(basic({ groups: [group(1, [bp(1, { unsure: true }), bp(2, { moved: true }), bp(3)]), group(2, [bp(4)])], unsure: 1 }));
    const badge = thumb(1).querySelector('[data-badge]')!;
    expect(badge.getAttribute('data-badge')).toBe('unsure');
    expect(badge.textContent).toBe(copy.board.unsure);
    expect(badge.getAttribute('title')).toBe(copy.board.unsureLabel);
    expect(thumb(3).querySelector('[data-badge]')!.getAttribute('data-badge')).toBe('sure');
    expect(screen.getAllByText(copy.board.moved)).toHaveLength(1);
  });

  it('yellowCheckShowsAndDoesNotBlockNext', async () => {
    await show(basic({ groups: [group(1, [bp(1), bp(2, { likely: true }), bp(3, { likely: true })]), group(2, [bp(4)])] }));
    const badge = thumb(2).querySelector('[data-badge]')!;
    expect(badge.getAttribute('data-badge')).toBe('likely');
    expect(badge.getAttribute('title')).toBe(copy.board.likelyTip);
    expect(screen.getByText(copy.board.likely(2))).toBeTruthy();
    const next = screen.getByRole('button', { name: copy.board.next }) as HTMLButtonElement;
    expect(next.disabled).toBe(false);
  });

  it('clickSelectsAndShows', async () => {
    const { wizard } = await show();
    // The editor already shows the first photo of the current group, which does not settle it.
    await waitFor(() => expect(wizard.shown).toEqual({ group: 1, photo: 1 }));
    await new Promise((r) => setTimeout(r, 20));
    expect(showPhoto).not.toHaveBeenCalled();
    expect(boardState).toHaveBeenCalledTimes(1);
    await fireEvent.click(thumb(2));
    expect(thumb(2).getAttribute('aria-pressed')).toBe('true');
    expect(thumb(1).getAttribute('aria-pressed')).toBe('false');
    await waitFor(() => expect(showPhoto).toHaveBeenCalledWith(2));
    expect(setCurrent).toHaveBeenCalledWith(1);
    expect(wizard.shown).toEqual({ group: 1, photo: 2 });
    // The board is loaded again after showing.
    await waitFor(() => expect(boardState).toHaveBeenCalledTimes(2));
    // A photo in no group makes Not grouped current.
    await fireEvent.click(thumb(5));
    await waitFor(() => expect(wizard.shown).toEqual({ group: null, photo: 5 }));
    expect(setCurrent).toHaveBeenLastCalledWith(null);
  });

  it('rowClickMakesItsGroupCurrent', async () => {
    const { container, wizard } = await show();
    await fireEvent.click(within(container.querySelector<HTMLElement>('[data-row="g:2"]')!).getByText(copy.board.groupLabel(2)));
    await waitFor(() => expect(setCurrent).toHaveBeenCalledWith(2));
    // The editor then shows that group's first photo; the person did not open it, so it is not settled.
    await waitFor(() => expect(wizard.shown).toEqual({ group: 2, photo: 4 }));
    expect(showPhoto).not.toHaveBeenCalled();
  });

  it('modifierClicksSelect', async () => {
    await show();
    await fireEvent.click(thumb(1));
    await fireEvent.click(thumb(3), ctrl);
    expect(['1', '2', '3', '4'].map((n) => thumb(Number(n)).getAttribute('aria-pressed'))).toEqual(['true', 'false', 'true', 'false']);
    await fireEvent.click(thumb(3), ctrl);
    expect(thumb(3).getAttribute('aria-pressed')).toBe('false');
    // Shift runs from the anchor on through the next row to the Not grouped photo.
    await fireEvent.click(thumb(2));
    await fireEvent.click(thumb(5), { shiftKey: true });
    expect([2, 3, 4, 5].every((n) => thumb(n).getAttribute('aria-pressed') === 'true')).toBe(true);
    expect(thumb(1).getAttribute('aria-pressed')).toBe('false');
    expect(screen.getByText(copy.board.selected(4))).toBeTruthy();
  });

  it('dragToAGroupMovesTheSelection', async () => {
    await show();
    await fireEvent.click(thumb(2));
    await fireEvent.click(thumb(3), ctrl);
    await dragTo(thumb(2), 1);
    await waitFor(() => expect(movePhotos).toHaveBeenCalledWith([2, 3], { group: 2 }));
    expect(movePhotos).toHaveBeenCalledTimes(1);
  });

  it('aReleaseOutsideTheWindowEndsTheDrag', async () => {
    const { container } = await show();
    await dragTo(thumb(1), 1, false);
    await waitFor(() => expect(container.querySelector('[data-drop-target]')).toBeTruthy());
    // The button was let go outside the window: the next move comes with no button pressed.
    await fireEvent(window, new MouseEvent('pointermove', { bubbles: true, clientX: 100, clientY: rowY(1), buttons: 0 }));
    await waitFor(() => expect(container.querySelector('[data-drop-target]')).toBeNull());
    // A later click lands as a click, not as a drop.
    await pointer(window, 'pointerup', 100, rowY(1));
    await fireEvent.click(thumb(4));
    await new Promise((r) => setTimeout(r, 20));
    expect(movePhotos).not.toHaveBeenCalled();
  });

  it('aPressWithoutMovingIsAClickNotADrag', async () => {
    await show();
    await pointer(thumb(1), 'pointerdown', 20, 20);
    await pointer(window, 'pointermove', 22, 21);
    await pointer(window, 'pointerup', 22, 21);
    expect(movePhotos).not.toHaveBeenCalled();
  });

  it('dropOnTheDashedRowMakesAGroup', async () => {
    const { wizard } = await show();
    movePhotos.mockResolvedValue(3);
    await dragTo(thumb(5), 3);
    await waitFor(() => expect(movePhotos).toHaveBeenCalledWith([5], 'newGroup'));
    await waitFor(() => expect(showPhoto).toHaveBeenCalledWith(5));
    expect(setCurrent).toHaveBeenCalledWith(3);
    expect(wizard.shown).toEqual({ group: 3, photo: 5 });
  });

  it('targetsHighlightWhileDragging', async () => {
    const { container } = await show();
    const targets = () => [...container.querySelectorAll('[data-drop-target]')].map((el) => el.getAttribute('data-row'));
    expect(targets()).toEqual([]);
    await dragTo(thumb(1), 1, false);
    await waitFor(() => expect(targets()).toEqual(['g:1', 'g:2', 'notGrouped', 'newGroup']));
    expect(container.querySelector('[data-over]')!.getAttribute('data-row')).toBe('g:2');
    await pointer(window, 'pointerup', 100, rowY(1));
    await waitFor(() => expect(targets()).toEqual([]));
    expect(container.querySelector('[data-over]')).toBeNull();
  });

  it('moveToMenuWithTheKeyboard', async () => {
    await show();
    const move = screen.getByRole('button', { name: copy.board.moveTo }) as HTMLButtonElement;
    expect(move.disabled).toBe(true);
    thumb(4).focus();
    expect(document.activeElement).toBe(thumb(4));
    await fireEvent.keyDown(thumb(4), { key: ' ' });
    await fireEvent.click(thumb(4));
    expect(move.disabled).toBe(false);
    await fireEvent.click(move);
    const menu = screen.getByRole('menu');
    const names = within(menu).getAllByRole('menuitem').map((el) => el.textContent?.trim());
    expect(names).toEqual([copy.board.groupLabel(1, 'Logo'), copy.board.groupLabel(2), copy.board.notGrouped, copy.board.moveToNew]);
    // Escape closes it and the focus goes back.
    await fireEvent.keyDown(menu, { key: 'Escape' });
    expect(screen.queryByRole('menu')).toBeNull();
    expect(document.activeElement).toBe(move);
    await fireEvent.click(move);
    await fireEvent.click(screen.getByRole('menuitem', { name: copy.board.notGrouped }));
    await waitFor(() => expect(movePhotos).toHaveBeenCalledWith([4], 'notGrouped'));
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('undoMove', async () => {
    await show(basic({ canUndo: true }));
    await fireEvent.click(screen.getByRole('button', { name: copy.board.undo }));
    await waitFor(() => expect(undoMove).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(boardState.mock.calls.length).toBeGreaterThanOrEqual(2));
  });

  it('undoIsOffWithNothingToUndo', async () => {
    await show();
    expect((screen.getByRole('button', { name: copy.board.undo }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('nextWaitsForUnsureAndDrawings', async () => {
    await show(basic({ unsure: 2, noDrawing: [2, 3] }));
    const next = screen.getByRole('button', { name: copy.board.next }) as HTMLButtonElement;
    expect(next.disabled).toBe(true);
    expect(screen.getByText(copy.board.needLook(2))).toBeTruthy();
    expect(screen.getByText(copy.board.needDrawing([2, 3]))).toBeTruthy();
  });

  it('nextWaitsForOneReasonAlone', async () => {
    await show(basic({ noDrawing: [2] }));
    expect((screen.getByRole('button', { name: copy.board.next }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(copy.board.needDrawing([2]))).toBeTruthy();
    expect(screen.queryByText(copy.board.needLook(1))).toBeNull();
  });

  it('nextGoesToChoose', async () => {
    const { wizard } = await show();
    const next = screen.getByRole('button', { name: copy.board.next }) as HTMLButtonElement;
    expect(next.disabled).toBe(false);
    await fireEvent.click(next);
    expect(wizard.screen).toBe('choose');
  });

  it('addMorePhotos', async () => {
    const { wizard } = await show();
    await fireEvent.click(screen.getByRole('button', { name: copy.board.addMore }));
    expect(wizard.screen).toBe('add');
  });

  it('backGoesToAdd', async () => {
    const { wizard } = await show();
    await fireEvent.click(screen.getByRole('button', { name: copy.common.back }));
    expect(wizard.screen).toBe('add');
  });

  it('noBannedWordsRendered', async () => {
    const { container } = await show(basic({ unsure: 1, noDrawing: [2], groups: [group(1, [bp(1, { unsure: true }), bp(2, { likely: true, moved: true }), bp(3)]), group(2, [bp(4)], { hasDrawing: false })] }));
    await fireEvent.click(thumb(1));
    await fireEvent.click(screen.getByRole('button', { name: copy.board.moveTo }));
    expect(screen.getByRole('menu')).toBeTruthy();
    expect(screen.getByText(copy.board.needLook(1))).toBeTruthy();
    expect(screen.getByText(copy.board.needDrawing([2]))).toBeTruthy();
    assertPlainText(container);
  });
});

describe('Board Next gate', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    resetFinding();
    vi.mocked(api.imageUrl).mockImplementation((route, id) => `puw://${route}/${id}`);
    listPhotos.mockResolvedValue([]);
  });

  it('nextWaitsForTheFirstBoard', async () => {
    let fail: (e: unknown) => void = () => {};
    boardState.mockImplementation(() => new Promise((_, reject) => (fail = reject)));
    const wizard = createWizard();
    wizard.go('board');
    render(Board, { wizard });
    const next = screen.getByRole('button', { name: copy.board.next }) as HTMLButtonElement;
    expect(next.disabled).toBe(true);
    fail(new Error('no'));
    await screen.findByText(copy.board.loadFailed);
    expect(next.disabled).toBe(true);
  });
});
