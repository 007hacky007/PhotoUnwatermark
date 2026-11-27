<script lang="ts">
  // The move box over a photo: the drawing's box, four corner handles and a round turn handle,
  // drawn in SVG in screen pixels. A drag that starts on the box or a handle changes the box
  // (the change is relative to the box as it was at the start); any other pointer goes on to
  // the editor under it, so Hand still moves the photo.
  import { IDENTITY_SPOT } from './affine';
  import { gesture, hit, turnHandle, type Box, type Handle } from './moveBox';
  import type { Spot } from '../types';
  import { toImage, toScreen, type View } from './view';

  type Props = {
    box: Box;
    view: View;
    /** While dragging: the change since the drag began, in photo edit pixels. */
    onChange: (d: Spot) => void;
    /** The drag ended with this change. */
    onEnd: (d: Spot) => void;
  };

  let { box, view, onChange, onEnd }: Props = $props();

  /** How close a pointer must be to a handle, in screen pixels. */
  const GRAB = 10;
  const HANDLE = 5;

  let svg: SVGSVGElement;
  let drag: { handle: Handle; box: Box; from: [number, number]; pointerId: number } | null = null;
  let dragging = $state(false);

  const screen = $derived(box.corners.map((c) => toScreen(view, c[0], c[1])));
  const outline = $derived(screen.map((p) => p.join(',')).join(' '));
  const turn = $derived(toScreen(view, ...turnHandle(box, GRAB / view.scale)));
  const topMiddle = $derived([(screen[0][0] + screen[1][0]) / 2, (screen[0][1] + screen[1][1]) / 2]);

  function point(e: PointerEvent): [number, number] {
    const r = svg.getBoundingClientRect();
    return toImage(view, e.clientX - r.left, e.clientY - r.top);
  }

  function down(e: PointerEvent) {
    if (e.button !== 0 || drag) return;
    const from = point(e);
    const handle = hit(box, from, GRAB / view.scale);
    if (!handle) return;
    e.stopPropagation();
    e.preventDefault();
    drag = { handle, box, from, pointerId: e.pointerId };
    dragging = true;
    svg.setPointerCapture?.(e.pointerId);
  }

  function change(e: PointerEvent): Spot | null {
    if (!drag || e.pointerId !== drag.pointerId) return null;
    return gesture(drag.handle, drag.box, drag.from, point(e), e.shiftKey);
  }

  function move(e: PointerEvent) {
    const d = change(e);
    if (!d) return;
    e.stopPropagation();
    onChange(d);
  }

  function up(e: PointerEvent) {
    const d = change(e);
    if (!d || !drag) return;
    e.stopPropagation();
    drag = null;
    dragging = false;
    onEnd(d);
  }

  function cancel(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.pointerId) return;
    // A cancelled drag puts the box back.
    drag = null;
    dragging = false;
    onEnd(IDENTITY_SPOT);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<svg
  bind:this={svg}
  class="box"
  class:dragging
  data-testid="move-box"
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={cancel}
>
  <polygon points={outline} class="edge" />
  <line x1={topMiddle[0]} y1={topMiddle[1]} x2={turn[0]} y2={turn[1]} class="stem" />
  {#each screen as p, i (i)}
    <rect class="corner" x={p[0] - HANDLE} y={p[1] - HANDLE} width={HANDLE * 2} height={HANDLE * 2} />
  {/each}
  <circle class="turn" cx={turn[0]} cy={turn[1]} r={HANDLE + 1} />
</svg>

<style>
  .box {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    overflow: visible;
    pointer-events: auto;
    touch-action: none;
  }
  .edge {
    fill: rgb(47 111 222 / 8%);
    stroke: var(--accent);
    stroke-width: 2;
    vector-effect: non-scaling-stroke;
  }
  .stem {
    stroke: var(--accent);
    stroke-width: 1.5;
  }
  .corner,
  .turn {
    fill: var(--surface);
    stroke: var(--accent);
    stroke-width: 2;
  }
  .dragging {
    cursor: grabbing;
  }
</style>
