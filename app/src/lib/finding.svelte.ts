// The background finding. It outlives every screen: the screen that starts it may be gone while
// the events keep coming, so the progress lives here, not in a screen. It never imports Tauri.

import { findGroups } from './api';
import { copy } from './copy';
import { stopJob } from './jobs.svelte';
import type { FindReport, GroupCount } from './types';

export type FindingNote = 'done' | 'stopped' | 'capped';

export const finding = $state({
  /** From the start of the call to its end, however it ends. */
  running: false,
  fraction: 0,
  /** How far the models are loaded (0 to 1) from the start of a call until its first finding event; null otherwise. */
  loading: null as number | null,
  groups: [] as GroupCount[],
  /** New photos in no group yet. */
  left: 0,
  revision: 0,
  report: null as FindReport | null,
  error: null as string | null,
  /** How the last finding ended, until the person closes the note. */
  note: null as FindingNote | null,
});

/** The running call and the end of it (never rejects), for `stopFinding`. */
let run: { call: Promise<FindReport>; ended: Promise<void> } | null = null;

function messageOf(e: unknown): string {
  const message = (e as { message?: unknown } | null)?.message;
  return typeof message === 'string' && message !== '' ? message : copy.finding.findFailed;
}

/**
 * Starts finding the groups and resolves with how it went. Refused (rejects) while a finding
 * runs. `running` ends with the call, never with an event: an error ends the finding without a
 * closing event.
 */
export function startFinding(): Promise<FindReport> {
  if (finding.running) return Promise.reject(new Error('Finding already runs.'));
  resetFinding();
  finding.running = true;
  finding.loading = 0;
  const call = findGroups((e) => {
    if (e.phase === 'loadingModels') {
      finding.loading = e.fraction;
      return;
    }
    if (e.phase !== 'finding') return;
    finding.loading = null;
    finding.fraction = e.fraction;
    finding.groups = e.groups;
    finding.left = e.left;
    finding.revision = e.revision;
  });
  const result = (async () => {
    try {
      const report = await call;
      finding.report = report;
      finding.note = report.stopped ? 'stopped' : report.capped ? 'capped' : 'done';
      return report;
    } catch (e) {
      finding.error = messageOf(e);
      throw e;
    } finally {
      finding.running = false;
      if (run?.call === call) run = null;
    }
  })();
  run = { call, ended: result.then(() => {}, () => {}) };
  return result;
}

/** Asks the running finding to stop; resolves once its call has ended (at once when none runs). */
export async function stopFinding(): Promise<void> {
  const current = run;
  if (!finding.running || current === null) return;
  await stopJob(current.call);
  await current.ended;
}

/** Closes the note about how the last finding ended. */
export function closeNote(): void {
  finding.note = null;
}

/** Back to nothing found: for a new set and for tests. A running call still owns `running`. */
export function resetFinding(): void {
  finding.fraction = 0;
  finding.loading = null;
  finding.groups = [];
  finding.left = 0;
  finding.revision = 0;
  finding.report = null;
  finding.error = null;
  finding.note = null;
}
