import { describe, expect, it } from 'vitest';
import { DRAG_START_PX, DragTracker, targetAt } from './drag';

describe('DragTracker', () => {
  it('aSmallMoveIsAClick', () => {
    const t = new DragTracker();
    t.down(1, [10, 10], { ids: [], anchor: null });
    expect(t.move([10 + DRAG_START_PX - 1, 10])).toBe(false);
    expect(t.up()).toBeNull();
  });

  it('dragCarriesTheSelection', () => {
    const t = new DragTracker();
    t.down(2, [10, 10], { ids: [2, 3], anchor: 2 });
    expect(t.move([10, 10 + DRAG_START_PX])).toBe(true);
    expect(t.move([10, 10])).toBe(true);
    expect(t.up()).toEqual([2, 3]);
    expect(t.up()).toBeNull();
  });

  it('dragOfAnUnselectedThumbCarriesOnlyIt', () => {
    const t = new DragTracker();
    t.down(7, [0, 0], { ids: [2, 3], anchor: 2 });
    t.move([20, 0]);
    expect(t.up()).toEqual([7]);
  });
});

describe('targetAt', () => {
  const rows = [
    { to: { group: 1 }, rect: { left: 0, top: 0, right: 100, bottom: 50 } },
    { to: 'notGrouped' as const, rect: { left: 0, top: 60, right: 100, bottom: 110 } },
    { to: 'newGroup' as const, rect: { left: 0, top: 120, right: 100, bottom: 170 } },
  ];

  it('targetAtFindsTheRow', () => {
    expect(targetAt(rows, [5, 5])).toEqual({ group: 1 });
    expect(targetAt(rows, [50, 80])).toBe('notGrouped');
    expect(targetAt(rows, [50, 150])).toBe('newGroup');
    expect(targetAt(rows, [50, 55])).toBeNull();
    expect(targetAt(rows, [500, 5])).toBeNull();
  });
});
