import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { BoardState, FindReport, ProgressEvent } from '../lib/types';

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
  findGroups: vi.fn(),
  imageUrl: vi.fn((route: string, id: number | string) => `puw://${route}/${id}`),
}));

import * as api from '../lib/api';
import { copy } from '../lib/copy';
import { finding, resetFinding, startFinding } from '../lib/finding.svelte';
import { tag } from '../lib/tickets';
import { createWizard } from '../lib/wizard.svelte';
import Board from '../screens/Board.svelte';
import { bp, group, info, layOut, pointer, rowY, state } from './boardHelpers';
import { assertPlainText } from './plainText';

const boardState = vi.mocked(api.boardState);
const movePhotos = vi.mocked(api.movePhotos);
const cancelJob = vi.mocked(api.cancelJob);

const TICKET = 4242;
const done: FindReport = { stopped: false, capped: false, rounds: 2, newGroups: 2 };

/** Lets promises and the board's timers run (testing-library's waitFor does not with fake timers). */
async function settle(ms = 0) {
  await vi.advanceTimersByTimeAsync(ms);
  await vi.advanceTimersByTimeAsync(0);
}

/** A findGroups call that stays open until the test ends it, run through the real store. */
function runFinding() {
  let emit: (e: ProgressEvent) => void = () => {};
  let finish: (r: FindReport) => void = () => {};
  let fail: (e: unknown) => void = () => {};
  vi.mocked(api.findGroups).mockImplementation((cb) => {
    emit = cb;
    return tag(
      new Promise<FindReport>((resolve, reject) => {
        finish = resolve;
        fail = reject;
      }),
      TICKET,
    );
  });
  startFinding().catch(() => {});
  return {
    emit: (e: ProgressEvent) => emit(e),
    finish: async (r: FindReport = done) => {
      finish(r);
      await settle();
    },
    fail: async (e: unknown) => {
      fail(e);
      await settle();
    },
  };
}

const found = (groups: { number: number; photos: number }[], left: number, revision: number, fraction = 0.4): ProgressEvent => ({
  phase: 'finding',
  fraction,
  groups,
  left,
  revision,
});

const first = () =>
  state({
    groups: [group(1, [bp(1), bp(2), bp(3)])],
    stillLooking: [4, 5, 6],
    finding: true,
    current: 1,
    revision: 1,
  });
const second = (over: Partial<BoardState> = {}) =>
  state({
    groups: [group(1, [bp(1), bp(2), bp(3)]), group(2, [bp(4), bp(5)])],
    stillLooking: [6],
    finding: true,
    current: 1,
    revision: 2,
    ...over,
  });

async function showBoard(initial = first()) {
  boardState.mockResolvedValue(initial);
  vi.mocked(api.listPhotos).mockResolvedValue([1, 2, 3, 4, 5, 6].map((id) => info(id)));
  const wizard = createWizard();
  wizard.go('board');
  const view = render(Board, { wizard });
  await settle();
  layOut(view.container);
  return { wizard, ...view };
}

const thumb = (n: number) => screen.getByRole('button', { name: `p${n}.jpg` });
const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;
const row = (c: HTMLElement, key: string) => c.querySelector<HTMLElement>(`[data-row="${key}"]`);

describe('Board while finding runs', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.resetAllMocks();
    vi.mocked(api.imageUrl).mockImplementation((route, id) => `puw://${route}/${id}`);
    vi.mocked(api.setCurrent).mockResolvedValue();
    vi.mocked(api.getShape).mockImplementation(async () => new Uint8Array(100 * 100));
    vi.mocked(api.editSize).mockResolvedValue({ width: 100, height: 100 });
    vi.mocked(api.putShape).mockResolvedValue();
    vi.mocked(api.showPhoto).mockResolvedValue();
    cancelJob.mockResolvedValue();
    movePhotos.mockResolvedValue(null);
    resetFinding();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('stripShowsProgressAndStopLooking', async () => {
    const call = runFinding();
    await showBoard();
    call.emit(found([{ number: 1, photos: 140 }, { number: 2, photos: 52 }], 38, 1));
    await settle();
    expect(
      screen.getByText('Finding watermarks: found 2 so far. Group 1: 140 photos. Group 2: 52 photos. Still looking at 38 photos.'),
    ).toBeTruthy();
    expect(screen.getByRole('progressbar').getAttribute('aria-valuenow')).toBe('40');
    await fireEvent.click(button(copy.finding.stopLooking));
    expect(cancelJob).toHaveBeenCalledWith(TICKET);
    await call.finish({ ...done, stopped: true });
    expect(screen.getByText(copy.board.stopped)).toBeTruthy();
    expect(screen.queryByRole('button', { name: copy.finding.stopLooking })).toBeNull();
  });

  it('newRowsAndCountsArriveLive', async () => {
    const call = runFinding();
    const { container } = await showBoard();
    expect(row(container, 'g:2')).toBeNull();
    expect(screen.getByText(copy.board.stillLooking(3))).toBeTruthy();
    boardState.mockResolvedValue(second());
    call.emit(found([{ number: 1, photos: 3 }, { number: 2, photos: 2 }], 1, 2));
    await settle(300);
    expect(row(container, 'g:2')).not.toBeNull();
    expect(screen.getByRole('button', { name: 'p5.jpg' })).toBeTruthy();
    expect(screen.getByText(copy.board.stillLooking(1))).toBeTruthy();
    expect(screen.queryByText(copy.board.stillLooking(3))).toBeNull();
    await call.finish();
  });

  it('arrivalsAreHighlightedBriefly', async () => {
    const call = runFinding();
    const { container } = await showBoard();
    expect(container.querySelector('[data-arrived]')).toBeNull();
    boardState.mockResolvedValue(second());
    call.emit(found([{ number: 1, photos: 3 }, { number: 2, photos: 2 }], 1, 2));
    await settle(300);
    expect(row(container, 'g:2')!.hasAttribute('data-arrived')).toBe(true);
    expect(thumb(4).closest('li')!.hasAttribute('data-arrived')).toBe(true);
    expect(row(container, 'g:1')!.hasAttribute('data-arrived')).toBe(false);
    await settle(2100);
    expect(container.querySelector('[data-arrived]')).toBeNull();
    await call.finish();
  });

  it('liveUpdatesKeepSelectionAndDrag', async () => {
    const call = runFinding();
    const { container } = await showBoard();
    await fireEvent.click(thumb(1));
    await fireEvent.click(thumb(2), { ctrlKey: true });
    await fireEvent.click(thumb(3), { ctrlKey: true });
    await settle();
    // A drag starts, and an update arrives before the drop.
    await pointer(thumb(2), 'pointerdown', 20, 20);
    await pointer(window, 'pointermove', 40, 40);
    boardState.mockResolvedValue(second());
    call.emit(found([{ number: 1, photos: 3 }, { number: 2, photos: 2 }], 1, 2));
    await settle(300);
    expect(row(container, 'g:2')).not.toBeNull();
    layOut(container);
    expect([1, 2, 3].map((n) => thumb(n).getAttribute('aria-pressed'))).toEqual(['true', 'true', 'true']);
    await pointer(window, 'pointermove', 100, rowY(1));
    expect(row(container, 'g:2')!.hasAttribute('data-over')).toBe(true);
    await pointer(window, 'pointerup', 100, rowY(1));
    await settle();
    expect(movePhotos).toHaveBeenCalledWith([1, 2, 3], { group: 2 });
    await call.finish();
  });

  it('liveUpdatesKeepTheCurrentGroupAndMenu', async () => {
    const call = runFinding();
    const { container } = await showBoard(second({ current: 1 }));
    await fireEvent.click(thumb(4));
    await settle();
    expect(row(container, 'g:2')!.hasAttribute('data-current')).toBe(true);
    await fireEvent.click(button(copy.board.moveTo));
    expect(screen.getByRole('menu')).toBeTruthy();
    boardState.mockResolvedValue(second({ current: 1, revision: 3 }));
    call.emit(found([{ number: 1, photos: 3 }, { number: 2, photos: 2 }], 1, 3));
    await settle(300);
    expect(boardState.mock.calls.length).toBeGreaterThan(1);
    expect(screen.getByRole('menu')).toBeTruthy();
    expect(row(container, 'g:2')!.hasAttribute('data-current')).toBe(true);
    expect(row(container, 'g:1')!.hasAttribute('data-current')).toBe(false);
    expect(thumb(4).getAttribute('aria-pressed')).toBe('true');
    await call.finish();
  });

  it('doneMessageGoesAway', async () => {
    const call = runFinding();
    await showBoard(second({ notGrouped: [6], stillLooking: [], finding: false }));
    await call.finish();
    expect(screen.getByText(copy.finding.done(2, 1))).toBeTruthy();
    await settle(5900);
    expect(screen.getByText(copy.finding.done(2, 1))).toBeTruthy();
    await settle(200);
    expect(screen.queryByText(copy.finding.done(2, 1))).toBeNull();
    expect(finding.note).toBeNull();
  });

  it('doneMessageCountsOnlyGroupsWithPhotos', async () => {
    const call = runFinding();
    // Group 3 is current and empty: it stays listed, but it is no group finding made.
    const empty = group(3, []);
    await showBoard(second({ groups: [...second().groups, empty], current: 3, notGrouped: [6], stillLooking: [], finding: false }));
    await call.finish();
    expect(screen.getByText(copy.finding.done(2, 1))).toBeTruthy();
  });

  it('cappedMessageStaysUntilClosed', async () => {
    const call = runFinding();
    await showBoard();
    await call.finish({ ...done, capped: true, rounds: 5 });
    expect(screen.getByText(copy.board.capped(5))).toBeTruthy();
    await settle(60_000);
    expect(screen.getByText(copy.board.capped(5))).toBeTruthy();
    await fireEvent.click(button(copy.common.close));
    expect(screen.queryByText(copy.board.capped(5))).toBeNull();
  });

  it('aFailureShowsFindFailedUntilClosed', async () => {
    const call = runFinding();
    await showBoard();
    await call.fail({ message: 'Something odd.', details: '' });
    expect(screen.getByText(copy.finding.findFailed)).toBeTruthy();
    await fireEvent.click(button(copy.common.close));
    expect(screen.queryByText(copy.finding.findFailed)).toBeNull();
  });

  it('waitingActionsSayWhy', async () => {
    const call = runFinding();
    await showBoard();
    const actions = [copy.board.addMore, copy.common.back, copy.board.next];
    for (const name of actions) expect(button(name).disabled).toBe(true);
    // The footer says it, and so does the editor, next to its buttons.
    expect(screen.getAllByText(copy.finding.waiting)).toHaveLength(2);
    expect(copy.finding.waiting).toBe('Waiting for the search to finish');
    // Moves still work while it runs.
    await fireEvent.click(thumb(1));
    expect(button(copy.board.moveTo).disabled).toBe(false);
    boardState.mockResolvedValue(second({ finding: false, stillLooking: [] }));
    await call.finish();
    await settle(300);
    for (const name of actions) expect(button(name).disabled).toBe(false);
    expect(screen.queryByText(copy.finding.waiting)).toBeNull();
  });

  it('refusedJobShowsTheWaitingReason', async () => {
    const call = runFinding();
    await showBoard();
    movePhotos.mockRejectedValue({ message: copy.finding.waiting, details: '', findingRuns: true });
    await fireEvent.click(thumb(2));
    await fireEvent.click(button(copy.board.moveTo));
    await fireEvent.click(screen.getByRole('menuitem', { name: copy.board.notGrouped }));
    await settle();
    // Three sentences with that text are on screen: the footer's, the editor's, and the one next to the button.
    expect(screen.getAllByText(copy.finding.waiting)).toHaveLength(3);
    expect(screen.queryByText(copy.board.moveFailed)).toBeNull();
    await call.finish();
  });

  it('nextWaitsForTheBoardAfterFinding', async () => {
    const call = runFinding();
    await showBoard(second({ stillLooking: [], finding: false }));
    call.emit(found([{ number: 1, photos: 3 }], 0, 1));
    await settle(300);
    expect(button(copy.board.next).disabled).toBe(true);
    // The fresh load is slow; the stale board shows no "?".
    let answer: (s: BoardState) => void = () => {};
    boardState.mockImplementation(() => new Promise((resolve) => (answer = resolve)));
    await call.finish();
    expect(button(copy.board.next).disabled).toBe(true);
    await settle(300);
    expect(button(copy.board.next).disabled).toBe(true);
    answer(second({ unsure: 1, finding: false, stillLooking: [], revision: 5 }));
    await settle();
    expect(button(copy.board.next).disabled).toBe(true);
    expect(screen.getByText(copy.board.needLook(1))).toBeTruthy();
  });

  it('noBannedWordsRendered', async () => {
    const call = runFinding();
    const { container } = await showBoard();
    call.emit(found([{ number: 1, photos: 3 }], 3, 1));
    await settle();
    assertPlainText(container);
    await call.finish();
    assertPlainText(container);
    expect(container.textContent).toContain(copy.finding.done(1, 0));
    await settle(7000);
    resetFinding();
    const again = runFinding();
    await again.finish({ ...done, capped: true, rounds: 3 });
    expect(container.textContent).toContain(copy.board.capped(3));
    assertPlainText(container);
  });
});
