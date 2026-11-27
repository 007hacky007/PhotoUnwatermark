import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { BoardState, FindReport, PhotoInfo } from '../lib/types';

vi.mock('../lib/api', () => ({
  appStatus: vi.fn(),
  downloadModels: vi.fn(),
  cancelJob: vi.fn(),
  addPaths: vi.fn(),
  removePhoto: vi.fn(),
  listPhotos: vi.fn(),
  suggestSaved: vi.fn(),
  boardState: vi.fn(),
  findGroups: vi.fn(),
  clearBoard: vi.fn(),
  imageUrl: vi.fn((route: string, id: number) => `puw://${route}/${id}`),
  onDragDrop: vi.fn(),
  choosePhotos: vi.fn(),
  chooseFolder: vi.fn(),
}));

import App from '../App.svelte';
import * as api from '../lib/api';
import { copy } from '../lib/copy';
import { resetFinding } from '../lib/finding.svelte';
import { createWizard } from '../lib/wizard.svelte';
import { assertPlainText } from './plainText';

const addPaths = vi.mocked(api.addPaths);
const listPhotos = vi.mocked(api.listPhotos);
const suggestSaved = vi.mocked(api.suggestSaved);
const findGroups = vi.mocked(api.findGroups);
const boardState = vi.mocked(api.boardState);
const onDragDrop = vi.mocked(api.onDragDrop);
const choosePhotos = vi.mocked(api.choosePhotos);
const chooseFolder = vi.mocked(api.chooseFolder);
const removePhoto = vi.mocked(api.removePhoto);

const photo = (id: number, name = `p${id}.jpg`, width = 10, height = 10): PhotoInfo => ({
  id,
  name,
  folder: '/x',
  width,
  height,
});
const report: FindReport = { stopped: false, capped: false, rounds: 1, newGroups: 0 };

const board = (groups: number): BoardState => ({
  groups: Array.from({ length: groups }, (_, i) => ({
    number: i + 1,
    savedName: null,
    edited: false,
    hasDrawing: false,
    canSave: false,
    likely: 0,
    frame: { width: 10, height: 10 },
    photos: [],
  })),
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

async function start(photos: PhotoInfo[] = [], groups = 0) {
  listPhotos.mockResolvedValue(photos);
  boardState.mockResolvedValue(board(groups));
  const wizard = createWizard();
  wizard.go('add');
  const view = render(App, { wizard });
  await screen.findByText(copy.addPhotos.drop);
  if (groups > 0) await screen.findByRole('button', { name: copy.addPhotos.backToGroups });
  return { wizard, ...view };
}

describe('Add photos', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    resetFinding();
    vi.mocked(api.imageUrl).mockImplementation((route, id) => `puw://${route}/${id}`);
    onDragDrop.mockResolvedValue(() => {});
  });

  it('headingIntroAndMeter', async () => {
    const photos = [
      ...[1, 2].map((i) => photo(i, `a${i}.jpg`, 6000, 4000)),
      ...[3, 4, 5, 6, 7, 8, 9, 10, 11].map((i) => photo(i, `b${i}.jpg`, 4000, 3000)),
    ];
    const { container } = await start(photos);
    expect(screen.getByRole('heading', { name: copy.addPhotos.heading })).toBeTruthy();
    expect(screen.getByText(copy.addPhotos.intro)).toBeTruthy();
    const lines = [...container.querySelectorAll('.sizes li')].map((li) => li.textContent?.replace(/\s+/g, ' ').trim());
    expect(lines).toEqual(['4000 x 3000: 9 photos Good', '6000 x 4000: 2 photos Too few to compare. Add 1 more.']);
    const meters = screen.getAllByRole('meter');
    expect(meters.map((m) => m.getAttribute('aria-valuenow'))).toEqual([String(9 / 12), String(2 / 12)]);
    expect(screen.getByText(copy.addPhotos.sizeNote)).toBeTruthy();
    assertPlainText(container);
  });

  it('findGoesToFinding', async () => {
    const { wizard } = await start([photo(1)]);
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.findWatermarks }));
    expect(wizard.screen).toBe('finding');
  });

  it('addMoreFindsInTheBackground', async () => {
    let finish: (r: FindReport) => void = () => {};
    findGroups.mockImplementation(() => new Promise((r) => (finish = r)));
    const { wizard } = await start([photo(1)], 1);
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.findWatermarks }));
    expect(findGroups).toHaveBeenCalledTimes(1);
    expect(wizard.screen).toBe('board');
    finish(report);
  });

  it('backToTheGroupsGoesToTheBoard', async () => {
    const { wizard } = await start([photo(1)], 2);
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.backToGroups }));
    expect(wizard.screen).toBe('board');
    expect(findGroups).not.toHaveBeenCalled();
  });

  it('noBackToTheGroupsWithoutGroups', async () => {
    await start([photo(1)]);
    expect(screen.queryByRole('button', { name: copy.addPhotos.backToGroups })).toBeNull();
  });

  it('noSavedOfferAnyMore', async () => {
    await start([photo(1)]);
    choosePhotos.mockResolvedValueOnce(['/a/2.jpg']);
    addPaths.mockResolvedValueOnce({ added: [photo(2)], skipped: [] });
    listPhotos.mockResolvedValue([photo(1), photo(2)]);
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.choosePhotos }));
    await screen.findByText('2 photos');
    expect(suggestSaved).not.toHaveBeenCalled();
    expect(screen.queryByRole('button', { name: copy.addPhotos.savedWatermarks })).toBeNull();
  });

  it('findDisabledWithoutPhotos', async () => {
    await start();
    const primary = screen.getByRole('button', { name: copy.addPhotos.findWatermarks }) as HTMLButtonElement;
    expect(primary.disabled).toBe(true);
  });

  it('findDisabledWhileAdding', async () => {
    await start([photo(1)]);
    addPaths.mockImplementationOnce(() => new Promise(() => {}));
    choosePhotos.mockResolvedValueOnce(['/a/2.jpg']);
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.choosePhotos }));
    await waitFor(() => expect(addPaths).toHaveBeenCalled());
    const primary = screen.getByRole('button', { name: copy.addPhotos.findWatermarks }) as HTMLButtonElement;
    expect(primary.disabled).toBe(true);
  });

  it('showsThumbnailsAndCount', async () => {
    await start([photo(1), photo(2)]);
    const img = (await screen.findByAltText('p1.jpg')) as HTMLImageElement;
    expect(img.getAttribute('src')).toBe('puw://thumb/1');
    expect(img.getAttribute('loading')).toBe('lazy');
    expect(screen.getByText('2 photos')).toBeTruthy();
    expect((screen.getByRole('button', { name: copy.addPhotos.findWatermarks }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('chooseButtonsAddPaths', async () => {
    await start();
    choosePhotos.mockResolvedValueOnce(['/a/1.jpg']);
    addPaths.mockResolvedValueOnce({ added: [photo(1)], skipped: [] });
    listPhotos.mockResolvedValue([photo(1)]);
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.choosePhotos }));
    await screen.findByAltText('p1.jpg');
    expect(addPaths).toHaveBeenCalledWith(['/a/1.jpg']);

    chooseFolder.mockResolvedValueOnce(null);
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.chooseFolder }));
    await waitFor(() => expect(chooseFolder).toHaveBeenCalled());
    expect(addPaths).toHaveBeenCalledTimes(1);
  });

  it('dropAddsPaths', async () => {
    let handler: (e: { kind: string; paths: string[] }) => void = () => {};
    onDragDrop.mockImplementation(async (cb) => {
      handler = cb as typeof handler;
      return () => {};
    });
    await start();
    await waitFor(() => expect(onDragDrop).toHaveBeenCalled());
    addPaths.mockResolvedValueOnce({ added: [photo(3)], skipped: [] });
    listPhotos.mockResolvedValue([photo(3)]);
    handler({ kind: 'drop', paths: ['/a/folder'] });
    await screen.findByAltText('p3.jpg');
    expect(addPaths).toHaveBeenCalledWith(['/a/folder']);
  });

  it('showsSkippedReasons', async () => {
    const { container } = await start();
    choosePhotos.mockResolvedValueOnce(['/a/1.jpg', '/a/2.heic']);
    addPaths.mockResolvedValueOnce({
      added: [photo(1)],
      skipped: [{ name: '2.heic', reason: 'This kind of photo is not supported yet.' }],
    });
    listPhotos.mockResolvedValue([photo(1)]);
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.choosePhotos }));
    expect(await screen.findByText(/2\.heic/)).toBeTruthy();
    expect(screen.getByText(/This kind of photo is not supported yet\./)).toBeTruthy();
    assertPlainText(container);
  });

  it('removeTakesPhotoOut', async () => {
    await start([photo(1), photo(2)]);
    removePhoto.mockResolvedValueOnce();
    await fireEvent.click(await screen.findByRole('button', { name: copy.addPhotos.remove('p1.jpg') }));
    await waitFor(() => expect(screen.queryByAltText('p1.jpg')).toBeNull());
    expect(removePhoto).toHaveBeenCalledWith(1);
    expect(screen.getByText('1 photo')).toBeTruthy();
  });

  it('failedRemoveSaysSo', async () => {
    await start([photo(1)]);
    removePhoto.mockRejectedValueOnce({ message: '', details: '' });
    await fireEvent.click(await screen.findByRole('button', { name: copy.addPhotos.remove('p1.jpg') }));
    expect(await screen.findByText(copy.addPhotos.removeFailed)).toBeTruthy();
  });

  it('removeWaitsForAdding', async () => {
    await start([photo(1), photo(2)]);
    let added: (v: { added: PhotoInfo[]; skipped: [] }) => void = () => {};
    addPaths.mockImplementationOnce(() => new Promise((r) => (added = r)));
    choosePhotos.mockResolvedValueOnce(['/a/3.jpg']);
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.choosePhotos }));
    await waitFor(() => expect(addPaths).toHaveBeenCalled());
    const x = screen.getByRole('button', { name: copy.addPhotos.remove('p1.jpg') }) as HTMLButtonElement;
    expect(x.disabled).toBe(true);
    await fireEvent.click(x);
    expect(removePhoto).not.toHaveBeenCalled();
    added({ added: [], skipped: [] });
    await waitFor(() => expect(x.disabled).toBe(false));
  });

  it('unreadablePhotoSaysWhy', async () => {
    const { container } = await start([photo(1), photo(2)]);
    const img = (await screen.findByAltText('p2.jpg')) as HTMLImageElement;
    listPhotos.mockResolvedValue([photo(1), { ...photo(2), problem: 'damaged' }]);
    await fireEvent.error(img);
    expect(await screen.findByText(copy.photoProblem.damaged)).toBeTruthy();
    expect(screen.queryByAltText('p2.jpg')).toBeNull();
    // It can still be taken out of the list, and it does not count in the meter.
    expect(screen.getByRole('button', { name: copy.addPhotos.remove('p2.jpg') })).toBeTruthy();
    expect(screen.getByText('10 x 10: 1 photo')).toBeTruthy();
    assertPlainText(container);
  });

  it('noBannedWordsRendered', async () => {
    const { container } = await start([photo(1), photo(2, 'b.jpg', 20, 20)], 1);
    assertPlainText(container);
    for (const text of [
      ...Object.values(copy.addPhotos),
      ...Object.values(copy.addPhotos.verdict).map((v) => (typeof v === 'function' ? v(3) : v)),
      copy.addPhotos.sizeLabel(6000, 4000, 3),
    ]) {
      if (typeof text === 'string') assertPlainText(Object.assign(document.createElement('p'), { textContent: text }));
    }
  });
});
