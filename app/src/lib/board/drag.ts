// Dragging thumbnails with the pointer: when a press becomes a drag, which photos it carries,
// and which row it is over.

import type { Pt } from '../editor/affine';
import type { MoveTo, PhotoId } from '../types';
import type { Selection } from './selection';

/** A press that moves less than this is a click. */
export const DRAG_START_PX = 4;

export class DragTracker {
  #from: Pt | null = null;
  #ids: PhotoId[] = [];
  #dragging = false;

  /** A press on thumbnail `id`: it carries the selection when it is selected, else only itself. */
  down(id: PhotoId, at: Pt, selection: Selection): void {
    this.#from = at;
    this.#ids = selection.ids.includes(id) ? [...selection.ids] : [id];
    this.#dragging = false;
  }

  /** The pointer moved; true while dragging. */
  move(at: Pt): boolean {
    if (this.#from === null) return false;
    if (!this.#dragging && Math.hypot(at[0] - this.#from[0], at[1] - this.#from[1]) >= DRAG_START_PX) {
      this.#dragging = true;
    }
    return this.#dragging;
  }

  /** The press ended: the photos that were dragged, or null for a click (or no press). */
  up(): PhotoId[] | null {
    const ids = this.#from !== null && this.#dragging ? this.#ids : null;
    this.#from = null;
    this.#ids = [];
    this.#dragging = false;
    return ids;
  }

  get pressed(): boolean {
    return this.#from !== null;
  }
}

export interface DropRow {
  to: MoveTo;
  rect: { left: number; top: number; right: number; bottom: number };
}

/** Where a drop at `at` puts the photos: the first row whose rectangle holds the point. */
export function targetAt(rows: DropRow[], at: Pt): MoveTo | null {
  const [x, y] = at;
  const row = rows.find((r) => x >= r.rect.left && x <= r.rect.right && y >= r.rect.top && y <= r.rect.bottom);
  return row ? row.to : null;
}
