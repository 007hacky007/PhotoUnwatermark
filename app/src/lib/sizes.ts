// How many photos of each size the person has added, and whether that is enough to compare
// them. Photos are compared only with photos of the same (upright) size.

import type { PhotoInfo } from './types';

export interface SizeLine {
  width: number;
  height: number;
  count: number;
  verdict: 'tooFew' | 'start' | 'good' | 'veryGood';
  /** Photos still to add for the next step up (0 from 'veryGood'). */
  more: number;
  /** 0 to 1, for the meter. */
  fraction: number;
}

const START = 3;
const GOOD = 8;
const VERY_GOOD = 12;

function verdictOf(count: number): Pick<SizeLine, 'verdict' | 'more'> {
  if (count < START) return { verdict: 'tooFew', more: START - count };
  if (count < GOOD) return { verdict: 'start', more: GOOD - count };
  if (count < VERY_GOOD) return { verdict: 'good', more: VERY_GOOD - count };
  return { verdict: 'veryGood', more: 0 };
}

/** One line per size, the most photos first (a tie keeps the order the sizes first appear in). */
export function sizeMeter(photos: PhotoInfo[]): SizeLine[] {
  const sizes = new Map<string, SizeLine>();
  for (const p of photos) {
    if (p.problem) continue;
    const key = `${p.width}x${p.height}`;
    const line = sizes.get(key);
    if (line) line.count++;
    else sizes.set(key, { width: p.width, height: p.height, count: 1, verdict: 'tooFew', more: 0, fraction: 0 });
  }
  const lines = [...sizes.values()];
  for (const line of lines) {
    Object.assign(line, verdictOf(line.count));
    line.fraction = Math.min(1, line.count / VERY_GOOD);
  }
  // Array.prototype.sort is stable.
  return lines.sort((a, b) => b.count - a.count);
}
