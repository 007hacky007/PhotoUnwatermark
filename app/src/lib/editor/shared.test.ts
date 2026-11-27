import { describe, expect, it } from 'vitest';
import type { Spot, StripPlacement } from '../types';
import { andThen, IDENTITY_SPOT, scaleAbout, shift, turnAbout } from './affine';
import { fillRect, stampLine, type Area } from './paint';
import { fromPlacement, SharedDrawing } from './shared';

const area = (w: number, h: number): Area => ({ w, h, data: new Uint8Array(w * h) });
const found = (scaleX: number, scaleY: number, dx: number, dy: number): Spot => ({
  a: scaleX,
  b: 0,
  c: dx,
  d: 0,
  e: scaleY,
  f: dy,
});
const IDENTITY = IDENTITY_SPOT;
const set = (a: Area, x: number, y: number) => (a.data[y * a.w + x] = 255);
const at = (a: Area, x: number, y: number) => a.data[y * a.w + x];
const count = (a: Area) => a.data.reduce((n, v) => n + (v !== 0 ? 1 : 0), 0);

describe('SharedDrawing', () => {
  it('identityViewIsACopy', () => {
    const a = area(8, 6);
    set(a, 2, 3);
    set(a, 7, 5);
    const d = new SharedDrawing(a);
    const v = d.viewOn(IDENTITY, 8, 6);
    expect(v.w).toBe(8);
    expect(v.h).toBe(6);
    expect(v.data).toEqual(a.data);
    expect(v.data).not.toBe(a.data);
    v.data.fill(255);
    expect(count(d.area)).toBe(2);
  });

  it('viewOnMapsThroughScaleAndShift', () => {
    const a = area(10, 10);
    set(a, 2, 3);
    const v = new SharedDrawing(a).viewOn(found(2, 2, 5, 1), 30, 30);
    for (let y = 0; y < 30; y++) {
      for (let x = 0; x < 30; x++) {
        const inside = x >= 9 && x <= 10 && y >= 7 && y <= 8;
        expect(at(v, x, y), `(${x}, ${y})`).toBe(inside ? 255 : 0);
      }
    }
  });

  it('viewOnIsEmptyForNotFound', () => {
    const a = area(10, 10);
    a.data.fill(255);
    const v = new SharedDrawing(a).viewOn(null, 12, 9);
    expect(v.w).toBe(12);
    expect(v.h).toBe(9);
    expect(count(v)).toBe(0);
  });

  it('carryBackAtIdentityIsTheStroke', () => {
    const d = new SharedDrawing(area(40, 30));
    const v = d.viewOn(IDENTITY, 40, 30);
    const r = stampLine(v, 5, 5, 30, 20, 4, 255);
    expect(d.carryBack(IDENTITY, v, r)).toBe(true);
    expect(d.area.data).toEqual(v.data);
    expect(d.canUndo()).toBe(true);
    expect(d.revision).toBe(1);
    // The same stroke again changes nothing: no step, the same revision.
    expect(d.carryBack(IDENTITY, v, r)).toBe(false);
    expect(d.revision).toBe(1);
  });

  it('carryBackKeepsPartsOutsideTheView', () => {
    // A block at drawing x 30-39 lands at view x -10 to -1, just left of a view that shows
    // drawing x 40-89.
    const a = area(100, 20);
    fillRect(a, { x: 30, y: 0, w: 10, h: 20 }, 255);
    const d = new SharedDrawing(a);
    const p = found(1, 1, -40, 0);
    const outside = () => {
      for (let y = 0; y < 20; y++) for (let x = 30; x < 40; x++) expect(at(d.area, x, y), `(${x}, ${y})`).toBe(255);
    };
    let v = d.viewOn(p, 50, 20);
    expect(count(v)).toBe(0);
    expect(d.carryBack(p, v, stampLine(v, 0, 10, 10, 10, 5, 255))).toBe(true);
    outside();
    expect(at(d.area, 45, 10)).toBe(255);
    v = d.viewOn(p, 50, 20);
    expect(d.carryBack(p, v, fillRect(v, { x: 0, y: 0, w: 50, h: 20 }, 0))).toBe(true);
    outside();
    for (let x = 40; x < 90; x++) expect(at(d.area, x, 10)).toBe(0);
  });

  it('roundTripAtUnevenScale', () => {
    const d = new SharedDrawing(area(200, 200));
    const p = found(0.5, 0.75, 3, -2);
    const v = d.viewOn(p, 100, 150);
    const disc = area(100, 150);
    stampLine(disc, 50, 75, 50, 75, 10, 255);
    const r = stampLine(v, 50, 75, 50, 75, 10, 255);
    expect(d.carryBack(p, v, r)).toBe(true);
    const again = d.viewOn(p, 100, 150);
    let covered = 0;
    let extra = 0;
    for (let i = 0; i < disc.data.length; i++) {
      if (disc.data[i] && again.data[i]) covered++;
      if (!disc.data[i] && again.data[i]) extra++;
    }
    const n = count(disc);
    expect(n).toBeGreaterThan(250);
    expect(covered / n).toBeGreaterThanOrEqual(0.9);
    expect(extra / n).toBeLessThanOrEqual(0.1);
  });

  it('undoRedoAcrossPhotos', () => {
    const d = new SharedDrawing(area(20, 20));
    const original = d.area.data.slice();
    const p1 = IDENTITY;
    const p2 = found(1, 1, 5, 0);
    const revisions = [d.revision];
    const v1 = d.viewOn(p1, 20, 20);
    expect(d.carryBack(p1, v1, fillRect(v1, { x: 0, y: 0, w: 3, h: 3 }, 255))).toBe(true);
    const first = d.area.data.slice();
    revisions.push(d.revision);
    const v2 = d.viewOn(p2, 20, 20);
    expect(d.carryBack(p2, v2, fillRect(v2, { x: 10, y: 10, w: 3, h: 3 }, 255))).toBe(true);
    revisions.push(d.revision);
    // The second stroke landed 5 px to the left in the drawing.
    expect(at(d.area, 5, 10)).toBe(255);
    expect(at(d.area, 10, 10)).toBe(0);
    expect(d.undo()).toBe(true);
    revisions.push(d.revision);
    expect(d.undo()).toBe(true);
    revisions.push(d.revision);
    expect(d.area.data).toEqual(original);
    expect(d.canUndo()).toBe(false);
    expect(d.undo()).toBe(false);
    expect(d.redo()).toBe(true);
    revisions.push(d.revision);
    expect(d.area.data).toEqual(first);
    expect(d.canRedo()).toBe(true);
    expect(new Set(revisions).size).toBe(revisions.length);
  });

  it('placementsBecomeSpots', () => {
    const p = (status: StripPlacement['status'], scaleX = 2, scaleY = 3, dx = 5, dy = 7): StripPlacement => ({
      status,
      scaleX,
      scaleY,
      dx,
      dy,
    });
    expect(fromPlacement(p('found'))).toEqual({ a: 2, b: 0, c: 5, d: 0, e: 3, f: 7 });
    expect(fromPlacement(p('unsure'))).toEqual({ a: 2, b: 0, c: 5, d: 0, e: 3, f: 7 });
    expect(fromPlacement(p('notFound', 0, 0, 0, 0))).toBeNull();
    expect(fromPlacement(p('found', 0, 1, 0, 0))).toBeNull();
    expect(fromPlacement(p('found', Number.NaN))).toBeNull();
  });

  it('carryBackWithoutAnInverseChangesNothing', () => {
    const d = new SharedDrawing(area(20, 20));
    const v = area(20, 20);
    const r = fillRect(v, { x: 0, y: 0, w: 20, h: 20 }, 255);
    expect(d.carryBack({ a: 0, b: 0, c: 0, d: 0, e: 1, f: 0 }, v, r)).toBe(false);
    expect(count(d.area)).toBe(0);
    expect(d.revision).toBe(0);
    expect(d.canUndo()).toBe(false);
  });

  it('boundsAreTheBoxOfWhatIsDrawn', () => {
    const d = new SharedDrawing(area(30, 20));
    expect(d.bounds()).toBeNull();
    set(d.area, 4, 6);
    set(d.area, 12, 9);
    expect(d.bounds()).toEqual({ x: 4, y: 6, w: 9, h: 4 });
  });

  it('viewOnTurned', () => {
    // An L: a 6 x 2 bar along the top and a 2 x 6 bar down the left, in a 10 x 10 drawing.
    const a = area(10, 10);
    fillRect(a, { x: 0, y: 0, w: 6, h: 2 }, 255);
    fillRect(a, { x: 0, y: 0, w: 2, h: 6 }, 255);
    const d = new SharedDrawing(a);
    // A quarter turn about the centre (5, 5): the L's corner goes from the top left to the top right.
    const v = d.viewOn(turnAbout(Math.PI / 2, 5, 5), 10, 10);
    const expected = area(10, 10);
    fillRect(expected, { x: 4, y: 0, w: 6, h: 2 }, 255);
    fillRect(expected, { x: 8, y: 0, w: 2, h: 6 }, 255);
    expect(v.data).toEqual(expected.data);
  });

  it('carryBackThroughATurn', () => {
    const d = new SharedDrawing(area(200, 200));
    const m = andThen(scaleAbout(0.75, 0.75, 0, 0), turnAbout(Math.PI / 6, 80, 80));
    const v = d.viewOn(m, 160, 160);
    const disc = area(160, 160);
    stampLine(disc, 80, 80, 80, 80, 10, 255);
    const r = stampLine(v, 80, 80, 80, 80, 10, 255);
    expect(d.carryBack(m, v, r)).toBe(true);
    const again = d.viewOn(m, 160, 160);
    let covered = 0;
    let extra = 0;
    for (let i = 0; i < disc.data.length; i++) {
      if (disc.data[i] && again.data[i]) covered++;
      if (!disc.data[i] && again.data[i]) extra++;
    }
    const n = count(disc);
    expect(n).toBeGreaterThan(250);
    expect(covered / n).toBeGreaterThanOrEqual(0.9);
    expect(extra / n).toBeLessThanOrEqual(0.1);
  });

  it('pasteIsAUnionAndOneUndoStep', () => {
    const start = area(20, 20);
    set(start, 1, 1);
    const d = new SharedDrawing(start);
    const source = area(8, 8);
    fillRect(source, { x: 0, y: 0, w: 4, h: 4 }, 255);
    expect(d.paste(source, shift(0, 0))).toBe(true);
    // The pixel that was there stays; the square is added.
    expect(count(d.area)).toBe(16);
    expect(d.revision).toBe(1);
    expect(d.paste(source, shift(0, 0))).toBe(false);
    expect(d.revision).toBe(1);
    expect(d.undo()).toBe(true);
    expect(count(d.area)).toBe(1);
    expect(at(d.area, 1, 1)).toBe(255);
    expect(d.canUndo()).toBe(false);
    expect(d.redo()).toBe(true);
    expect(count(d.area)).toBe(16);
  });

  it('pasteThroughScaleAndTurn', () => {
    const d = new SharedDrawing(area(100, 100));
    const source = area(20, 10);
    fillRect(source, { x: 0, y: 0, w: 20, h: 10 }, 255);
    // Doubled, then turned a quarter about (50, 50): the 40 x 20 bar stands upright.
    const m = andThen(scaleAbout(2, 2, 0, 0), turnAbout(Math.PI / 2, 50, 50));
    expect(d.paste(source, m)).toBe(true);
    const b = d.bounds()!;
    expect(b.w).toBeGreaterThanOrEqual(19);
    expect(b.w).toBeLessThanOrEqual(21);
    expect(b.h).toBeGreaterThanOrEqual(39);
    expect(b.h).toBeLessThanOrEqual(41);
    expect(count(d.area)).toBeGreaterThan(0.95 * 800);
    expect(count(d.area)).toBeLessThan(1.05 * 800);
    expect(d.paste(source, { a: 0, b: 0, c: 0, d: 0, e: 0, f: 0 })).toBe(false);
  });
});
