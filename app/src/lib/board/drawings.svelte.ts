// The groups' drawings on the board, kept for the session: each group's one shared drawing
// (read once, with its undo history) and the numbers that make the board's pictures load again
// after the drawing changed. Finding never changes a shape, so a live update never reloads a
// drawing; only a new set (`forgetDrawings`) drops them.

import { getShape } from '../api';
import { SharedDrawing } from '../editor/shared';
import type { PhotoId, Spot } from '../types';

const drawings = new Map<number, SharedDrawing>();
const reading = new Map<number, Promise<SharedDrawing>>();
/** Counts new sets, so a read that was running when the drawings were dropped is not kept. */
let epoch = 0;
let ticks = 0;

/** The `?v=` number of each group's pictures, and the one for pictures of no group. Only grows. */
const versions = $state({ base: 0, of: {} as Record<number, number> });

/** The number to put in the URL of a picture of group `group` (null: a photo in no group). */
export function versionOf(group: number | null): number {
  return group === null ? versions.base : (versions.of[group] ?? versions.base);
}

/** The last version of each photo's board picture, with what it was made for. */
const pictures = new Map<PhotoId, { key: string; v: number }>();

/**
 * The `?v=` number of photo `id`'s board picture: it changes with its group's pictures and with the
 * photo's spot (`null` for a photo in no group), so an Undo that puts a spot back loads it again.
 */
export function pictureVersion(id: PhotoId, group: number | null, spot: Spot | null): number {
  const key = `${group}:${versionOf(group)}:${spot === null ? '' : JSON.stringify(spot)}`;
  const known = pictures.get(id);
  if (known?.key === key) return known.v;
  const v = ++ticks;
  pictures.set(id, { key, v });
  return v;
}

/** Group `group`'s drawing changed: its pictures load again. */
export function touch(group: number): void {
  versions.of[group] = ++ticks;
}

/** Group `group`'s drawing at its frame's edit size, read from the app the first time. */
export function drawingOf(group: number, width: number, height: number): Promise<SharedDrawing> {
  const known = drawings.get(group);
  if (known) return Promise.resolve(known);
  const pending = reading.get(group);
  if (pending) return pending;
  const mine = epoch;
  const read = getShape(group).then(
    (bytes) => {
      if (bytes.length !== width * height) throw new Error(`${bytes.length} bytes for ${width}x${height}`);
      // The app sends 0 or 255; the editor relies on exactly 255 for "in the drawing".
      for (let i = 0; i < bytes.length; i++) if (bytes[i] !== 0) bytes[i] = 255;
      const made = new SharedDrawing({ w: width, h: height, data: bytes });
      if (mine === epoch) {
        drawings.set(group, made);
        reading.delete(group);
      }
      return made;
    },
    (e) => {
      if (mine === epoch) reading.delete(group);
      throw e;
    },
  );
  reading.set(group, read);
  return read;
}

/** A new set: every drawing and its history goes, and every picture loads again. */
export function forgetDrawings(): void {
  drawings.clear();
  reading.clear();
  pictures.clear();
  epoch++;
  versions.base = ++ticks;
  versions.of = {};
}
