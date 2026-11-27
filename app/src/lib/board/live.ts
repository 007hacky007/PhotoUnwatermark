// Keeping the board in step with a finding that runs in the background.

import type { BoardState, PhotoId } from '../types';

export const REFRESH_MS = 250;
/** How long a new group or photo stays highlighted. */
export const ARRIVAL_MS = 2000;

/**
 * What is new in `next`: groups it lists that `prev` did not, and photos that are in a group in
 * `next` and were in none in `prev`. Nothing for the first state.
 */
export function arrivals(prev: BoardState | null, next: BoardState): { groups: number[]; photos: PhotoId[] } {
  if (prev === null) return { groups: [], photos: [] };
  const knownGroups = new Set(prev.groups.map((g) => g.number));
  const grouped = new Set(prev.groups.flatMap((g) => g.photos.map((p) => p.id)));
  return {
    groups: next.groups.map((g) => g.number).filter((n) => !knownGroups.has(n)),
    photos: next.groups.flatMap((g) => g.photos.map((p) => p.id)).filter((id) => !grouped.has(id)),
  };
}

/**
 * Loads the board when a finding event says it changed, at most once per `wait`, and once more
 * after the last request. An answer older than one already applied is dropped.
 */
export class Refresher {
  #load: () => Promise<BoardState>;
  #apply: (s: BoardState, seq: number) => void;
  #wait: number;
  #lastStart = -Infinity;
  #timer: ReturnType<typeof setTimeout> | null = null;
  #started = 0;
  #applied = 0;
  #stopped = false;

  constructor(load: () => Promise<BoardState>, apply: (s: BoardState, seq: number) => void, wait = REFRESH_MS) {
    this.#load = load;
    this.#apply = apply;
    this.#wait = wait;
  }

  /** The board changed (as of finding revision `_revision`). */
  want(_revision: number): void {
    if (this.#stopped || this.#timer !== null) return;
    const due = this.#lastStart + this.#wait;
    const now = Date.now();
    if (now >= due) {
      this.now();
    } else {
      this.#timer = setTimeout(() => {
        this.#timer = null;
        this.now();
      }, due - now);
    }
  }

  /** Loads at once, whatever the wait. Returns the number of this load; `apply` gets the number of the load it answers. */
  now(): number {
    if (this.#stopped) return this.#started;
    this.#lastStart = Date.now();
    const seq = ++this.#started;
    this.#load().then(
      (state) => {
        if (this.#stopped || seq < this.#applied) return;
        this.#applied = seq;
        this.#apply(state, seq);
      },
      () => {
        // The caller of `load` reports a failure; a missed refresh is made up by the next.
      },
    );
    return seq;
  }

  /** No more loads, and no answer is applied. */
  stop(): void {
    this.#stopped = true;
    if (this.#timer !== null) clearTimeout(this.#timer);
    this.#timer = null;
  }
}
