import { describe, expect, it } from 'vitest';
import { NOTHING_SELECTED, select } from './selection';

const plain = { toggle: false, range: false };
const order = [1, 2, 3, 4, 5, 6];

describe('select', () => {
  it('plainClickSelectsOne', () => {
    const one = select({ ids: [2, 3], anchor: 2 }, 5, order, plain);
    expect(one).toEqual({ ids: [5], anchor: 5 });
  });

  it('toggleAddsAndRemoves', () => {
    const added = select({ ids: [2], anchor: 2 }, 4, order, { toggle: true, range: false });
    expect(added.ids).toEqual([2, 4]);
    const removed = select(added, 2, order, { toggle: true, range: false });
    expect(removed.ids).toEqual([4]);
  });

  it('rangeFromTheAnchorAcrossRows', () => {
    const start = select(NOTHING_SELECTED, 5, order, plain);
    expect(select(start, 2, order, { toggle: false, range: true }).ids).toEqual([2, 3, 4, 5]);
    expect(select(start, 6, order, { toggle: false, range: true })).toEqual({ ids: [5, 6], anchor: 5 });
  });

  it('rangeWithoutAnchorSelectsOne', () => {
    expect(select(NOTHING_SELECTED, 3, order, { toggle: false, range: true })).toEqual({ ids: [3], anchor: 3 });
  });
});
