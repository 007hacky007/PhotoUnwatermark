import { describe, expect, it } from 'vitest';
import { sizeMeter } from './sizes';
import type { PhotoInfo } from './types';

let next = 1;
const many = (n: number, width = 6000, height = 4000, problem?: 'gone' | 'damaged'): PhotoInfo[] =>
  Array.from({ length: n }, () => ({ id: next++, name: `p${next}.jpg`, folder: '/x', width, height, problem }));

describe('size meter', () => {
  it('verdictsAtTheThresholds', () => {
    const at = (n: number) => sizeMeter(many(n))[0];
    expect(at(2)).toMatchObject({ verdict: 'tooFew', more: 1 });
    expect(at(3)).toMatchObject({ verdict: 'start', more: 5 });
    expect(at(7)).toMatchObject({ verdict: 'start', more: 1 });
    expect(at(8)).toMatchObject({ verdict: 'good' });
    expect(at(11)).toMatchObject({ verdict: 'good' });
    expect(at(12)).toMatchObject({ verdict: 'veryGood', more: 0, fraction: 1 });
    expect(at(30).fraction).toBe(1);
    expect(at(3).fraction).toBeCloseTo(0.25);
  });

  it('largestSizeFirst', () => {
    const lines = sizeMeter([...many(2, 100, 50), ...many(5, 200, 100), ...many(2, 300, 150)]);
    expect(lines.map((l) => [l.width, l.height, l.count])).toEqual([
      [200, 100, 5],
      [100, 50, 2],
      [300, 150, 2],
    ]);
  });

  it('photosThatCannotBeOpenedDoNotCount', () => {
    const lines = sizeMeter([...many(3), ...many(4, 6000, 4000, 'damaged'), ...many(2, 10, 10, 'gone')]);
    expect(lines).toHaveLength(1);
    expect(lines[0].count).toBe(3);
  });

  it('uprightSizesAsGiven', () => {
    const lines = sizeMeter([...many(1, 4000, 6000), ...many(1, 6000, 4000)]);
    expect(lines.map((l) => [l.width, l.height])).toEqual([
      [4000, 6000],
      [6000, 4000],
    ]);
  });

  it('noPhotosNoLines', () => {
    expect(sizeMeter([])).toEqual([]);
  });
});
