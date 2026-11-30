<script lang="ts">
  // Where the work runs: "Using graphics card (fast)" (Windows), "Using Neural Engine (fast)"
  // (Macs) or "Using processor (slower) - why?". Before any model is loaded it shows nothing,
  // except in Settings ("Not started yet").
  import { onMount } from 'svelte';
  import { appStatus, deviceFix, deviceStatus, downloadHelper } from '../api';
  import { copy } from '../copy';
  import { stopJob } from '../jobs.svelte';
  import type { DeviceFix, DeviceStatus, UserError } from '../types';
  import WhyDialog from './WhyDialog.svelte';

  type Props = {
    inSettings?: boolean;
    /** The system name from `appStatus`; asked for when left out. */
    platform?: string;
    /** Change it to ask for the status again (after models load, say). */
    refresh?: number;
    /** Called after a fix was applied (it may have changed the settings). */
    onChange?: () => void;
  };

  let { inSettings = false, platform, refresh = 0, onChange }: Props = $props();

  let status: DeviceStatus | null = $state(null);
  let system: string | null = $state(null);
  let open = $state(false);
  let working = $state(false);
  let error: string | null = $state(null);
  /** The graphics card helper download, while it runs: bytes done and in all. */
  let helper: { done: number; total: number } | null = $state(null);
  /** Its call, so Cancel names exactly its ticket. */
  let helperCall: Promise<void> | null = null;
  /** Counts requests, so an answer that arrives after a newer request is dropped. */
  let asked = 0;

  const known = $derived(platform ?? system);
  const fast = $derived(known === 'macos' ? copy.device.neuralEngine : copy.device.gpu);

  onMount(() => {
    if (platform !== undefined) return;
    appStatus()
      .then((s) => (system = s.platform))
      .catch(() => (system = ''));
  });

  async function load() {
    const mine = ++asked;
    try {
      const next = await deviceStatus();
      if (mine === asked) status = next;
    } catch {
      // Without an answer the chip stays as it was; it is a hint, not a control.
    }
  }

  $effect(() => {
    void refresh;
    void load();
  });

  function show() {
    error = null;
    open = true;
  }

  /** A fix in flight keeps the dialog open, so its outcome is always seen. */
  function close() {
    if (!working) open = false;
  }

  /** The helper fix downloads it (with a progress bar); the others go to `deviceFix`. */
  async function apply(chosen: DeviceFix) {
    if (typeof chosen !== 'object') return deviceFix(chosen);
    helper = { done: 0, total: chosen.downloadHelper.bytes };
    helperCall = downloadHelper((p) => (helper = { done: p.doneBytes, total: p.totalBytes }));
    await helperCall;
  }

  async function stopHelper() {
    // The download itself reports how it ended.
    if (helperCall !== null) await stopJob(helperCall);
  }

  async function fix(chosen: DeviceFix) {
    working = true;
    error = null;
    try {
      await apply(chosen);
    } catch (e) {
      error = (e as Partial<UserError> | null)?.message || copy.device.fixFailed;
      return;
    } finally {
      working = false;
      helper = null;
      helperCall = null;
    }
    open = false;
    await load();
    onChange?.();
  }
</script>

{#if status !== null && known !== null}
  {#if status.state === 'notStarted'}
    {#if inSettings}
      <span class="chip">{copy.device.notStarted}</span>
    {/if}
  {:else if status.state === 'gpu' && status.reason === null}
    <span class="chip fast">{fast}</span>
  {:else}
    <button
      type="button"
      class="chip"
      class:fast={status.state === 'gpu'}
      class:slow={status.state === 'cpu'}
      aria-haspopup="dialog"
      onclick={show}
    >
      <span>{status.state === 'gpu' ? fast : copy.device.cpu}</span>
      <span class="info" aria-hidden="true">{copy.device.infoGlyph}</span>
    </button>
  {/if}
  {#if open}
    <WhyDialog {status} platform={known} onFix={fix} onClose={close} {working} {error} {helper} onStopHelper={stopHelper} />
  {/if}
{/if}

<style>
  .chip {
    display: inline-block;
    padding: var(--space-1) var(--space-3);
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface);
    color: var(--text-muted);
    font-size: var(--text-small);
  }
  .fast {
    color: var(--text);
  }
  button.chip {
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    cursor: pointer;
  }
  button.chip:hover {
    border-color: var(--accent);
  }
  button.chip:hover span:first-child {
    text-decoration: underline;
  }
  button.slow {
    border-color: var(--warning);
    color: var(--text);
  }
  /* The "there is more" mark: a small circled i. */
  .info {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 1.1em;
    height: 1.1em;
    border: 1px solid currentColor;
    border-radius: 50%;
    font-size: 0.85em;
    font-style: italic;
    font-weight: 600;
    line-height: 1;
  }
</style>
