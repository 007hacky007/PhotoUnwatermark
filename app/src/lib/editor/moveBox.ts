// The move box: the box around a group's drawing as it sits on one photo, with four corner
// handles to resize it and a round handle above the top edge to turn it. All points are in
// the photo's edit pixels. A gesture is the change to apply on top of the photo's current spot
// (`andThen(current, change)`).

import type { Spot } from '../types';
import { andThen, apply, corners, IDENTITY_SPOT, invert, scaleAbout, shift, turnAbout, type Pt } from './affine';
import type { Rect } from './paint';

export type Handle = 'inside' | 'nw' | 'ne' | 'se' | 'sw' | 'turn';

export interface Box {
  /** nw, ne, se, sw of the drawing's box (they turn with it). */
  corners: [Pt, Pt, Pt, Pt];
}

/** No corner ever shrinks the box below this share of its size (so it never flips). */
const MIN_RATIO = 0.05;

const CORNERS = ['nw', 'ne', 'se', 'sw'] as const;

/** The box of `bounds` (the drawing's box at its frame) shown through `m`. */
export function boxFor(bounds: Rect, m: Spot): Box {
  return { corners: corners(bounds, m) };
}

const centreOf = (box: Box): Pt => {
  const [nw, , se] = box.corners;
  const [, ne, , sw] = box.corners;
  return [(nw[0] + ne[0] + se[0] + sw[0]) / 4, (nw[1] + ne[1] + se[1] + sw[1]) / 4];
};

/** Where the round turn handle sits: `tolerance x 3` outside the middle of the top edge, along the box's own up direction. */
export function turnHandle(box: Box, tolerance: number): Pt {
  const [nw, ne] = box.corners;
  const mid: Pt = [(nw[0] + ne[0]) / 2, (nw[1] + ne[1]) / 2];
  const ex = ne[0] - nw[0];
  const ey = ne[1] - nw[1];
  const len = Math.hypot(ex, ey) || 1;
  let nx = ey / len;
  let ny = -ex / len;
  // Up is away from the box, also when a mirrored spot swapped the corners.
  const c = centreOf(box);
  if (nx * (mid[0] - c[0]) + ny * (mid[1] - c[1]) < 0) {
    nx = -nx;
    ny = -ny;
  }
  return [mid[0] + nx * tolerance * 3, mid[1] + ny * tolerance * 3];
}

/** True when `p` is inside the four-sided box. */
function inside(box: Box, p: Pt): boolean {
  let sign = 0;
  for (let i = 0; i < 4; i++) {
    const a = box.corners[i];
    const b = box.corners[(i + 1) % 4];
    const cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    if (cross === 0) continue;
    if (sign === 0) sign = Math.sign(cross);
    else if (Math.sign(cross) !== sign) return false;
  }
  return true;
}

/** What the point `p` grabs: the turn handle, a corner (within `tolerance`), the inside, or nothing. */
export function hit(box: Box, p: Pt, tolerance: number): Handle | null {
  const t = turnHandle(box, tolerance);
  if (Math.hypot(p[0] - t[0], p[1] - t[1]) <= tolerance) return 'turn';
  let best: Handle | null = null;
  let bestDistance = tolerance;
  box.corners.forEach((c, i) => {
    const d = Math.hypot(p[0] - c[0], p[1] - c[1]);
    if (d <= bestDistance) {
      best = CORNERS[i];
      bestDistance = d;
    }
  });
  if (best) return best;
  return inside(box, p) ? 'inside' : null;
}

/**
 * The change a drag from `from` to `to` makes. Inside shifts. A corner scales the box about
 * the opposite corner along the box's own axes: by one ratio (the drag's projection on the
 * diagonal, so the proportions stay) unless `free`, which stretches each axis by its own ratio.
 * No ratio goes below 0.05, so the box never flips. The turn handle turns about the box centre
 * by the angle between `from` and `to`.
 */
export function gesture(handle: Handle, box: Box, from: Pt, to: Pt, free: boolean): Spot {
  const dx = to[0] - from[0];
  const dy = to[1] - from[1];
  if (handle === 'inside') return shift(dx, dy);
  if (handle === 'turn') {
    const c = centreOf(box);
    const angle = Math.atan2(to[1] - c[1], to[0] - c[0]) - Math.atan2(from[1] - c[1], from[0] - c[0]);
    return turnAbout(angle, c[0], c[1]);
  }
  const [nw, ne, , sw] = box.corners;
  // The box's own axes: (s, t) in 0..1 is the point nw + s (ne - nw) + t (sw - nw).
  const toPhoto: Spot = { a: ne[0] - nw[0], b: sw[0] - nw[0], c: nw[0], d: ne[1] - nw[1], e: sw[1] - nw[1], f: nw[1] };
  const toBox = invert(toPhoto);
  if (!toBox) return IDENTITY_SPOT;
  const index = CORNERS.indexOf(handle);
  const grabbed = box.corners[index];
  const opposite = box.corners[(index + 2) % 4];
  const [os, ot] = apply(toBox, opposite[0], opposite[1]);
  let sx: number;
  let sy: number;
  if (free) {
    const [gs, gt] = apply(toBox, grabbed[0], grabbed[1]);
    const [ms, mt] = apply(toBox, grabbed[0] + dx, grabbed[1] + dy);
    sx = (ms - os) / (gs - os);
    sy = (mt - ot) / (gt - ot);
  } else {
    const vx = grabbed[0] - opposite[0];
    const vy = grabbed[1] - opposite[1];
    sx = sy = ((grabbed[0] + dx - opposite[0]) * vx + (grabbed[1] + dy - opposite[1]) * vy) / (vx * vx + vy * vy);
  }
  sx = Math.max(MIN_RATIO, Number.isFinite(sx) ? sx : 1);
  sy = Math.max(MIN_RATIO, Number.isFinite(sy) ? sy : 1);
  return andThen(andThen(toBox, scaleAbout(sx, sy, os, ot)), toPhoto);
}
