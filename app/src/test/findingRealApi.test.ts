// Finding watermarks over the real api.ts, with only Tauri replaced: Back stops the search by its
// ticket and clears the board only after the stop is taken and the job has ended.

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

type Call = { cmd: string; args: Record<string, unknown> };
const calls: Call[] = [];
/** What happened, in order: the commands as they are invoked and when the find job ends. */
const events: string[] = [];

vi.mock('@tauri-apps/api/core', () => ({
  Channel: class {
    onmessage: unknown = null;
  },
  convertFileSrc: (p: string) => `puw://${p}`,
  invoke: vi.fn(async (cmd: string, args: Record<string, unknown> = {}) => {
    calls.push({ cmd, args });
    events.push(cmd);
    switch (cmd) {
      case 'list_photos':
        return [];
      case 'board':
        return { groups: [], notGrouped: [], stillLooking: [], unreadable: [], current: null, canUndo: false, unsure: 0, noDrawing: [], finding: false, revision: 0 };
      case 'find_groups':
        return new Promise((_, reject) => {
          stopTheJob = () => {
            events.push('find_groups ended');
            reject({ message: 'Stopped.', details: '' });
          };
        });
      case 'cancel_job':
        // The stop is taken first; the job ends a moment later.
        await new Promise((r) => setTimeout(r, 5));
        events.push('cancel_job taken');
        setTimeout(() => stopTheJob(), 5);
        return null;
      default:
        return null;
    }
  }),
}));
let stopTheJob: () => void = () => {};
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => {}) }));
vi.mock('@tauri-apps/api/webview', () => ({
  getCurrentWebview: () => ({ onDragDropEvent: vi.fn(async () => () => {}) }),
}));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({}) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn(async () => []) }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: vi.fn(), revealItemInDir: vi.fn() }));

import App from '../App.svelte';
import { copy } from '../lib/copy';
import { resetFinding } from '../lib/finding.svelte';
import { createWizard } from '../lib/wizard.svelte';

const tickets = (cmd: string) => calls.filter((c) => c.cmd === cmd).map((c) => c.args.job as number);

describe('Finding watermarks, real tickets', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetFinding();
    calls.length = 0;
    events.length = 0;
  });

  it('backClearsOnlyAfterTheStopIsTaken', async () => {
    const wizard = createWizard();
    wizard.go('finding');
    render(App, { wizard });
    await waitFor(() => expect(tickets('find_groups')).toHaveLength(1));
    await fireEvent.click(screen.getByRole('button', { name: copy.common.back }));
    await waitFor(() => expect(wizard.screen).toBe('add'));
    const [find] = tickets('find_groups');
    expect(tickets('cancel_job')).toEqual([find]);
    const at = (e: string) => events.indexOf(e);
    expect(at('cancel_job taken')).toBeGreaterThan(at('cancel_job'));
    expect(at('find_groups ended')).toBeGreaterThan(at('cancel_job taken'));
    expect(at('clear_board')).toBeGreaterThan(at('find_groups ended'));
    const [clear] = tickets('clear_board');
    expect(clear).toBeTypeOf('number');
    expect(clear).not.toBe(find);
    expect(tickets('clear_board')).toHaveLength(1);
  });
});
