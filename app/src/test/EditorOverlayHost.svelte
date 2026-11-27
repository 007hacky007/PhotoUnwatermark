<script lang="ts">
  // A bare editor with an overlay, for the editor tests: the overlay shows the view it was given
  // and a move box whose changes are written into the data attributes.
  import { onMount } from 'svelte';
  import Editor from '../lib/editor/Editor.svelte';
  import MoveBox from '../lib/editor/MoveBox.svelte';
  import { boxFor } from '../lib/editor/moveBox';
  import { IDENTITY_SPOT } from '../lib/editor/affine';
  import type { Area, Rect } from '../lib/editor/paint';
  import type { Spot } from '../lib/types';

  let { area, onCommit }: { area: Area; onCommit?: (r: Rect) => void } = $props();

  const W = 4;
  const H = 3;
  let editor: Editor;
  let last = $state('none');
  let ended = $state('none');
  const box = boxFor({ x: 0, y: 0, w: W, h: H }, IDENTITY_SPOT);
  const text = (d: Spot) => `${d.c},${d.f}`;

  onMount(() => editor.setArea(area));
</script>

<Editor bind:this={editor} photoId={1} {onCommit}>
  {#snippet overlay(v)}
    <div data-testid="overlay-view" data-scale={v.scale} data-x={v.x} data-y={v.y}></div>
    <MoveBox {box} view={v} onChange={(d) => (last = text(d))} onEnd={(d) => (ended = text(d))} />
  {/snippet}
</Editor>
<output data-testid="changes" data-last={last} data-ended={ended}></output>
