// Spots in TypeScript: the same affine map the backend keeps. (x, y) goes to
// (a x + b y + c, d x + e y + f). For SVG drawing the matrix is `matrix(a d b e c f)`.

import type { Spot } from '../types';
import type { Rect } from './paint';

export type Pt = [number, number];

export const IDENTITY_SPOT: Spot = { a: 1, b: 0, c: 0, d: 0, e: 1, f: 0 };

export function apply(m: Spot, x: number, y: number): Pt {
  return [m.a * x + m.b * y + m.c, m.d * x + m.e * y + m.f];
}

/** One map that applies `m` first, then `n`. (Not named `then`: a module that exports `then` is a thenable and hangs `import()`.) */
export function andThen(m: Spot, n: Spot): Spot {
  return {
    a: n.a * m.a + n.b * m.d,
    b: n.a * m.b + n.b * m.e,
    c: n.a * m.c + n.b * m.f + n.c,
    d: n.d * m.a + n.e * m.d,
    e: n.d * m.b + n.e * m.e,
    f: n.d * m.c + n.e * m.f + n.f,
  };
}

/** The map that undoes `m`, or null when `m` flattens the plane (or is not a finite map). */
export function invert(m: Spot): Spot | null {
  const det = m.a * m.e - m.b * m.d;
  if (!Number.isFinite(det) || Math.abs(det) < 1e-12) return null;
  const a = m.e / det;
  const b = -m.b / det;
  const d = -m.d / det;
  const e = m.a / det;
  return { a, b, c: -(a * m.c + b * m.f), d, e, f: -(d * m.c + e * m.f) };
}

export function shift(dx: number, dy: number): Spot {
  return { a: 1, b: 0, c: dx, d: 0, e: 1, f: dy };
}

/** Scales by (sx, sy) about the point (cx, cy), which stays where it is. */
export function scaleAbout(sx: number, sy: number, cx: number, cy: number): Spot {
  return { a: sx, b: 0, c: cx - sx * cx, d: 0, e: sy, f: cy - sy * cy };
}

/** Turns by `radians` about (cx, cy); positive is clockwise on a screen (y down). */
export function turnAbout(radians: number, cx: number, cy: number): Spot {
  const cos = Math.cos(radians);
  const sin = Math.sin(radians);
  return { a: cos, b: -sin, c: cx - cos * cx + sin * cy, d: sin, e: cos, f: cy - sin * cx - cos * cy };
}

/** The corners of `r` carried through `m`, in the order nw, ne, se, sw. */
export function corners(r: Rect, m: Spot): [Pt, Pt, Pt, Pt] {
  return [
    apply(m, r.x, r.y),
    apply(m, r.x + r.w, r.y),
    apply(m, r.x + r.w, r.y + r.h),
    apply(m, r.x, r.y + r.h),
  ];
}
