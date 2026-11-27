import { describe, expect, it } from 'vitest';
import type { Spot } from '../types';
import { andThen, apply, corners, IDENTITY_SPOT, invert, scaleAbout, shift, turnAbout } from './affine';

const near = (p: [number, number], x: number, y: number) => {
  expect(p[0]).toBeCloseTo(x, 9);
  expect(p[1]).toBeCloseTo(y, 9);
};

describe('affine', () => {
  it('fieldMeaningIsPinned', () => {
    const m: Spot = { a: 2, b: 3, c: 5, d: 7, e: 11, f: 13 };
    expect(apply(m, 1, 1)).toEqual([10, 31]);
    expect(apply(IDENTITY_SPOT, 4, 9)).toEqual([4, 9]);
  });

  it('thenAppliesLeftFirst', () => {
    const m = shift(10, 0);
    const n = scaleAbout(2, 2, 0, 0);
    near(apply(andThen(m, n), 1, 1), 22, 2);
    near(apply(andThen(n, m), 1, 1), 12, 2);
    const k: Spot = { a: 2, b: 3, c: 5, d: 7, e: 11, f: 13 };
    const direct = apply(n, ...apply(k, 1, 2));
    near(apply(andThen(k, n), 1, 2), direct[0], direct[1]);
  });

  it('invertRoundTrips', () => {
    const m = andThen(turnAbout(0.7, 30, 20), andThen(scaleAbout(1.5, 0.8, 5, 6), shift(-9, 4)));
    const inv = invert(m)!;
    near(apply(inv, ...apply(m, 12, 34)), 12, 34);
    near(apply(m, ...apply(inv, -3, 8)), -3, 8);
    expect(invert({ a: 1, b: 2, c: 0, d: 2, e: 4, f: 0 })).toBeNull();
  });

  it('turnAboutKeepsTheCentre', () => {
    near(apply(turnAbout(1.1, 40, 25), 40, 25), 40, 25);
    near(apply(turnAbout(Math.PI / 2, 0, 0), 1, 0), 0, 1);
  });

  it('cornersOfATurnedBox', () => {
    const c = corners({ x: 0, y: 0, w: 20, h: 10 }, turnAbout(Math.PI / 2, 10, 5));
    // A quarter turn about the centre: nw goes to where ne was, as a tall box.
    near(c[0], 15, -5);
    near(c[1], 15, 15);
    near(c[2], 5, 15);
    near(c[3], 5, -5);
  });
});
