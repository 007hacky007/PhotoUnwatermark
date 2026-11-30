import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { FindReport, ProgressEvent } from '../lib/types';

vi.mock('../lib/api', () => ({
  appStatus: vi.fn(),
  downloadModels: vi.fn(),
  downloadSize: vi.fn(async () => 690),
  cancelJob: vi.fn(),
  findGroups: vi.fn(),
  clearBoard: vi.fn(),
  listPhotos: vi.fn(),
  boardState: vi.fn(),
  onDragDrop: vi.fn(),
  imageUrl: vi.fn(),
}));

import App from '../App.svelte';
import * as api from '../lib/api';
import { copy } from '../lib/copy';
import { finding, resetFinding } from '../lib/finding.svelte';
import { createWizard } from '../lib/wizard.svelte';
import { assertPlainText } from './plainText';

const findGroups = vi.mocked(api.findGroups);
const cancelJob = vi.mocked(api.cancelJob);
const clearBoard = vi.mocked(api.clearBoard);

const report: FindReport = { stopped: false, capped: false, rounds: 1, newGroups: 1 };

/** A findGroups call that stays open until the test settles it. */
function openCall() {
  let emit: (e: ProgressEvent) => void = () => {};
  let finish: (r: FindReport) => void = () => {};
  let fail: (e: unknown) => void = () => {};
  findGroups.mockImplementation((cb) => {
    emit = cb;
    return new Promise<FindReport>((resolve, reject) => {
      finish = resolve;
      fail = reject;
    });
  });
  return {
    emit: (e: ProgressEvent) => emit(e),
    finish: (r = report) => finish(r),
    fail: (e: unknown) => fail(e),
  };
}

const found = (groups: { number: number; photos: number }[], left: number, fraction = 0.5): ProgressEvent => ({
  phase: 'finding',
  fraction,
  groups,
  left,
  revision: 1,
});

async function start() {
  const wizard = createWizard();
  wizard.go('finding');
  const view = render(App, { wizard });
  await waitFor(() => expect(findGroups).toHaveBeenCalled());
  return { wizard, ...view };
}

describe('Finding watermarks', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    resetFinding();
    vi.mocked(api.onDragDrop).mockResolvedValue(() => {});
    // Back lands on Add photos, which reads the list and the board.
    vi.mocked(api.listPhotos).mockResolvedValue([]);
    vi.mocked(api.boardState).mockResolvedValue({
      groups: [],
      notGrouped: [],
      stillLooking: [],
      unreadable: [],
      current: null,
      canUndo: false,
      unsure: 0,
      noDrawing: [],
      finding: false,
      revision: 0,
    });
  });

  it('liveLineAndBar', async () => {
    const call = openCall();
    const { container } = await start();
    call.emit({ phase: 'finding', fraction: 0.25, groups: [], left: 38, revision: 0 });
    expect(await screen.findByText('No watermark found yet. Still looking at 38 photos.')).toBeTruthy();
    expect(screen.getByRole('progressbar').getAttribute('aria-valuenow')).toBe('25');
    assertPlainText(container);
    call.finish();
  });

  it('loadingSentenceFirst', async () => {
    const call = openCall();
    const { container } = await start();
    expect(screen.getByText(copy.loading.finder)).toBeTruthy();
    call.emit({ phase: 'loadingModels', fraction: 0.5, which: 'finder' });
    await waitFor(() => expect(screen.getByRole('progressbar').getAttribute('aria-valuenow')).toBe('50'));
    expect(screen.getByText(copy.loading.finder)).toBeTruthy();
    assertPlainText(container);
    call.emit({ phase: 'finding', fraction: 0.1, groups: [], left: 8, revision: 0 });
    await screen.findByText('No watermark found yet. Still looking at 8 photos.');
    expect(screen.queryByText(copy.loading.finder)).toBeNull();
    call.finish();
  });

  it('handsOverAtTheFirstGroup', async () => {
    const call = openCall();
    const { wizard } = await start();
    call.emit(found([{ number: 1, photos: 5 }], 3));
    await waitFor(() => expect(wizard.screen).toBe('board'));
    expect(cancelJob).not.toHaveBeenCalled();
    expect(finding.running).toBe(true);
    call.finish();
  });

  it('findingGoesOnAfterTheHandOver', async () => {
    const call = openCall();
    const { wizard } = await start();
    call.emit(found([{ number: 1, photos: 5 }], 3));
    await waitFor(() => expect(wizard.screen).toBe('board'));
    call.emit({ phase: 'finding', fraction: 0.9, groups: [{ number: 1, photos: 8 }], left: 0, revision: 2 });
    expect(finding.groups).toEqual([{ number: 1, photos: 8 }]);
    expect(finding.fraction).toBe(0.9);
    call.finish();
    await waitFor(() => expect(finding.running).toBe(false));
    expect(wizard.screen).toBe('board');
  });

  it('endWithoutAGroupGoesToTheBoard', async () => {
    const call = openCall();
    const { wizard } = await start();
    call.finish({ ...report, newGroups: 0 });
    await waitFor(() => expect(wizard.screen).toBe('board'));
    expect(finding.groups).toEqual([]);
  });

  it('stoppedEndGoesToTheBoard', async () => {
    const call = openCall();
    const { wizard } = await start();
    call.finish({ ...report, stopped: true, newGroups: 0 });
    await waitFor(() => expect(wizard.screen).toBe('board'));
  });

  it('backStopsAndDrops', async () => {
    const call = openCall();
    const order: string[] = [];
    cancelJob.mockImplementation(async () => {
      order.push('cancel');
      call.fail({ message: 'Stopped.', details: '' });
    });
    clearBoard.mockImplementation(async () => {
      order.push('clear');
    });
    const { wizard } = await start();
    await fireEvent.click(screen.getByRole('button', { name: copy.common.back }));
    await waitFor(() => expect(wizard.screen).toBe('add'));
    expect(order).toEqual(['cancel', 'clear']);
    expect(cancelJob).toHaveBeenCalledTimes(1);
    expect(finding.running).toBe(false);
    expect(screen.queryByText('Stopped.')).toBeNull();
  });

  it('failureShowsBack', async () => {
    const call = openCall();
    const { wizard, container } = await start();
    call.fail({ message: 'Something went wrong.', details: 'raw' });
    expect(await screen.findByText('Something went wrong.')).toBeTruthy();
    assertPlainText(container);
    expect(wizard.screen).toBe('finding');
    clearBoard.mockResolvedValue();
    await fireEvent.click(screen.getByRole('button', { name: copy.common.back }));
    await waitFor(() => expect(wizard.screen).toBe('add'));
    expect(clearBoard).toHaveBeenCalledTimes(1);
  });

  it('missingDataOffersTheDownload', async () => {
    const call = openCall();
    const { wizard } = await start();
    call.fail({ message: 'Some files are missing.', details: 'raw', missingData: true });
    await fireEvent.click(await screen.findByRole('button', { name: copy.common.downloadAgain }));
    expect(wizard.screen).toBe('welcome');
  });

  it('noBannedWordsRendered', async () => {
    const call = openCall();
    const { container } = await start();
    call.emit(found([{ number: 1, photos: 2 }], 0));
    assertPlainText(container);
    for (const text of [copy.finding.title, copy.finding.findFailed, copy.finding.line([{ number: 1, photos: 2 }], 3)]) {
      assertPlainText(Object.assign(document.createElement('p'), { textContent: text }));
    }
    call.finish();
  });
});
