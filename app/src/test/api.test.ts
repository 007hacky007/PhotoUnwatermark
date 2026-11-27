import { describe, expect, it, vi } from 'vitest';

type Handler = (event: { preventDefault: () => void }) => void;
let handler: Handler = () => {};
vi.mock('@tauri-apps/api/window', () => ({
  getCurrentWindow: () => ({
    onCloseRequested: vi.fn(async (h: Handler) => {
      handler = h;
      return () => {};
    }),
  }),
}));

const invoke = vi.fn(async (..._args: unknown[]) => null);
vi.mock('@tauri-apps/api/core', () => ({
  Channel: class {
    onmessage: unknown = null;
  },
  convertFileSrc: (p: string) => p,
  invoke: (...args: unknown[]) => invoke(...args),
}));

import {
  boardState,
  cancelJob,
  clean,
  clearBoard,
  findGroups,
  getSavedShape,
  getShape,
  lookForMore,
  onCloseRequested,
  putShape,
  saveGroup,
  setSpot,
} from '../lib/api';
import { firstTicket, ticketOf } from '../lib/tickets';

function close(): boolean {
  const preventDefault = vi.fn();
  handler({ preventDefault });
  return preventDefault.mock.calls.length > 0;
}

describe('api', () => {
  it('closeIsHeldOnlyWhenAsked', async () => {
    let hold = true;
    await onCloseRequested(() => hold);
    expect(close()).toBe(true);
    hold = false;
    expect(close()).toBe(false);
  });

  it('eachCallHasItsOwnTicketAndAStopNamesIt', async () => {
    invoke.mockClear();
    const look = lookForMore(1, () => {});
    const find = findGroups(() => {});
    await Promise.all([look, find]);
    const ticketOfCall = (i: number) => (invoke.mock.calls[i][1] as { job: number }).job;
    expect(ticketOf(look)).toBe(ticketOfCall(0));
    expect(ticketOf(find)).toBe(ticketOfCall(1));
    expect(ticketOf(find)).toBeGreaterThan(ticketOf(look)!);
    // A stop names the ticket it is given, whatever started since.
    const later = clean(() => {});
    await cancelJob(ticketOf(look));
    expect(invoke.mock.calls.at(-1)).toEqual(['cancel_job', { job: ticketOf(look) }]);
    await later;
  });

  it('boardJobsHaveTheirOwnTickets', async () => {
    invoke.mockClear();
    const calls = [
      findGroups(() => {}),
      lookForMore(2, () => {}),
      clearBoard(),
      clean(() => {}),
      saveGroup(3, 'Studio'),
      getSavedShape('s1'),
    ];
    await Promise.all(calls);
    const tickets = calls.map((c) => ticketOf(c));
    expect(new Set(tickets).size).toBe(6);
    for (const t of tickets) expect(typeof t).toBe('number');
    const sent = invoke.mock.calls.map(([name, args]) => [name, (args as { job: number }).job]);
    expect(sent).toEqual([
      ['find_groups', tickets[0]],
      ['look_for_more', tickets[1]],
      ['clear_board', tickets[2]],
      ['clean', tickets[3]],
      ['save_group', tickets[4]],
      ['saved_shape', tickets[5]],
    ]);
    expect(invoke.mock.calls[1][1]).toMatchObject({ group: 2 });
    expect(invoke.mock.calls[4][1]).toMatchObject({ group: 3, name: 'Studio' });
    expect(invoke.mock.calls[5][1]).toMatchObject({ id: 's1' });
  });

  it('boardReadsAndEditsArePlainCalls', async () => {
    invoke.mockClear();
    const state = boardState();
    const spot = { a: 1, b: 0, c: 4, d: 0, e: 1, f: 5 };
    const set = setSpot(1, 2, spot);
    await Promise.all([state, set]);
    expect(ticketOf(state)).toBeUndefined();
    expect(ticketOf(set)).toBeUndefined();
    expect(invoke.mock.calls).toEqual([['board'], ['set_spot', { group: 1, id: 2, spot }]]);
    invoke.mockResolvedValueOnce(new Uint8Array([0, 255]).buffer as never);
    expect(await getShape(3)).toEqual(new Uint8Array([0, 255]));
    expect(invoke.mock.calls.at(-1)).toEqual(['group_shape', { group: 3 }]);
  });

  it('putShapeSendsRawBytesWithHeaders', async () => {
    invoke.mockClear();
    const bytes = new Uint8Array([0, 255, 255, 0]);
    await putShape(2, 2, 2, bytes);
    expect(invoke.mock.calls).toEqual([
      ['put_shape', bytes, { headers: { 'x-group': '2', 'x-width': '2', 'x-height': '2' } }],
    ]);
  });

  it('ticketsOfANewPageNeverRepeatOldOnes', () => {
    // A page loaded a second later starts above every ticket the first one could have used
    // within 1000 jobs per second of its life.
    expect(firstTicket(1_800_000_000_000)).toBe(1_800_000_000_000_000);
    expect(firstTicket(1_800_000_001_000)).toBeGreaterThan(firstTicket(1_800_000_000_000) + 999);
    expect(Number.isSafeInteger(firstTicket(Date.UTC(2200, 0, 1)) + 1_000_000)).toBe(true);
    // This page's tickets start from its load time.
    invoke.mockClear();
    const call = clearBoard();
    expect(ticketOf(call)).toBeGreaterThan(firstTicket(Date.now() - 60_000));
  });

  it('closeIsNotHeldWhenTheCheckFails', async () => {
    await onCloseRequested(() => {
      throw new Error('gone');
    });
    expect(close()).toBe(false);
  });
});
