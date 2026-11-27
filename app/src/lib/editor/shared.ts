// A group's one drawing. It is kept at the frame's edit size; every photo shows it through that
// photo's spot (drawing pixels to photo pixels), and a stroke on a photo is carried back into
// it through the same spot.

import type { Spot, StripPlacement } from '../types';
import { apply, invert } from './affine';
import { History } from './history';
import type { Area, Rect } from './paint';

/** The placement of the reference photo on itself. */
export const IDENTITY: StripPlacement = { status: 'found', scaleX: 1, scaleY: 1, dx: 0, dy: 0 };

/** Undo and redo of a drawing kept outside the editor. */
export interface OuterHistory {
  canUndo(): boolean;
  canRedo(): boolean;
  undo(): void;
  redo(): void;
}

/** The spot a step 2 placement stands for, or null when it maps the drawing nowhere (not found, or broken). */
export function fromPlacement(p: StripPlacement): Spot | null {
  const ok =
    p.status !== 'notFound' &&
    p.scaleX > 0 &&
    p.scaleY > 0 &&
    Number.isFinite(p.scaleX) &&
    Number.isFinite(p.scaleY) &&
    Number.isFinite(p.dx) &&
    Number.isFinite(p.dy);
  return ok ? { a: p.scaleX, b: 0, c: p.dx, d: 0, e: p.scaleY, f: p.dy } : null;
}

/** The bounding box of the four corners of the box (l, t, r, b) mapped through `m`, clipped to w x h and grown by `grow`. */
function mappedBox(m: Spot, l: number, t: number, r: number, b: number, w: number, h: number, grow: number) {
  const pts = [apply(m, l, t), apply(m, r, t), apply(m, r, b), apply(m, l, b)];
  const x0 = Math.max(0, Math.floor(Math.min(...pts.map((p) => p[0]))) - grow);
  const y0 = Math.max(0, Math.floor(Math.min(...pts.map((p) => p[1]))) - grow);
  const x1 = Math.min(w, Math.ceil(Math.max(...pts.map((p) => p[0]))) + grow);
  const y1 = Math.min(h, Math.ceil(Math.max(...pts.map((p) => p[1]))) + grow);
  return { x0, y0, x1, y1 };
}

/** The group's one drawing, at the frame's edit size, with its own undo history. */
export class SharedDrawing {
  readonly area: Area;
  private readonly history = new History();
  private changes = 0;

  constructor(area: Area) {
    this.area = area;
    this.history.reset(area);
  }

  /** Grows with every change, undo and redo. */
  get revision(): number {
    return this.changes;
  }

  canUndo(): boolean {
    return this.history.canUndo;
  }

  canRedo(): boolean {
    return this.history.canRedo;
  }

  /** The box around everything drawn, or null for an empty drawing. */
  bounds(): Rect | null {
    const a = this.area;
    let x0 = a.w;
    let y0 = a.h;
    let x1 = -1;
    let y1 = -1;
    for (let y = 0; y < a.h; y++) {
      const row = y * a.w;
      for (let x = 0; x < a.w; x++) {
        if (a.data[row + x] === 0) continue;
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        y1 = y;
      }
    }
    return x1 < 0 ? null : { x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1 };
  }

  /**
   * The drawing as it shows on a `w` x `h` photo whose spot is `m` (drawing pixels to photo
   * pixels): each pixel centre of the view is mapped back into the drawing and takes the pixel
   * it lands in (0 outside the drawing). Empty for a null or flattening spot.
   */
  viewOn(m: Spot | null, w: number, h: number): Area {
    const data = new Uint8Array(w * h);
    const inv = m && invert(m);
    if (!inv) return { w, h, data };
    const a = this.area;
    for (let v = 0; v < h; v++) {
      const to = v * w;
      for (let u = 0; u < w; u++) {
        const [px, py] = apply(inv, u + 0.5, v + 0.5);
        const x = Math.floor(px);
        const y = Math.floor(py);
        if (x >= 0 && x < a.w && y >= 0 && y < a.h) data[to + u] = a.data[y * a.w + x];
      }
    }
    return { w, h, data };
  }

  /**
   * Carries the part `dirty` of `view` (shown with spot `m`) back into the drawing as one undo
   * step: each drawing pixel whose centre lands inside `dirty` takes the view's value there,
   * and nothing else changes. False when nothing changed or `m` cannot be undone.
   */
  carryBack(m: Spot, view: Area, dirty: Rect): boolean {
    const inv = invert(m);
    if (!inv) return false;
    const l = Math.max(0, dirty.x);
    const t = Math.max(0, dirty.y);
    const r = Math.min(view.w, dirty.x + dirty.w);
    const b = Math.min(view.h, dirty.y + dirty.h);
    if (r <= l || b <= t) return false;
    const a = this.area;
    // The corners of `dirty` in the drawing: their box, clipped to it and grown by a pixel.
    const { x0, y0, x1, y1 } = mappedBox(inv, l, t, r, b, a.w, a.h, 1);
    if (x1 <= x0 || y1 <= y0) return false;
    this.history.begin(a);
    let changed = false;
    for (let y = y0; y < y1; y++) {
      for (let x = x0; x < x1; x++) {
        const [px, py] = apply(m, x + 0.5, y + 0.5);
        const u = Math.floor(px);
        const v = Math.floor(py);
        if (u < l || u >= r || v < t || v >= b) continue;
        const value = view.data[v * view.w + u] !== 0 ? 255 : 0;
        const at = y * a.w + x;
        if (a.data[at] !== value) {
          a.data[at] = value;
          changed = true;
        }
      }
    }
    if (!changed) return false;
    this.history.commit(a, { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
    this.changes++;
    return true;
  }

  /**
   * Adds `source` to the drawing (a union, as one undo step); `m` maps source pixels to drawing
   * pixels. False when that adds nothing, or when `m` cannot be undone.
   */
  paste(source: Area, m: Spot): boolean {
    const inv = invert(m);
    if (!inv) return false;
    const a = this.area;
    const { x0, y0, x1, y1 } = mappedBox(m, 0, 0, source.w, source.h, a.w, a.h, 1);
    if (x1 <= x0 || y1 <= y0) return false;
    this.history.begin(a);
    let changed = false;
    for (let y = y0; y < y1; y++) {
      for (let x = x0; x < x1; x++) {
        const at = y * a.w + x;
        if (a.data[at] !== 0) continue;
        const [px, py] = apply(inv, x + 0.5, y + 0.5);
        const u = Math.floor(px);
        const v = Math.floor(py);
        if (u < 0 || u >= source.w || v < 0 || v >= source.h || source.data[v * source.w + u] === 0) continue;
        a.data[at] = 255;
        changed = true;
      }
    }
    if (!changed) return false;
    this.history.commit(a, { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
    this.changes++;
    return true;
  }

  /** Takes back the last step; false when there was none. */
  undo(): boolean {
    if (!this.history.undo(this.area)) return false;
    this.changes++;
    return true;
  }

  /** Does the last undone step again; false when there was none. */
  redo(): boolean {
    if (!this.history.redo(this.area)) return false;
    this.changes++;
    return true;
  }
}
