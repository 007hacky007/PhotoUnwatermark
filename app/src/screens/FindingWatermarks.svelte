<script lang="ts">
  import { onMount } from 'svelte';
  import { clearBoard } from '../lib/api';
  import { forgetDrawings } from '../lib/board/drawings.svelte';
  import Waiting from '../lib/components/Waiting.svelte';
  import { copy } from '../lib/copy';
  import { finding, startFinding, stopFinding } from '../lib/finding.svelte';
  import type { UserError } from '../lib/types';
  import type { Wizard } from '../lib/wizard.svelte';

  let { wizard }: { wizard: Wizard } = $props();

  let error: string | null = $state(null);
  let missingData = $state(false);
  let leaving = $state(false);
  /** Set once the screen is left (Back or the hand-over): late results change nothing here. */
  let gone = false;

  function messageOf(e: unknown): string {
    const message = (e as Partial<UserError> | null)?.message;
    return typeof message === 'string' && message !== '' && finding.error !== null ? message : copy.finding.findFailed;
  }

  /** The board takes over; finding goes on there in the background. */
  function handOver() {
    if (gone) return;
    gone = true;
    wizard.go('board');
  }

  onMount(() => {
    startFinding().then(handOver, (e) => {
      if (gone) return;
      error = messageOf(e);
      missingData = (e as Partial<UserError> | null)?.missingData === true;
    });
    return () => {
      gone = true;
    };
  });

  // The first group is the moment to hand over, without stopping anything.
  $effect(() => {
    if (finding.groups.length > 0 && error === null) handOver();
  });

  async function back() {
    if (leaving) return;
    leaving = true;
    gone = true;
    try {
      await stopFinding();
      await clearBoard();
      forgetDrawings();
    } catch (e) {
      leaving = false;
      error = (e as Partial<UserError> | null)?.message || copy.finding.findFailed;
      return;
    }
    wizard.go('add');
  }

  function downloadAgain() {
    wizard.go('welcome');
  }

  const sentence = $derived(
    finding.loading !== null ? copy.loading.finder : copy.finding.line(finding.groups, finding.left),
  );
  const fraction = $derived(finding.loading !== null ? finding.loading : finding.fraction);
</script>

<section class="finding">
  <h1>{copy.finding.title}</h1>
  {#if error !== null}
    <p class="error" role="alert">{error}</p>
    <div class="buttons">
      <button type="button" onclick={back} disabled={leaving}>{copy.common.back}</button>
      {#if missingData}
        <button type="button" class="primary" onclick={downloadAgain}>{copy.common.downloadAgain}</button>
      {/if}
    </div>
  {:else}
    <Waiting {sentence} {fraction} onCancel={back} cancelLabel={copy.common.back} />
  {/if}
</section>

<style>
  .finding {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-6) var(--space-4);
  }
  h1 {
    margin: 0;
    font-size: var(--text-large);
  }
  .error {
    margin: 0;
    color: var(--danger);
  }
  .buttons {
    display: flex;
    gap: var(--space-2);
  }
</style>
