import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import ProgressLine from '../lib/components/ProgressLine.svelte';
import { finding } from '../lib/finding.svelte';
import { createWizard } from '../lib/wizard.svelte';
import { assertPlainText } from './plainText';

describe('wizard', () => {
  it('startsOnWelcomeWithoutStep', () => {
    const w = createWizard();
    expect(w.screen).toBe('welcome');
    expect(w.step).toBeNull();
    expect(w.canGoBack).toBe(false);
  });

  it('stepsFollowScreens', () => {
    const w = createWizard();
    const steps = (['add', 'board', 'remove', 'done'] as const).map((s) => {
      w.go(s);
      return w.step;
    });
    expect(steps).toEqual([1, 3, 5, 6]);
    w.go('settings');
    expect(w.step).toBeNull();
    w.go('saved');
    expect(w.step).toBeNull();
    w.go('about');
    expect(w.step).toBeNull();
  });

  it('sixSteps', () => {
    const w = createWizard();
    const steps = (['add', 'finding', 'board', 'choose', 'remove', 'done'] as const).map((s) => {
      w.go(s);
      return w.step;
    });
    expect(steps).toEqual([1, 2, 3, 4, 5, 6]);
  });

  it('restartClearsTheBoardFields', () => {
    const w = createWizard();
    expect(w.shown).toEqual({ group: null, photo: null });
    w.go('board');
    w.shown = { group: 2, photo: 7 };
    finding.groups = [{ number: 1, photos: 3 }];
    finding.note = 'done';
    w.restart();
    expect(w.shown).toEqual({ group: null, photo: null });
    expect(finding.groups).toEqual([]);
    expect(finding.note).toBeNull();
    expect(w.screen).toBe('add');
  });

  it('backKeepsState', () => {
    const w = createWizard();
    w.go('add');
    w.go('board');
    w.shown = { group: 2, photo: 7 };
    w.go('choose');
    w.go('settings');
    w.back();
    expect(w.screen).toBe('choose');
    w.back();
    expect(w.screen).toBe('board');
    expect(w.shown).toEqual({ group: 2, photo: 7 });
    w.back();
    expect(w.screen).toBe('add');
    w.back();
    expect(w.screen).toBe('welcome');
    w.back();
    expect(w.screen).toBe('welcome');
  });

  it('goingToTheSameScreenAddsNoBackStep', () => {
    const w = createWizard();
    w.go('add');
    w.go('add');
    w.back();
    expect(w.screen).toBe('welcome');
  });

  it('restartClearsTheLastSet', () => {
    const w = createWizard();
    w.go('board');
    w.go('done');
    w.savedGroups = [1];
    w.report = { done: [], failed: [], cancelled: false };
    w.resultIndex = 3;
    w.restart();
    expect(w.savedGroups).toEqual([]);
    expect(w.report).toBeNull();
    expect(w.resultIndex).toBe(0);
    expect(w.screen).toBe('add');
    expect(w.canGoBack).toBe(false);
  });

  it('progressLineMarksDoneSteps', () => {
    const { container } = render(ProgressLine, { step: 3 });
    const items = [...container.querySelectorAll('li')];
    expect(items.map((li) => li.dataset.state)).toEqual(['done', 'done', 'current', 'todo', 'todo', 'todo']);
    expect(items[2].getAttribute('aria-current')).toBe('step');
    expect(items.filter((li) => li.hasAttribute('aria-current'))).toHaveLength(1);
    expect(container.textContent?.replace(/\s+/g, ' ').trim()).toBe(
      '1 Add photos > 2 Finding watermarks > 3 Check the groups > 4 Choose photos to clean > 5 Remove > 6 Done',
    );
    assertPlainText(container);
  });
});
