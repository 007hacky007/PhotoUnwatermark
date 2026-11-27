// Add photos over the real api.ts, with only Tauri replaced: what reaches the app and with which
// ticket. (addPhotos.test.ts replaces api.ts and cannot see tickets.)

import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { PhotoInfo } from '../lib/types';

type Call = { cmd: string; args: Record<string, unknown> };
const calls: Call[] = [];
let photos: PhotoInfo[] = [];
let groups = 0;
let endFinding: (() => void) | null = null;

vi.mock('@tauri-apps/api/core', () => ({
  Channel: class {
    onmessage: unknown = null;
  },
  convertFileSrc: (p: string) => `puw://${p}`,
  invoke: vi.fn(async (cmd: string, args: Record<string, unknown> = {}) => {
    calls.push({ cmd, args });
    switch (cmd) {
      case 'list_photos':
        return photos;
      case 'board':
        return { groups: Array.from({ length: groups }, (_, i) => ({ number: i + 1, photos: [] })), notGrouped: [], stillLooking: [], unreadable: [], current: null, canUndo: false, unsure: 0, noDrawing: [], finding: false, revision: 0 };
      case 'find_groups':
        return new Promise((resolve) => {
          endFinding = () => resolve({ stopped: false, capped: false, rounds: 1, newGroups: 0 });
        });
      default:
        return null;
    }
  }),
}));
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

describe('Add photos, real tickets', () => {
  beforeEach(() => {
    vi.clearAllMocks();
    resetFinding();
    calls.length = 0;
    photos = [{ id: 1, name: 'p1.jpg', folder: '/x', width: 10, height: 10 }];
    endFinding = null;
  });

  it('findStartsTheFindingJobOnce', async () => {
    groups = 1;
    const wizard = createWizard();
    wizard.go('add');
    render(App, { wizard });
    await screen.findByRole('button', { name: copy.addPhotos.backToGroups });
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.findWatermarks }));
    await waitFor(() => expect(tickets('find_groups')).toHaveLength(1));
    expect(tickets('find_groups')[0]).toBeTypeOf('number');
    expect(wizard.screen).toBe('board');
    // Nothing else was started or stopped by the click.
    expect(calls.filter((c) => c.cmd === 'cancel_job')).toHaveLength(0);
    endFinding?.();
    await waitFor(() => expect(calls.length).toBeGreaterThan(0));
    expect(tickets('find_groups')).toHaveLength(1);
  });

  it('withoutGroupsFindWaitsForTheFindingScreen', async () => {
    groups = 0;
    const wizard = createWizard();
    wizard.go('add');
    render(App, { wizard });
    await screen.findByAltText('p1.jpg');
    await fireEvent.click(screen.getByRole('button', { name: copy.addPhotos.findWatermarks }));
    expect(wizard.screen).toBe('finding');
    await waitFor(() => expect(tickets('find_groups')).toHaveLength(1));
    endFinding?.();
  });
});
