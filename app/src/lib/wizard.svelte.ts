// Which screen the app shows, and the way back. State the screens share lives here, so going
// back never loses work.

import { forgetDrawings } from './board/drawings.svelte';
import { resetFinding } from './finding.svelte';
import type { PhotoId, RemoveReport } from './types';

export type Screen =
  | 'welcome'
  | 'add'
  | 'finding'
  | 'board'
  | 'choose'
  | 'remove'
  | 'done'
  | 'saved'
  | 'settings'
  | 'about';

/** The wizard step of each screen (1-6), or null for screens outside the steps. */
const STEPS: Record<Screen, number | null> = {
  welcome: null,
  add: 1,
  finding: 2,
  board: 3,
  choose: 4,
  remove: 5,
  done: 6,
  saved: null,
  settings: null,
  about: null,
};

export class Wizard {
  screen: Screen = $state('welcome');
  /** True while a long job runs; the header then hides the Settings button. */
  busy = $state(false);
  /** How the last removal went, for step 5. */
  report: RemoveReport | null = $state(null);
  /** The result step 5 shows. */
  resultIndex = $state(0);
  /** The groups whose watermark step 5 saved. */
  savedGroups: number[] = $state([]);
  /** What the board shows: the group whose row is open and the photo in the editor. */
  shown: { group: number | null; photo: PhotoId | null } = $state({ group: null, photo: null });
  #history: Screen[] = $state([]);

  get step(): number | null {
    return STEPS[this.screen];
  }

  get canGoBack(): boolean {
    return this.#history.length > 0;
  }

  go(screen: Screen): void {
    if (screen === this.screen) return;
    this.#history.push(this.screen);
    this.screen = screen;
  }

  /** The screen before the current one; does nothing on the first screen. */
  back(): void {
    const previous = this.#history.pop();
    if (previous !== undefined) this.screen = previous;
  }

  /** A new set: Add photos, with nothing from the last set and no way back to it. */
  restart(): void {
    this.savedGroups = [];
    this.report = null;
    this.resultIndex = 0;
    this.shown = { group: null, photo: null };
    resetFinding();
    forgetDrawings();
    this.#history = [];
    this.screen = 'add';
  }
}

export function createWizard(): Wizard {
  return new Wizard();
}

/** The app's wizard. */
export const wizard = createWizard();
