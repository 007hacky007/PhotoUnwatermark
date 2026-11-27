import { describe, expect, it } from 'vitest';
import { andThen, apply, scaleAbout, turnAbout, type Pt } from './affine';
import { boxFor, gesture, hit, turnHandle } from './moveBox';

const plain = boxFor({ x: 100, y: 50, w: 40, h: 20 }, { a: 1, b: 0, c: 0, d: 0, e: 1, f: 0 });
const near = (p: Pt, x: number, y: number) => {
  expect(p[0]).toBeCloseTo(x, 9);
  expect(p[1]).toBeCloseTo(y, 9);
};

describe('moveBox', () => {
  it('insideDragShifts', () => {
    const d = gesture('inside', plain, [110, 55], [118, 49], false);
    near(apply(d, 100, 50), 108, 44);
    near(apply(d, 0, 0), 8, -6);
  });

  it('cornerKeepsProportions', () => {
    // The se corner (140, 70) dragged to twice the diagonal from nw (100, 50): (180, 90).
    const d = gesture('se', plain, [140, 70], [180, 90], false);
    near(apply(d, 100, 50), 100, 50);
    near(apply(d, 140, 70), 180, 90);
    expect(d.a).toBeCloseTo(2, 9);
    expect(d.e).toBeCloseTo(2, 9);
    // Dragging sideways only: one ratio from the projection on the diagonal.
    const e = gesture('se', plain, [140, 70], [180, 70], false);
    expect(e.a).toBeCloseTo(e.e, 9);
    expect(e.a).toBeGreaterThan(1);
  });

  it('shiftCornerStretches', () => {
    const d = gesture('se', plain, [140, 70], [180, 70], true);
    expect(d.a).toBeCloseTo(2, 9);
    expect(d.e).toBeCloseTo(1, 9);
    near(apply(d, 100, 50), 100, 50);
    // A corner other than se keeps its opposite one still.
    const n = gesture('nw', plain, [100, 50], [120, 50], true);
    near(apply(n, 140, 70), 140, 70);
    expect(n.a).toBeCloseTo(0.5, 9);
  });

  it('cornerOfATurnedBoxScalesAlongItsOwnAxes', () => {
    const turned = boxFor({ x: 0, y: 0, w: 40, h: 20 }, turnAbout(Math.PI / 2, 20, 10));
    const [nw, , se] = turned.corners;
    const to: Pt = [se[0] + (se[0] - nw[0]), se[1] + (se[1] - nw[1])];
    const d = gesture('se', turned, se, to, false);
    near(apply(d, ...nw), nw[0], nw[1]);
    near(apply(d, ...se), to[0], to[1]);
    const free = gesture('se', turned, se, to, true);
    near(apply(free, ...se), to[0], to[1]);
  });

  it('turnHandleTurnsAboutTheCentre', () => {
    const centre: Pt = [120, 60];
    const from = turnHandle(plain, 10);
    near(from, 120, 50 - 30);
    const d = gesture('turn', plain, from, [centre[0] + 30, centre[1]], false);
    near(apply(d, ...centre), 120, 60);
    near(apply(d, 100, 50), 130, 40);
    near(apply(d, 140, 50), 130, 80);
  });

  it('scaleNeverFlips', () => {
    const d = gesture('se', plain, [140, 70], [60, 10], false);
    expect(d.a).toBeCloseTo(0.05, 9);
    expect(d.e).toBeCloseTo(0.05, 9);
    const f = gesture('se', plain, [140, 70], [60, 10], true);
    expect(f.a).toBeCloseTo(0.05, 9);
    expect(f.e).toBeCloseTo(0.05, 9);
    near(apply(f, 100, 50), 100, 50);
  });

  it('hitFindsHandlesOfATurnedBox', () => {
    const m = andThen(scaleAbout(1, 1, 0, 0), turnAbout(Math.PI / 6, 120, 60));
    const box = boxFor({ x: 100, y: 50, w: 40, h: 20 }, m);
    const tol = 4;
    box.corners.forEach((c, i) => {
      expect(hit(box, [c[0] + 1, c[1] - 1], tol)).toBe(['nw', 'ne', 'se', 'sw'][i]);
    });
    near(apply(m, 120, 60), 120, 60);
    expect(hit(box, [120, 60], tol)).toBe('inside');
    const t = turnHandle(box, tol);
    expect(hit(box, [t[0] + 1, t[1] + 1], tol)).toBe('turn');
    // The handle sits above the top edge as the box is turned (up rotated 30 degrees clockwise).
    const mid: Pt = [(box.corners[0][0] + box.corners[1][0]) / 2, (box.corners[0][1] + box.corners[1][1]) / 2];
    near(t, mid[0] + 12 * Math.sin(Math.PI / 6), mid[1] - 12 * Math.cos(Math.PI / 6));
    expect(hit(box, [400, 400], tol)).toBeNull();
    // Beside the corner of the turned box is outside it, though inside its unturned bounds.
    expect(hit(box, [141, 51], tol)).toBeNull();
  });
});
