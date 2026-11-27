import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { BoardGroup, BoardPhoto, BoardState } from '../types';
import { arrivals, Refresher } from './live';

const photo = (id: number): BoardPhoto => ({
  id,
  unsure: false,
  likely: false,
  moved: false,
  picked: true,
  spot: { a: 1, b: 0, c: 0, d: 0, e: 1, f: 0 },
});
const group = (number: number, ids: number[]): BoardGroup => ({
  number,
  savedName: null,
  edited: false,
  hasDrawing: true,
  canSave: false,
  likely: 0,
  frame: { width: 10, height: 10 },
  photos: ids.map(photo),
});
const state = (groups: BoardGroup[], over: Partial<BoardState> = {}): BoardState => ({
  groups,
  notGrouped: [],
  stillLooking: [],
  unreadable: [],
  current: null,
  canUndo: false,
  unsure: 0,
  noDrawing: [],
  finding: true,
  revision: 0,
  ...over,
});

describe('arrivals', () => {
  it('arrivalsFindNewGroupsAndPhotos', () => {
    const prev = state([group(1, [1, 2])], { notGrouped: [3, 4] });
    const next = state([group(1, [1, 2, 3]), group(2, [4, 5])]);
    expect(arrivals(prev, next)).toEqual({ groups: [2], photos: [3, 4, 5] });
  });

  it('firstStateHasNoArrivals', () => {
    expect(arrivals(null, state([group(1, [1])]))).toEqual({ groups: [], photos: [] });
  });
});

describe('Refresher', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('refresherLoadsAtMostOncePerWait', async () => {
    const load = vi.fn(async () => state([]));
    const apply = vi.fn();
    const r = new Refresher(load, apply, 250);
    for (let i = 0; i < 10; i++) {
      r.want(i);
      await vi.advanceTimersByTimeAsync(20);
    }
    expect(load).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(300);
    expect(load).toHaveBeenCalledTimes(2);
    expect(apply).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(1000);
    expect(load).toHaveBeenCalledTimes(2);
  });

  it('refresherDropsOldAnswers', async () => {
    const answers: ((s: BoardState) => void)[] = [];
    const load = vi.fn(() => new Promise<BoardState>((resolve) => answers.push(resolve)));
    const apply = vi.fn();
    const r = new Refresher(load, apply, 250);
    r.want(1);
    await vi.advanceTimersByTimeAsync(300);
    r.want(2);
    expect(load).toHaveBeenCalledTimes(2);
    answers[1](state([], { revision: 2 }));
    await vi.advanceTimersByTimeAsync(0);
    answers[0](state([], { revision: 1 }));
    await vi.advanceTimersByTimeAsync(0);
    expect(apply).toHaveBeenCalledTimes(1);
    expect(apply.mock.calls[0][0].revision).toBe(2);
  });
});
