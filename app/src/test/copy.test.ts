import { describe, expect, it } from 'vitest';
import { copy } from '../lib/copy';
import { assertPlainText, plainTextProblems } from './plainText';

/** Sample arguments for the functions that do not take numbers or names. */
const SAMPLES: Record<string, unknown[][]> = {
  'copy.finding.line': [
    [[], 0],
    [[{ number: 1, photos: 1 }], 0],
    [[{ number: 1, photos: 140 }, { number: 2, photos: 52 }], 38],
  ],
  'copy.finding.strip': [
    [[], 5],
    [[{ number: 1, photos: 1 }], 0],
    [[{ number: 1, photos: 140 }, { number: 2, photos: 52 }], 38],
  ],
  'copy.board.needDrawing': [[[2]], [[2, 3]]],
  'copy.groups.line': [
    [[], 1],
    [[{ number: 1, photos: 1 }], 0],
    [[{ number: 1, photos: 140 }, { number: 2, photos: 52 }], 38],
    [[{ number: 1, photos: 5 }], 0, 1],
    [[{ number: 1, photos: 140 }, { number: 2, photos: 52 }], 38, 2],
  ],
};

/** Every string in `copy`, with each function called for a few sample values. */
function allTexts(value: unknown, path = 'copy'): [string, string][] {
  if (typeof value === 'string') return [[path, value]];
  if (typeof value === 'function' && SAMPLES[path]) {
    return SAMPLES[path].map((args) => [`${path}(${JSON.stringify(args)})`, String(value(...args))] as [string, string]);
  }
  if (typeof value === 'function') {
    const samples = [0, 1, 2, 37, 118, 1024];
    return samples.map((n) => {
      const args = Array.from({ length: value.length }, (_, i) => n + i);
      return [`${path}(${args.join(', ')})`, String(value(...args))] as [string, string];
    });
  }
  if (Array.isArray(value)) return value.flatMap((v, i) => allTexts(v, `${path}[${i}]`));
  if (value !== null && typeof value === 'object') {
    return Object.entries(value).flatMap(([k, v]) => allTexts(v, `${path}.${k}`));
  }
  throw new Error(`${path} is neither text nor a function`);
}

describe('copy', () => {
  it('noBannedWords', () => {
    const texts = allTexts(copy);
    expect(texts.length).toBeGreaterThan(20);
    for (const [path, text] of texts) {
      expect(text.trim(), path).not.toBe('');
      expect(plainTextProblems(text), `${path}: ${text}`).toEqual([]);
    }
  });

  it('exactBoardCopy', () => {
    const a = copy.addPhotos;
    expect(a.heading).toBe('Add every photo you have with this watermark');
    expect(a.intro).toBe(
      'Also the ones you do not want cleaned. The app learns what the watermark looks like by comparing photos: the more photos with the same watermark, the better it finds it. You pick which photos to clean in step 4.',
    );
    expect(a.sizeNote).toBe('Photos are compared only with photos of the same size.');
    expect(a.sizeLabel(6000, 4000, 12)).toBe('6000 x 4000: 12 photos');
    expect(a.sizeLabel(6000, 4000, 1)).toBe('6000 x 4000: 1 photo');
    expect(a.verdict.tooFew(3)).toBe('Too few to compare. Add 3 more.');
    expect(a.verdict.start(5)).toBe('Enough to start. Add 5 more for good results.');
    expect([a.verdict.good, a.verdict.veryGood]).toEqual(['Good', 'Very good']);
    expect([a.findWatermarks, a.backToGroups]).toEqual(['Find watermarks', 'Back to the groups']);

    const f = copy.finding;
    const two = [
      { number: 1, photos: 140 },
      { number: 2, photos: 52 },
    ];
    expect(f.title).toBe('Finding watermarks');
    expect(f.line(two, 38)).toBe(
      'Found 2 watermarks so far. Group 1: 140 photos. Group 2: 52 photos. Still looking at 38 photos.',
    );
    expect(f.line([], 0)).toBe('No watermark found yet.');
    expect(f.line([], 4)).toBe('No watermark found yet. Still looking at 4 photos.');
    expect(f.line([{ number: 1, photos: 1 }], 0)).toBe('Found 1 watermark so far. Group 1: 1 photo.');
    expect(f.findFailed).toBe('The watermarks could not be found.');
    expect(f.strip(two, 38)).toBe(
      'Finding watermarks: found 2 so far. Group 1: 140 photos. Group 2: 52 photos. Still looking at 38 photos.',
    );
    expect(f.strip([], 3)).toBe('Finding watermarks: none found yet. Still looking at 3 photos.');
    expect(f.stopLooking).toBe('Stop looking');
    expect(f.done(3, 12)).toBe('Finding done: 3 groups, 12 photos not grouped.');
    expect(f.done(1, 1)).toBe('Finding done: 1 group, 1 photo not grouped.');
    expect(f.done(3, 0)).toBe('Finding done: 3 groups.');
    expect(f.waiting).toBe('Waiting for the search to finish');

    const b = copy.board;
    expect(b.banner(2, 5)).toBe(
      'Group 2: one drawing for all 5 photos in this row. Painting on any of them changes it on every one of them.',
    );
    expect(b.banner(2, 1)).toBe('Group 2: one drawing for the photo in this row.');
    expect(b.groupLabel(2)).toBe('Group 2');
    expect(b.groupLabel(2, null)).toBe('Group 2');
    expect(b.groupLabel(2, 'Studio')).toBe('Group 2: Studio');
    expect([b.hasDrawing, b.noDrawing, b.notGrouped, b.newGroupRow, b.unsure]).toEqual([
      'Has a drawing',
      'No drawing yet',
      'Not grouped',
      'Drop photos here to start a new group',
      '?',
    ]);
    expect(b.unsureLabel).toBe('Not sure the watermark is here. Click to look.');
    expect([b.moved, b.putBack]).toEqual(['moved by you', 'Put it back where it was found']);
    expect(b.likely(3)).toBe('3 worth a glance');
    expect(b.likelyTip).toBe('Probably right. Worth a glance.');
    expect([b.moveThis, b.moveAll]).toEqual(['Move drawing on this photo', 'Move drawing on all photos']);
    expect(b.boxHint).toBe(
      'Drag inside the box to move it, a corner to resize (hold Shift to stretch), the round handle to turn.',
    );
    expect([b.copyFrom, b.copyAdd, b.copyCancel, b.preview]).toEqual([
      'Copy drawing from...',
      "Add to this group's drawing",
      'Cancel',
      'Preview on this photo',
    ]);
    expect(b.copySaved('Studio')).toBe('Saved: Studio');
    expect(b.lookFor(38)).toBe('Look for this watermark in the 38 not grouped photos');
    expect(b.lookFor(1)).toBe('Look for this watermark in the 1 not grouped photo');
    expect(b.looking(4, 38)).toBe('Looking in the not grouped photos... 4 of 38');
    expect(b.lookFound(3)).toBe('3 photos added to this group.');
    expect(b.lookFound(1)).toBe('1 photo added to this group.');
    expect(b.lookFound(0)).toBe('No more photos found.');
    expect([b.moveTo, b.moveToNew, b.undo, b.addMore, b.next]).toEqual([
      'Move to group...',
      'A new group',
      'Undo move',
      'Add more photos',
      'Next: choose photos to clean',
    ]);
    expect(b.selected(2)).toBe('2 photos selected');
    expect(b.needLook(3)).toBe('3 photos with a ? need a look: click them or drag them out.');
    expect(b.needLook(1)).toBe('1 photo with a ? needs a look: click it or drag it out.');
    expect(b.needDrawing([2])).toBe('Group 2 has no drawing yet: paint the watermark on one of its photos.');
    expect(b.needDrawing([2, 3])).toBe(
      'Groups 2, 3 have no drawing yet: paint the watermark on one of their photos.',
    );
    expect(b.capped(6)).toBe('The search stopped after 6 rounds. Photos it did not reach are in Not grouped.');
    expect(b.stopped).toBe('Finding was stopped. Photos it did not reach are in Not grouped.');
    expect(b.notGroupedPhoto).toBe(
      'This photo is in no group. Drag it into a group, or onto the new group row, to paint its watermark.',
    );
    expect(b.emptyGroup).toBe('This group has no photos yet. Drag photos here.');
    expect([b.loadFailed, b.moveFailed, b.shapeFailed, b.lookFailed]).toEqual([
      'The groups could not be shown.',
      'The photos could not be moved.',
      'The drawing could not be kept.',
      'The watermark could not be looked for.',
    ]);

    const c = copy.choose;
    expect(c.heading).toBe('Which photos should be cleaned?');
    expect(c.intro).toBe('Photos you do not pick were still used to find the watermark; they are left as they are.');
    expect(c.picked(3, 10)).toBe('3 of 10 picked');
    expect([c.pickAll, c.pickNone]).toEqual(['Pick all', 'Pick none']);
    expect(c.pickOne('a.jpg')).toBe('Pick a.jpg');
    expect(c.notGrouped(4)).toBe('Not grouped: 4 photos, not cleaned. Back to put them in a group.');
    expect(c.clean(1)).toBe('Clean 1 photo');
    expect(c.clean(8)).toBe('Clean 8 photos');
  });

  it('exactSpecCopy', () => {
    const line = copy.steps.map((s, i) => `${i + 1} ${s}`).join(' > ');
    expect(line).toBe(
      '1 Add photos > 2 Finding watermarks > 3 Check the groups > 4 Choose photos to clean > 5 Remove > 6 Done',
    );
    expect(copy.checkWatermark.help).toBe(
      'We found the watermark and painted it red. Use the Brush to paint over anything we missed and the Eraser to clean up anything that is not watermark.',
    );
    expect(copy.tools).toEqual({ hand: 'Hand', brush: 'Brush', eraser: 'Eraser', rectangle: 'Rectangle' });
    expect(copy.checkWatermark.preview).toBe('Preview on this photo');
    expect(copy.checkWatermark.looksRight).toBe('Looks right →');
    expect(copy.checkAll.removeFrom(118)).toBe('Remove watermark from 118 photos');
    expect(copy.done.openFolder).toBe('Open folder');
    expect(copy.done.saveWatermark).toBe('Save this watermark for next time');
    expect(copy.done.startNewSet).toBe('Start a new set');
    expect(copy.addPhotos.offer('Studio')).toBe('These look like Studio. Use it?');
    expect(copy.checkAll.summary(118, 120, 2)).toBe('Found in 118 of 120 photos. 2 need a look.');
    expect(copy.loading.remover).toBe('Getting the watermark remover ready...');
    expect(copy.loading.finder).toBe('Getting the watermark finder ready...');
    expect(copy.device.gpu).toBe('Using graphics card (fast)');
    expect(copy.device.cpu).toBe('Using processor (slower) - why?');
    expect(copy.device.fixes.downloadHelper(120)).toBe('Download GPU helper (120 MB)');
    expect(copy.device.fixes.tryAgain).toBe('Try again');
    expect(copy.device.fixes.useProcessor).toBe('Use processor anyway');

    const g = copy.groups;
    expect(g.checkHeading(2)).toBe('Group 2: check the watermark');
    expect(g.checkAllHeading(2)).toBe('Group 2: check all photos');
    expect(g.label(3)).toBe('Group 3');
    expect(g.noGroup).toBe('No group yet');
    expect(g.notInGroup).toBe('Not in a group yet');
    expect(
      g.line(
        [
          { number: 1, photos: 140 },
          { number: 2, photos: 52 },
        ],
        38,
      ),
    ).toBe('Group 1: 140 photos. Group 2: 52 photos. 38 photos have no group yet.');
    expect(g.line([{ number: 1, photos: 1 }], 1)).toBe('Group 1: 1 photo. 1 photo has no group yet.');
    expect(g.line([{ number: 1, photos: 140 }], 0)).toBe('Group 1: 140 photos.');
    expect(g.line([{ number: 1, photos: 5 }], 0, 1)).toBe('Group 1: 5 photos. 1 photo could not be opened.');
    expect(g.line([{ number: 1, photos: 5 }], 3, 2)).toBe(
      'Group 1: 5 photos. 3 photos have no group yet. 2 photos could not be opened.',
    );
    expect(g.findNext(38)).toBe('Find the next watermark in these 38');
    expect(g.findNext(1)).toBe('Find the next watermark in this photo');
    expect(g.useSaved).toBe('Use a saved watermark...');
    expect(g.leaveOut).toBe('Leave them out');
    expect(g.confirmLeftovers(38, 192)).toBe(
      '38 photos have no group yet. Remove from the 192 photos in groups and leave the 38 out?',
    );
    expect(g.confirmLeftovers(1, 192)).toBe(
      '1 photo has no group yet. Remove from the 192 photos in groups and leave it out?',
    );
    expect(g.confirmLeftovers(2, 1)).toBe(
      '2 photos have no group yet. Remove from the 1 photo in groups and leave the 2 out?',
    );
    expect(g.confirmRemove).toBe('Remove');
    expect(g.nextFailed).toBe('The next watermark could not be looked for.');

    const w = copy.checkWatermark;
    expect(w.notFoundHere).toBe('The watermark was not found on this photo.');
    expect(w.unsureHere).toBe('Not sure the watermark is here on this photo.');
    expect(w.placing).toBe('Finding the watermark on this photo...');
    expect(w.placeFailed).toBe('The watermark area could not be shown on this photo.');

    expect(copy.saved.useForThese).toBe('Use for these photos');
    expect(copy.saved.useOne('Studio')).toBe('Use Studio for these photos');
    expect(copy.saved.useFailed).toBe('The saved watermark could not be used.');

    expect(copy.done.leftOut(38)).toBe('Left out: 38 photos');
    expect(copy.done.leftOut(1)).toBe('Left out: 1 photo');
    expect(copy.done.groupName(2)).toBe('Name for the saved watermark of group 2');
    expect(copy.done.groupDefault('Watermark from 2026-11-26', 2)).toBe('Watermark from 2026-11-26 (group 2)');
    expect(copy.done.editedName('Studio')).toBe('Studio (edited)');
    expect(copy.done.savedGroup(2)).toBe('Group 2: saved');
  });

  it('countsReadNaturally', () => {
    expect(copy.checkAll.removeFrom(1)).toBe('Remove watermark from 1 photo');
    expect(copy.checkAll.summary(120, 120, 0)).toBe('Found in 120 of 120 photos.');
    expect(copy.checkAll.summary(0, 1, 1)).toBe('Found in 0 of 1 photo. 1 needs a look.');
  });
});

describe('plainText', () => {
  it('watermarkIsFineButJargonIsNot', () => {
    expect(plainTextProblems('Remove the watermark. Watermarks too.')).toEqual([]);
    expect(plainTextProblems('Edit the Mask')).not.toEqual([]);
    expect(plainTextProblems("mark it")).not.toEqual([]);
    expect(plainTextProblems('UNMARK')).not.toEqual([]);
    expect(plainTextProblems('Inpainting...')).not.toEqual([]);
    expect(plainTextProblems('ONNX model')).not.toEqual([]);
    expect(plainTextProblems('Dilated area')).not.toEqual([]);
    expect(plainTextProblems('slow \u2013 why')).not.toEqual([]);
    expect(plainTextProblems('\u22121')).not.toEqual([]);
    expect(plainTextProblems('slow - why? → ...')).toEqual([]);
    for (const word of ['masks', 'Masked', 'MASKING', 'marks', 'Marked', 'marking', 'Unmarked']) {
      expect(plainTextProblems(`Photo ${word} here`), word).not.toEqual([]);
    }
    expect(plainTextProblems('Watermarks, watermarked and WATERMARK photos')).toEqual([]);
    for (const dash of ['\ufe58', '\ufe63', '\uff0d']) {
      expect(plainTextProblems(`a ${dash} b`), dash).not.toEqual([]);
    }
  });

  it('checksShownAttributes', () => {
    const ok = document.createElement('div');
    ok.innerHTML = '<button title="Brush" aria-label="Brush">B</button><img alt="Your photo">';
    expect(() => assertPlainText(ok)).not.toThrow();
    for (const html of [
      '<button title="Mask">B</button>',
      '<button aria-label="Threshold">B</button>',
      '<input placeholder="Name \u2014 here">',
      '<img alt="tensor">',
      '<p>Segmenting...</p>',
    ]) {
      const el = document.createElement('div');
      el.innerHTML = html;
      expect(() => assertPlainText(el), html).toThrow(/Not plain text/);
    }
  });
});
