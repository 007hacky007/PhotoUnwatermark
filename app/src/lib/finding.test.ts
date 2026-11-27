import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { FindReport, ProgressEvent } from './types';

let onEvent: (e: ProgressEvent) => void = () => {};
let finish: (r: FindReport) => void = () => {};
let fail: (e: unknown) => void = () => {};
const findGroups = vi.fn((cb: (e: ProgressEvent) => void) => {
  onEvent = cb;
  return new Promise<FindReport>((resolve, reject) => {
    finish = resolve;
    fail = reject;
  });
});
const stopped = vi.fn(async (_call: Promise<unknown>) => {});
vi.mock('./api', () => ({ findGroups: (cb: (e: ProgressEvent) => void) => findGroups(cb) }));
vi.mock('./jobs.svelte', () => ({ stopJob: (call: Promise<unknown>) => stopped(call) }));

import { closeNote, finding, resetFinding, startFinding, stopFinding } from './finding.svelte';

const report = (over: Partial<FindReport> = {}): FindReport => ({
  stopped: false,
  capped: false,
  rounds: 2,
  newGroups: 1,
  ...over,
});

beforeEach(() => {
  findGroups.mockClear();
  stopped.mockClear();
  resetFinding();
});

describe('finding store', () => {
  it('eventsFillTheStore', async () => {
    const done = startFinding();
    expect(finding.running).toBe(true);
    onEvent({ phase: 'reading', fraction: 0.5 });
    expect(finding.fraction).toBe(0);
    onEvent({ phase: 'finding', fraction: 0.4, groups: [{ number: 1, photos: 9 }], left: 5, revision: 3 });
    expect(finding.fraction).toBe(0.4);
    expect(finding.groups).toEqual([{ number: 1, photos: 9 }]);
    expect(finding.left).toBe(5);
    expect(finding.revision).toBe(3);
    // A closing event does not end it; the call does.
    onEvent({ phase: 'finding', fraction: 1, groups: [{ number: 1, photos: 14 }], left: 0, revision: 4 });
    expect(finding.running).toBe(true);
    finish(report());
    await done;
    expect(finding.running).toBe(false);
    expect(finding.report).toEqual(report());
    expect(finding.groups).toEqual([{ number: 1, photos: 14 }]);
  });

  it('loadingFractionShowsUntilTheFirstFindingEvent', () => {
    startFinding();
    expect(finding.loading).toBe(0);
    onEvent({ phase: 'loadingModels', fraction: 0.4, which: 'finder' });
    expect(finding.loading).toBe(0.4);
    onEvent({ phase: 'finding', fraction: 0.1, groups: [], left: 8, revision: 0 });
    expect(finding.loading).toBeNull();
    finish(report());
  });

  it('anErrorEndsItWithoutAClosingEvent', async () => {
    const done = startFinding();
    onEvent({ phase: 'finding', fraction: 0.3, groups: [], left: 8, revision: 1 });
    fail({ message: 'Out of memory.', details: 'x' });
    await expect(done).rejects.toMatchObject({ message: 'Out of memory.' });
    expect(finding.running).toBe(false);
    expect(finding.error).toBe('Out of memory.');
    expect(finding.report).toBeNull();
    expect(finding.note).toBeNull();
    // Something without a message gets the plain sentence.
    const again = startFinding();
    fail('boom');
    await expect(again).rejects.toBe('boom');
    expect(finding.error).toBe('The watermarks could not be found.');
    expect(finding.running).toBe(false);
  });

  it('noteAtTheEnd', async () => {
    for (const [over, note] of [
      [{}, 'done'],
      [{ stopped: true }, 'stopped'],
      [{ capped: true }, 'capped'],
    ] as const) {
      const done = startFinding();
      expect(finding.note).toBeNull();
      finish(report(over));
      await done;
      expect(finding.note).toBe(note);
      closeNote();
      expect(finding.note).toBeNull();
    }
  });

  it('secondStartIsRefused', async () => {
    const first = startFinding();
    await expect(startFinding()).rejects.toThrow();
    expect(findGroups).toHaveBeenCalledTimes(1);
    expect(finding.running).toBe(true);
    finish(report());
    await first;
    // After the end a new one starts, from a clean store.
    const next = startFinding();
    expect(findGroups).toHaveBeenCalledTimes(2);
    expect(finding.report).toBeNull();
    finish(report());
    await next;
  });

  it('stopWaitsForTheEnd', async () => {
    await stopFinding();
    expect(stopped).not.toHaveBeenCalled();
    const done = startFinding();
    let resolved = false;
    const stop = stopFinding().then(() => (resolved = true));
    await Promise.resolve();
    await Promise.resolve();
    expect(stopped).toHaveBeenCalledTimes(1);
    expect(resolved).toBe(false);
    finish(report({ stopped: true }));
    await stop;
    await done;
    expect(resolved).toBe(true);
    expect(finding.running).toBe(false);
    expect(finding.note).toBe('stopped');
  });
});
