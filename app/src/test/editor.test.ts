import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../lib/api', () => ({
  appStatus: vi.fn(),
  deviceStatus: vi.fn(),
  deviceFix: vi.fn(),
  cancelJob: vi.fn(),
  imageUrl: vi.fn(),
}));

import * as api from '../lib/api';
import { copy } from '../lib/copy';
import EditorOverlayHost from './EditorOverlayHost.svelte';

const W = 4;
const H = 3;
const empty = () => new Uint8Array(W * H);
const someArea = () => {
  const a = empty();
  a[5] = 255;
  a[6] = 255;
  return a;
};

const sheet = () => document.querySelector<HTMLElement>('[data-layer="sheet"]')!;
const button = (name: string) => screen.getByRole('button', { name }) as HTMLButtonElement;

/** Paints a short stroke at the top-left of the editor; with the default brush it covers the tiny test photo. */
async function paint() {
  const stage = screen.getByRole('application');
  await fireEvent.pointerDown(stage, { pointerId: 1, button: 0, clientX: 0, clientY: 0, pointerType: 'mouse' });
  await fireEvent.pointerMove(stage, { pointerId: 1, button: 0, clientX: 1, clientY: 1, pointerType: 'mouse' });
  await fireEvent.pointerUp(stage, { pointerId: 1, button: 0, clientX: 1, clientY: 1, pointerType: 'mouse' });
}

// The editor with an overlay over the photo (the board's move box sits there). Painting, undo,
// shortcuts and the preview are tested through the board in boardEditor.test.ts.
describe('Editor overlay', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    vi.mocked(api.appStatus).mockResolvedValue({ modelsReady: true, missingBytes: 0, platform: 'windows', version: '0.1.0' });
  });

  it('overlayGetsTheView', async () => {
    render(EditorOverlayHost, { area: { w: W, h: H, data: someArea() } });
    const o = await screen.findByTestId('overlay-view');
    const scale = () => Number(screen.getByTestId('overlay-view').dataset.scale);
    expect(scale()).toBeGreaterThan(0);
    // The overlay's view is the editor's: the sheet carries the same transform.
    const s0 = scale();
    expect(sheet().style.transform).toContain(`scale(${s0})`);
    expect(o.dataset.x).toBeDefined();
    await fireEvent.keyDown(window, { key: '1' });
    await waitFor(() => expect(scale()).toBe(1));
    expect(sheet().style.transform).toContain('scale(1)');
    // The move box is drawn in the overlay.
    expect(screen.getByTestId('move-box')).toBeTruthy();
  });

  it('noPaintingUnderAnOverlay', async () => {
    const onCommit = vi.fn();
    render(EditorOverlayHost, { area: { w: W, h: H, data: empty() }, onCommit });
    await screen.findByTestId('overlay-view');
    for (const key of ['b', 'e', 'r']) {
      await fireEvent.keyDown(window, { key });
      await paint();
    }
    expect(onCommit).not.toHaveBeenCalled();
    expect(button(copy.editor.undo).disabled).toBe(true);
    // Hand and zoom still work.
    await fireEvent.keyDown(window, { key: 'h' });
    const before = sheet().style.transform;
    await paint();
    await fireEvent.keyDown(window, { key: '+' });
    expect(sheet().style.transform).not.toBe(before);
  });

  it('theMoveBoxReportsItsDrag', async () => {
    render(EditorOverlayHost, { area: { w: W, h: H, data: empty() } });
    await screen.findByTestId('overlay-view');
    for (let i = 0; i < 9; i++) await fireEvent.keyDown(window, { key: '+' });
    const svg = screen.getByTestId('move-box');
    const out = screen.getByTestId('changes');
    svg.getBoundingClientRect = () => new DOMRect(0, 0, 100, 100);
    const view = screen.getByTestId('overlay-view');
    const sc = Number(view.dataset.scale);
    const vx = Number(view.dataset.x);
    const vy = Number(view.dataset.y);
    // The box covers the photo, zoomed in far enough that its middle is clear of every handle:
    // press there and drag one photo pixel right.
    const at = (px: number, py: number) => ({ pointerId: 5, button: 0, clientX: vx + px * sc, clientY: vy + py * sc, pointerType: 'mouse' });
    await fireEvent.pointerDown(svg, at(2, 1.5));
    await fireEvent.pointerMove(svg, at(3, 1.5));
    expect(out.dataset.last).toBe('1,0');
    await fireEvent.pointerUp(svg, at(3, 1.5));
    expect(out.dataset.ended).toBe('1,0');
  });
});
