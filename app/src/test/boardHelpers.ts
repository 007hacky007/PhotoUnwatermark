// Shared by the board screen tests: board states, photo lists and pointer gestures.

import { fireEvent } from '@testing-library/svelte';
import type { BoardGroup, BoardPhoto, BoardState, PhotoInfo } from '../lib/types';

export const spot = { a: 1, b: 0, c: 0, d: 0, e: 1, f: 0 };

export const bp = (id: number, over: Partial<BoardPhoto> = {}): BoardPhoto => ({
  id,
  unsure: false,
  likely: false,
  moved: false,
  picked: true,
  spot,
  ...over,
});

export const group = (number: number, photos: BoardPhoto[], over: Partial<BoardGroup> = {}): BoardGroup => ({
  number,
  savedName: null,
  edited: false,
  hasDrawing: true,
  canSave: false,
  likely: photos.filter((p) => p.likely).length,
  frame: { width: 100, height: 100 },
  photos,
  ...over,
});

export const state = (over: Partial<BoardState> = {}): BoardState => ({
  groups: [],
  notGrouped: [],
  stillLooking: [],
  unreadable: [],
  current: null,
  canUndo: false,
  unsure: 0,
  noDrawing: [],
  finding: false,
  revision: 0,
  ...over,
});

export const info = (id: number, over: Partial<PhotoInfo> = {}): PhotoInfo => ({
  id,
  name: `p${id}.jpg`,
  folder: '/x',
  width: 100,
  height: 100,
  ...over,
});

/** jsdom has no layout: every row gets a rectangle, one below the other (100 px apart). */
export function layOut(container: HTMLElement): void {
  container.querySelectorAll<HTMLElement>('[data-row]').forEach((el, i) => {
    el.getBoundingClientRect = () =>
      ({ left: 0, top: i * 100, right: 500, bottom: i * 100 + 90, width: 500, height: 90, x: 0, y: i * 100 }) as DOMRect;
  });
}

/** The vertical middle of row number `i` (counting from 0). */
export const rowY = (i: number) => i * 100 + 45;

/** A pointer event with the main button held (down and move) or let go (up). */
export function pointer(target: Element | Window, type: 'pointerdown' | 'pointermove' | 'pointerup', x: number, y: number) {
  const buttons = type === 'pointerup' ? 0 : 1;
  return fireEvent(target, new MouseEvent(type, { bubbles: true, clientX: x, clientY: y, button: 0, buttons }));
}

/** Presses on `thumb`, moves to row `row` (past the start distance) and, with `release`, lets go. */
export async function dragTo(thumb: HTMLElement, row: number, release = true) {
  await pointer(thumb, 'pointerdown', 20, 20);
  await pointer(window, 'pointermove', 22, 30);
  await pointer(window, 'pointermove', 100, rowY(row));
  if (release) await pointer(window, 'pointerup', 100, rowY(row));
}
