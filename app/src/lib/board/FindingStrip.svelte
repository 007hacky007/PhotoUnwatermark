<script lang="ts">
  // The strip above the rows: progress while finding runs, then how it ended.
  import { copy } from '../copy';
  import { closeNote, finding, stopFinding } from '../finding.svelte';

  /** For "Finding done: 3 groups, 12 photos not grouped." */
  let { groups, notGrouped }: { groups: number; notGrouped: number } = $props();

  /** How long the done and stopped notes stay. */
  const NOTE_MS = 6000;

  let errorClosed = $state(false);
  let stopping = $state(false);

  $effect(() => {
    if (finding.running) {
      errorClosed = false;
    } else {
      stopping = false;
    }
  });

  // Done and stopped go away by themselves; the capped note waits for Close.
  $effect(() => {
    if (finding.running || (finding.note !== 'done' && finding.note !== 'stopped')) return;
    const timer = setTimeout(closeNote, NOTE_MS);
    return () => clearTimeout(timer);
  });

  async function stop() {
    stopping = true;
    await stopFinding();
  }

  const percent = $derived(Math.round(Math.min(1, Math.max(0, finding.loading ?? finding.fraction)) * 100));
  const sentence = $derived(
    finding.loading !== null ? copy.loading.finder : copy.finding.strip(finding.groups, finding.left),
  );
</script>

{#if finding.running}
  <div class="strip" data-strip="running">
    <p class="sentence" id="strip-sentence">{sentence}</p>
    <div
      class="bar"
      role="progressbar"
      aria-labelledby="strip-sentence"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent}
    >
      <div class="fill" style:width={`${percent}%`}></div>
    </div>
    <button type="button" onclick={stop} disabled={stopping}>{copy.finding.stopLooking}</button>
  </div>
{:else if finding.note === 'done' || finding.note === 'stopped'}
  <div class="strip" data-strip={finding.note} role="status">
    <p class="sentence">{finding.note === 'done' ? copy.finding.done(groups, notGrouped) : copy.board.stopped}</p>
  </div>
{:else if finding.note === 'capped'}
  <div class="strip" data-strip="capped" role="status">
    <p class="sentence">{copy.board.capped(finding.report?.rounds ?? 0)}</p>
    <button type="button" onclick={closeNote}>{copy.common.close}</button>
  </div>
{:else if finding.error !== null && !errorClosed}
  <div class="strip" data-strip="failed" role="alert">
    <p class="sentence error">{copy.finding.findFailed}</p>
    <button type="button" onclick={() => (errorClosed = true)}>{copy.common.close}</button>
  </div>
{/if}

<style>
  .strip {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  .sentence {
    flex: 1 1 240px;
    margin: 0;
  }
  .error {
    color: var(--danger);
  }
  .bar {
    flex: 1 1 160px;
    height: 8px;
    overflow: hidden;
    border-radius: 4px;
    background: var(--track);
  }
  .fill {
    height: 100%;
    background: var(--accent);
  }
</style>
