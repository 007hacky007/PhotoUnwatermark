import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../lib/api', () => ({
  boardState: vi.fn(),
  listPhotos: vi.fn(),
  setPicked: vi.fn(),
  imageUrl: vi.fn((route: string, id: number | string) => `puw://${route}/${id}`),
}));

import * as api from '../lib/api';
import { copy } from '../lib/copy';
import { createWizard } from '../lib/wizard.svelte';
import Choose from '../screens/Choose.svelte';
import { bp, group, info, state } from './boardHelpers';
import { assertPlainText } from './plainText';

const boardState = vi.mocked(api.boardState);
const listPhotos = vi.mocked(api.listPhotos);
const setPicked = vi.mocked(api.setPicked);

/** Group 1 (photos 1 to 3, saved as Logo), group 2 (photo 4), photos 5 and 6 in no group. */
const basic = () =>
  state({
    groups: [group(1, [bp(1), bp(2), bp(3)], { savedName: 'Logo' }), group(2, [bp(4)])],
    notGrouped: [5, 6],
  });

async function show(board = basic()) {
  boardState.mockResolvedValue(board);
  const wizard = createWizard();
  wizard.go('add');
  wizard.go('board');
  wizard.go('choose');
  const view = render(Choose, { wizard });
  await screen.findByRole('button', { name: copy.choose.pickOne('p1.jpg') });
  return { wizard, ...view };
}

const block = (n: number, saved?: string) => screen.getByRole('region', { name: copy.board.groupLabel(n, saved) });
const thumb = (id: number) => screen.getByRole('button', { name: copy.choose.pickOne(`p${id}.jpg`) });

beforeEach(() => {
  vi.resetAllMocks();
  vi.mocked(api.imageUrl).mockImplementation((route, id) => `puw://${route}/${id}`);
  listPhotos.mockResolvedValue([1, 2, 3, 4, 5, 6].map((id) => info(id)));
  setPicked.mockResolvedValue();
});

describe('Choose', () => {
  it('everyPhotoPickedAtFirst', async () => {
    await show();
    expect(screen.getByRole('heading', { name: copy.choose.heading })).toBeTruthy();
    expect(screen.getByText(copy.choose.intro)).toBeTruthy();
    expect(within(block(1, 'Logo')).getByText(copy.choose.picked(3, 3))).toBeTruthy();
    expect(within(block(2)).getByText(copy.choose.picked(1, 1))).toBeTruthy();
    for (const id of [1, 2, 3, 4]) expect(thumb(id).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('button', { name: copy.choose.clean(4) })).toBeTruthy();
  });

  it('showsPicksAsLeft', async () => {
    await show(state({ groups: [group(1, [bp(1), bp(2, { picked: false })])] }));
    expect(thumb(2).getAttribute('aria-pressed')).toBe('false');
    expect(screen.getByRole('button', { name: copy.choose.clean(1) })).toBeTruthy();
  });

  it('pickNoneAndAll', async () => {
    await show();
    await fireEvent.click(within(block(1, 'Logo')).getByRole('button', { name: copy.choose.pickNone }));
    expect(setPicked).toHaveBeenCalledWith([1, 2, 3], false);
    expect(within(block(1, 'Logo')).getByText(copy.choose.picked(0, 3))).toBeTruthy();
    for (const id of [1, 2, 3]) expect(thumb(id).getAttribute('aria-pressed')).toBe('false');
    expect(thumb(4).getAttribute('aria-pressed')).toBe('true');
    expect(screen.getByRole('button', { name: copy.choose.clean(1) })).toBeTruthy();
    await fireEvent.click(within(block(1, 'Logo')).getByRole('button', { name: copy.choose.pickAll }));
    expect(setPicked).toHaveBeenLastCalledWith([1, 2, 3], true);
    expect(within(block(1, 'Logo')).getByText(copy.choose.picked(3, 3))).toBeTruthy();
  });

  it('toggleOne', async () => {
    await show();
    await fireEvent.click(thumb(2));
    expect(setPicked).toHaveBeenLastCalledWith([2], false);
    expect(thumb(2).getAttribute('aria-pressed')).toBe('false');
    expect(thumb(2).className).toContain('faded');
    expect(within(block(1, 'Logo')).getByText(copy.choose.picked(2, 3))).toBeTruthy();
    await fireEvent.click(thumb(2));
    expect(setPicked).toHaveBeenLastCalledWith([2], true);
    expect(thumb(2).getAttribute('aria-pressed')).toBe('true');
  });

  it('failedPickSaysSoAndShowsTheApp', async () => {
    await show();
    setPicked.mockRejectedValueOnce({ message: '', details: '' });
    await fireEvent.click(thumb(1));
    expect(await screen.findByText(copy.choose.pickFailed)).toBeTruthy();
    await waitFor(() => expect(thumb(1).getAttribute('aria-pressed')).toBe('true'));
  });

  it('notGroupedLine', async () => {
    await show();
    expect(screen.getByText(copy.choose.notGrouped(2))).toBeTruthy();
  });

  it('noNotGroupedLineWithoutThem', async () => {
    await show(state({ groups: [group(1, [bp(1)])] }));
    expect(screen.queryByText(/Not grouped/)).toBeNull();
    expect(screen.queryByText(/Could not be read/)).toBeNull();
  });

  it('unreadablePhotosAreCountedToo', async () => {
    // The board lists them at the end of Not grouped: every photo of the set is counted here.
    await show(state({ ...basic(), unreadable: [7, 8, 9] }));
    expect(screen.getByText(copy.choose.notGrouped(2))).toBeTruthy();
    expect(screen.getByText(copy.choose.unreadable(3))).toBeTruthy();
    expect(copy.choose.unreadable(1)).toBe('Could not be read: 1 photo, not cleaned.');
  });

  it('cleanButtonCountsAndDisablesAtZero', async () => {
    const { wizard } = await show();
    for (const n of [1, 2]) {
      await fireEvent.click(within(block(n, n === 1 ? 'Logo' : undefined)).getByRole('button', { name: copy.choose.pickNone }));
    }
    const clean = screen.getByRole('button', { name: copy.choose.clean(0) }) as HTMLButtonElement;
    expect(clean.disabled).toBe(true);
    await fireEvent.click(thumb(4));
    const one = screen.getByRole('button', { name: copy.choose.clean(1) }) as HTMLButtonElement;
    expect(one.disabled).toBe(false);
    await fireEvent.click(one);
    expect(wizard.screen).toBe('remove');
  });

  it('backKeepsTheChoices', async () => {
    const { wizard, unmount } = await show();
    await fireEvent.click(thumb(3));
    await fireEvent.click(screen.getByRole('button', { name: copy.common.back }));
    expect(wizard.screen).toBe('board');
    expect(setPicked).toHaveBeenCalledTimes(1);
    unmount();
    // The app keeps the picks: the next visit shows them as left.
    boardState.mockResolvedValue(state({ groups: [group(1, [bp(1), bp(2), bp(3, { picked: false })])] }));
    render(Choose, { wizard });
    await screen.findByRole('button', { name: copy.choose.pickOne('p1.jpg') });
    expect(thumb(3).getAttribute('aria-pressed')).toBe('false');
  });

  it('groupsWithoutPhotosHaveNoBlock', async () => {
    await show(state({ groups: [group(1, [bp(1)]), group(2, [])] }));
    expect(screen.queryByRole('region', { name: copy.board.groupLabel(2) })).toBeNull();
  });

  it('noBannedWordsRendered', async () => {
    const { container } = await show();
    await fireEvent.click(thumb(1));
    assertPlainText(container);
  });
});
