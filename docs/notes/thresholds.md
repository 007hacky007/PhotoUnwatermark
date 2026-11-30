# Matching thresholds and detection scales (measured)

`puw_core::template` sorts every match into Found / Unsure / NotFound by its score (masked NCC of
edge maps, 0..1):

| constant | value | was |
|---|---|---|
| `FOUND` | 0.48 | 0.45 (Task 12), 0.6 (plan) |
| `UNSURE` | 0.35 | 0.35 |

A wrong Found is the worst outcome: that photo is processed with a misplaced area and nobody looks
at it. Unsure and NotFound are always shown to the user. Both thresholds therefore lean towards
the negatives.

Real photos were read from `PUW_REAL_DIR` with `puw-dev ... --real`, which prints aggregate
numbers only. Nothing from those photos is in the repository.

- Real set 1: 8 photos, 24 MP, all the same upright size (portrait after EXIF orientation), one
  faint fixed-position outline mark.
- Real set 2: 1 photo, 36 MP, large text plus a big semi-transparent logo.

## Synthetic score distributions (Task 12, `score_sweep` test)

Positives are `find` scores on photos that hold the mark, with these templates:
- fixed/01-07 (template fixed/00)
- random/01-11 (template random/00)
- 9 scaled marks
- 4 two-piece marks moved together and 4 moved apart
- 4 twin-piece cases

Results:
- Visible marks: 0.515-0.987.
  - Lowest: 0.515 fixed/05, 0.553 random/10, 0.566 fixed/03, 0.588 fixed/01.
  - The twin-piece cases score 0.610-0.790.
- random/02 scores 0.076. Its mark is near-invisible: white at alpha 0.2 on a bright background,
  a mean luma change of 6.9.
- Negatives: 120 runs, 5 templates x 24 unmarked photos (the negative set plus the clean
  fixed/random photos). Scores 0.064-0.251, with 0 Found and 0 Unsure.

## Synthetic `match-sweep`

`puw-dev match-sweep --set target/synth/<set> --negatives target/synth/negative [--all-refs]`.
The ground-truth mask of the reference photo is the confirmed mask.

| set, references | positives | positive scores | negatives | negative scores | negatives >= 0.45 |
|---|---|---|---|---|---|
| fixed, first | 7 | 0.515-0.640, 7 Found, IoU 1.0 | 6 | 0.174-0.201 | 0 |
| fixed, all 8 | 56 | 0.515-0.948, 56 Found, IoU 1.0 | 48 | 0.075-0.311 | 0 |
| random, first | 11 | 0.076-0.987, 10 Found (IoU >= 0.83), 1 NotFound (random/02) | 6 | 0.064-0.124 | 0 |
| random, all 12 | 132 | 0.074-0.987, 103 Found (IoU >= 0.82), 1 Unsure, 28 NotFound | 72 | 0.050-0.601 | 1 |

Positives at each candidate `FOUND` (all-references runs):
- fixed: 56/56 at 0.45, 0.48 and 0.50.
- random: 103/132 at 0.45, 0.48 and 0.50.

Of the 28 random NotFound cases:
- 22 involve random/02, as the reference or as the target.
- The other 6 pair weaker marks with each other (references 06, 09 and 10).

The one Unsure is reference 05 on random/10: 0.432, IoU 0.85.

The one high negative (0.601, Found under either threshold) happens only with random/02 as the
reference, against negative/04. Its template is essentially background, because the mark is
invisible. The generator crops both photos from the same scikit-image source (index 5), so the
template finds the same scene. This is an artefact of the synthetic data, not of the threshold:
no `FOUND` value that keeps the visible positives (>= 0.515) would block it.

## Real photos

Set 1 has no ground truth. Its batch layer (median-gradient layer, 2.91 % of the photo, 1083
components) served as the confirmed mask. It holds the mark plus static scene edges, which make
6 template pieces: one 0.225 x 0.951 of the photo, and five small ones. `find` ran on the other
7 photos of set 1 (positives), on set 2, and on the 6 synthetic negatives.

Two variants:
- the whole batch layer;
- its largest piece only, standing in for a mask the user cleaned up.

A placement counts as right when its IoU with the template's placement on its own reference is
>= 0.5. The mark is fixed, so that is where it sits.

| variant, references | positive runs | right placements | right-placement scores | wrong-placement scores | statuses |
|---|---|---|---|---|---|
| batch layer, 1 | 7 | 1 | 0.400 | 0.220-0.455 | 3 Unsure, 4 NotFound |
| batch layer, all 8 | 56 | 2 | 0.399-0.400 | 0.077-0.455 | 4 Unsure, 52 NotFound |
| largest piece, 1 | 7 | 2 | 0.399-0.400 | 0.234-0.455 | 1 Found (wrong place), 3 Unsure, 3 NotFound |
| largest piece, all 8 | 56 | 9 | 0.360-0.435 | 0.190-0.455 | 1 Found (wrong place, IoU 0.137), 13 Unsure, 42 NotFound |

Statuses in the table were counted under FOUND 0.45.

Negatives, all runs:
- Set 2 against the set 1 templates: 0.082-0.123.
- Synthetic negatives against the set 1 templates: 0.047-0.206.
- 0 Found and 0 Unsure.

What this shows:
- No threshold works for this mark. A faint outline over a busy background makes the template
  mostly scene edges. Right placements score 0.36-0.44, and wrong ones up to 0.455, so the two
  ranges overlap. Lowering `FOUND` to catch the right placements would also mark wrong
  placements as Found. The real negatives stay low (<= 0.21), but they are not the problem.
- The only real Found in all runs (0.455) was in the wrong place. `FOUND` therefore moves from
  0.45 to 0.48:
  - The real misplacement becomes Unsure, so the user looks at it.
  - The lowest synthetic visible positive (0.515) stays Found, with a margin of 0.035.
  - Every negative stays below 0.35, except the same-scene artefact above. The highest are 0.323
    (synthetic, random all-references sweep), 0.311 (synthetic, fixed all-references sweep) and
    0.206 (synthetic negatives against the real set 1 templates); the highest real negative is
    0.123.
- `UNSURE` stays 0.35. The right real placements (0.36-0.44) land in Unsure, which is the
  wanted outcome for a mark this faint.
- With these thresholds, set 1 is not processed automatically; the user is asked to look at each
  photo. Making matching work for faint fixed marks needs a change to the method, not to the
  thresholds. One candidate: when a set's batch layer holds the confirmed mark, use the fixed
  position. The template and library tests pass with the new value.

## Real-set bench: guess and removal (`puw-dev bench --real`)

Release build on an Apple silicon Mac, all models on the processor.

- Engine creation: 32.4 s, a cold load in a fresh process. Other bench runs measured
  30.9-34.7 s.
- `auto_guess_set` (since replaced by `build_set_layers` + `guess_photo`):

| set | time per photo | coverage % | confidence | empty guesses |
|---|---|---|---|---|
| 1 (8 photos, 24 MP) | 6.4 s | 14.63-15.22 (mean 14.99) | 0.917-0.930 | 0 |
| 2 (1 photo, 36 MP) | 7.5 s | 6.44 | 0.950 | 0 |

Set 1's guess holds all of its batch layer, which is 2.91 % of the photo in 1083 components: the
mark plus static scene edges. Grown by 24 px, that is most of the 15 %.

- `remove_one` with the auto-guess mask, by working long side:

| set | work side | seconds per photo | LaMa tiles per photo |
|---|---|---|---|
| 1 | 4096 | 97.8-113.7 (median 102.1) | 47-55 (median 50) |
| 1 | 2048 | 27.7-38.1 (median 31.4) | 13-19 (median 16) |
| 2 | 4096 | 111.4 | 52 |
| 2 | 2048 | 40.0 | 19 |

That is about 2.0-2.1 s per LaMa tile. At these mask sizes neither working side meets the spec's
~15 s step-2 preview target on the processor. A smaller preview working side, a tighter mask, or a
faster preview model is needed (Plan 2).

## Detection scales (ruling R10 revisit)

`puw-dev bench --real` measured coverage of `prob > 0.5` per scale and per vote. For set 1 it
also measured agreement with the batch layer:
- recall: share of the batch layer found;
- precision: share of detected pixels within the grow radius of the batch layer.

The batch layer includes scene edges, so the absolute values understate both. Use them to
compare scales only.

Set 1 (8 photos, means):

| detector | coverage % | recall % | precision % |
|---|---|---|---|
| 512 | 1.28 | 3.9 | 37.7 |
| 768 | 1.46 | 5.1 | 26.5 |
| 1280 | 1.35 | 12.5 | 53.3 |
| 2048 | 1.31 | 17.0 | 54.3 |
| 2 of 768/1280/2048 (default) | 0.54 | 10.0 | 73.6 |
| 2 of 512/768/1280 | 0.49 | 4.0 | 46.8 |
| 2 of 512/768/1280/2048 | 0.78 | 10.5 | 60.3 |

Set 2 (1 photo), coverage %:

| 512 | 768 | 1280 | 2048 | default vote | 512 instead of 2048 | 2 of 4 |
|---|---|---|---|---|---|---|
| 0.20 | 1.51 | 3.31 | 2.99 | 1.53 | 0.61 | 1.56 |

Recommendation: do not add 512.
- On set 1 it is the weakest scale by recall, and swapping it in for 2048 halves the vote's
  recall and lowers its precision from 74 % to 47 %.
- A fourth scale with a 2-of-4 vote adds 0.5 points of recall for 13 points less precision.
- On set 2, 512 sees only a seventh of what 768 sees.
- The only case for 512 remains the synthetic full-frame line overlay (styles/03, recall 0.175
  with the default scales). The editor covers that case.

## Batch layer parity

Set 1, 8 photos of one upright size: batch layer coverage 2.91 %. The research prototype
measured about 2.9 % on the same set with the same constants.

Since the final fix wave the batch layer comes from `build_set_layers`, which reads photos one
at a time and keeps an evenly spaced sample of each size group as 2-byte luma (`puw-dev layers
--real`): set 1 still gives 2.91 % (1084 components, was 1083), in 4.3 s for the 8 photos.
Since round 2 of the small-set fix (`batch::agree_count`: 6 of 8 photos must agree) set 1 gives
0.99 % (53 components, the mark only), in 5.6 s (the photos are also kept at long side 1536
for `SetLayers::edges`).

Peak memory of `build_set_layers` on synthetic 36 MP JPEGs (7360x4912, release build, macOS
peak memory footprint): 0.76 GB for 3 photos, 0.95 GB for 8, 1.53 GB for 40 and 1.53 GB for
200 (the sample stops at 16 photos at this size, `BATCH_LUMA_BUDGET`). 200 photos took 8.3 s.

## Batch-layer filter (Plan 2)

`build_set_layers` now passes every layer through `batch::filter_layer` and drops a layer that
filters to empty. The filter works on the layer's 8-connected components:

| step | constant | value |
|---|---|---|
| drop a component wider or taller than this share of the image (scene lines) | `LINE_SPAN` | 0.6 |
| drop components below this share of the remaining pixels (specks) | `MIN_PIECE_FRAC` | 0.001 |
| group components whose boxes are closer than this share of the long side | `MERGE_FRAC` | 0.02 |
| keep the largest group and every group with at least half its pixels | - | 0.5 |

The last two match the template pieces of `template.rs`. The plan dropped *groups* spanning
more than 60 % of the image. On real set 1 that removes the mark itself: a mark spanning 0.95
of the photo's height, whose separate components group into one piece of 0.225 x 0.951 of the
photo. Each of those components is small, so the span test runs on components instead. A scene
line broken into short pieces would not be caught by it. Set 1 has no component spanning 60 % either way.

What the batch layer of set 1 holds besides the mark: specks of static subject texture
across the set (a dilated single pixel is 49 px; median component 98 px). Grown by the 24 px of
the guess, each becomes a 55 x 55 px square, which is most of the old 15 %. Layer-only sweep of
`MIN_PIECE_FRAC` on set 1 (components spanning 60 % dropped, groups as above; coverage of the
layer grown by 24 px; "mark kept" is the share of the mark's components, picked by hand, that
survives):

| `MIN_PIECE_FRAC` | components left | grown layer % | mark kept |
|---|---|---|---|
| none (unfiltered layer) | 1084 | 13.81 | 100 % |
| 0 (grouping only) | 1084 | 11.86 | 100 % |
| 0.0002 | 361 | 9.24 | 100 % |
| 0.0005 | 132 | 8.41 | 100 % |
| 0.001 | 80 | 8.13 | 100 % |
| 0.002 | 49 | 7.91 | 100 % |
| 0.005 | 31 | 7.16 | 96.8 % |

The smallest of those mark components holds 0.38 % of the layer's pixels, so 0.001 keeps a
margin of about 4x.

Set 1 with `puw-dev guess --real` (Core ML, release build):

| | batch layer | components | guesses | guess coverage % (grown) | guess time |
|---|---|---|---|---|---|
| before (6 guesses) | 2.91 % | 1084 | 6 | 14.46-14.99 (mean 14.79) | 41.1 s |
| after (3 guesses) | 1.80 % | 57 | 3 | 8.89-9.46 (mean 9.18) | 20.2 s |

The representative photo of the old sample went from 14.71 % to 9.18 %. The overlay of the new
representative photo shows every component of the mark inside the layer. What is left besides
the mark is two clusters of subject-texture specks that touch mark components, and the
detector's own guess.

The plan's target of at most 3 % is out of reach while the layer grows with the guess: the
mark's components (with the two speck clusters joined to them), grown by 24 px, cover about
7.2 % of the photo, because the mark spans 0.95 of the photo's height. Adding the layer after
the growth instead of before would give about 3.2 % (estimate from the layer and the overlay).
That is a change to `guess_photo` and needs a removal check on a 3 px border around the mark's
edges first.

Set 2 (1 photo) has no batch layer; its guess stays at 6.40 %.

Synthetic: the stored layer of the fixed set covers 99.8 % of the mark (coverage 1.90 %), and a
layer made of the fixed mark plus a full-width and a full-height 1 px line keeps all of the mark
and none of the lines.

## Position prior (`match_photo`)

This section describes the prior as Plan 2 made it; Plan 2b's final fix changed what is scored
and the order of the checks, see "Position prior on the layer inside the drawing" below.

`match_photo` calls `find`; when that is not `Found`, the photo has the template's size and the
set has a batch layer for it, and at least 50 % of the saved placement lies in the layer grown
by `grow_for(w, h, 0.004)`, the photo must also show the mark at the saved position. The score
is `find`'s fast path alone (masked NCC, +-2 px, scale 1, minimum over the pieces), exposed as
`template::saved_score`. `PRIOR_FOUND` 0.28 gives `Found`, `PRIOR_UNSURE` 0.16 gives `Unsure`
(both with basis `SetPosition`, confidence = that score); below it `find`'s result stays.
The first version of the rule (layer support alone) marked every same-size photo, with or
without the mark, as `Found`; the score gate is the fix.

Calibration, synthetic fixed set (template of photo 0, the set's own layer):

| photos | n | saved-position score |
|---|---|---|
| faint marked (alpha 0.12), photos 1-7 | 7 | 0.175-0.331 (4 Found, 3 Unsure) |
| clean/ of the same scenes, photos 1-7 | 7 | 0.000-0.155 |
| negative set resized to 1536x1024 | 6 | 0.000-0.102 |

The reference's own clean photo scores 0.836 (the template holds that scene's edges), so it is
not a negative. The margin between the highest negative (0.155) and `PRIOR_FOUND` is 0.125;
between it and `PRIOR_UNSURE` only 0.005, so a clean photo can land just under the Unsure bar
and a faint one (0.175) just over it. Synthetic only; the faint positives and the negatives
overlap closely at the low end.

Real set-a (7 photos besides the reference, `puw-dev match-sweep --real`, template built from
the batch layer, so the layer supports its own placement by construction): `find` Found 0 / 7
(4 Unsure, 3 NotFound). Saved-position score min 0.234, median 0.329, max 0.435. `match_photo`:
Found 6 / Unsure 1 / NotFound 0. The one photo of the other real set (different size) stays not
`Found` (the prior does not apply).

## Position prior on the layer inside the drawing (Plan 2b final fix, C1)

The template of a group is learnt from the drawing, and the drawing is usually the first guess:
the detector's area and the batch layer, grown by `grow_for(0.004)`. On real set 1 that guess
covers 9.3 % of the photo, its main piece 2.1 M px against 0.43 M px of layer. Scored at the
saved position, such a thick band is mostly scene: the other photos of the set
scored 0.09-0.16, under `PRIOR_UNSURE`, so the prior never fired; the search alone found 1 photo
(at the wrong place, IoU 0.42 with the saved placement), 2 unsure (also misplaced) and 4 not
found. In step 2 two of the three strip photos said "not found".

`pipeline::PositionPrior` (worked out once per matching pass, and per drawing in the strip) now
has two support rules, with `g` = `grow_for(0.004)` and "placement" = the template's pieces at
their saved position:

| rule | test | scored with |
|---|---|---|
| 1, the layer is the mark under the drawing | at least `PRIOR_LAYER_INSIDE` 0.9 of the layer lies in the placement grown by `g`, and the layer inside the placement is at least `PRIOR_LAYER_SHARE` 0.1 of it | the template cut down to the raw layer (`template::within`: same boxes and edges, shapes cut) |
| 2, the drawing follows the layer (as before) | at least 0.5 of the placement lies in the layer grown by `g` | the template itself |

A set-position result still pastes the whole template, so removal covers the whole drawing.
`match_with` then decides, for a photo of the template's size:
- set-position score >= `PRIOR_FOUND` 0.28: `Found` at the saved position, no search;
- else the search runs; below `PRIOR_UNSURE` 0.16 its result stands; a search `Found` whose area
  overlaps the saved placement by IoU >= 0.8 stands; anything else is `Unsure` at the saved
  position (a search `Found` elsewhere on a set that shows the mark here is not trusted).
  (Since the small-set fix the search no longer runs between the two bars, see "Small sets of
  one shoot" below.)

Before, `find` ran first and its `Found` was kept wherever it was; that is how the real set got a
`Found` at the wrong place.

Support measured on the synthetic sets (true area of each photo, grown by 0, 8, 24 and 48 px):

| set | share of the layer in the grown placement | layer share of the placement | rule 2 share |
|---|---|---|---|
| fixed (8 photos x 4 growths) | 1.00 every time | 1.00 / 0.81 / 0.55 / 0.36 | 1.00 / 1.00 / 0.71 / 0.46 |
| random (12) and styles (5) | 0.00-1.00, most below 0.8 | 0.00-0.18 | 0.00-0.48 |

On random and styles the layer holds static scene edges and the marks move. Of their 56
drawings on photos whose size has a layer, rule 1 passes for 4 (the true area of two photos whose
size group has a small layer next to the mark, grown by 0 or 8 px); the cut template there scores
0.00-0.13 on the other photos of that size, under `PRIOR_UNSURE`. A cut template of a few scene
pixels can score high on photos without the mark (up to 0.62 on random, for a drawing holding
2 % of its layer), so rule 1 needs the layer to lie inside the drawing, and to be a real part of
it: styles' tiled and full-frame drawings hold all of their small layer, but it is 1 % of them.
Test `prior_never_places_a_moving_mark` pins that no set-position result lands where a photo of
those sets has no mark.

Grown drawing on the fixed set (the true area of photo 0 grown by 40 and 60 px, 4.7 % and 6.4 %
of the photo for a mark of 1.22 %):

| photos | the drawing at the saved position | cut to the layer | `find` alone | `match_photo` now |
|---|---|---|---|---|
| stored (alpha 0.25), +40 px | 0.30-0.40 | 0.46-0.56 | 0 Found of 7 | 7 Found |
| stored, +60 px | 0.28-0.38 (rule 2 fails, so no prior before) | 0.46-0.56 | 0 Found | 7 Found |
| faint (alpha 0.12), +60 px | 0.00-0.17 | 0.13-0.27 | 0 Found | 5 Unsure, 2 NotFound |

The faint photos with the true area alone score 0.18-0.33 (4 Found, 3 Unsure), so the cut
template loses a little there (it is the layer, the mark grown by 3 px, not the mark itself) but
far less than the grown drawing. Tests: `prior_matches_a_drawing_grown_beyond_the_mark` (puw-core,
stored photos, +60 px, all 7 `Found` at the saved position) and
`grown_first_guess_still_matches_fixed_set` (puw-app, models: the finder's own guess on the fixed
set at alpha 0.14 grown by 60 px more; the search alone misses 5 of 7 and only 0.34 of the
drawing follows the layer, yet matching finds 8 of 8 at the set position).

Real set 1 + real set 2 as one set (9 photos, 8 of one size with a fixed mark, 1 of another
size), group 1 from the finder's own guess as it is (`timings.rs`
`real_group_from_the_first_guess`, Core ML):

| | before | after |
|---|---|---|
| step-2 strip, the 2 other sample photos | both "not found" | 2 of 2 `Found`, placed at the saved position |
| group 1 over the 8 photos of the mark's size (the reference counts as found) | 2 Found (the reference and 1 misplaced), 2 Unsure (misplaced), 4 NotFound; 7 photos left over | 6 Found, 2 Unsure, all at the saved position (IoU 1.00) |
| the photo of the other size | not found | not found |
| set-position scores of the 7 other photos | 0.09-0.16 (the drawing) | 0.233-0.381 (cut to the layer) |

The two Unsure photos (0.233, 0.254) are opened by the person before removal, as for any unsure
photo. No `Found` lands anywhere but the saved position.

## Small sets of one shoot (owner test fix, 2026-11-26)

The owner added 3 photos of one shoot (set-a: same size, one faint watermark at the same place).
The reference's first guess looked right; the other two strip photos said "not sure" with the
drawing moved a little or far to the side.

Root cause, measured on the triples 0,1,2 / 3,4,5 / 5,6,7 / 0,3,7 of set-a before the fix:

| | triples |
|---|---|
| batch layer of the size | none for 3 of 4: the median of 3 photos kept 1.53-1.58 % of the photo above `BATCH_HIGH` (8 photos: 0.36 %), and `batch_lines` gave up at more than 10 % coverage; for 5,6,7 a layer of 1.32 M px (8 photos: 0.43 M px), only 59 % of it within 0.4 % of the long side of the mark |
| position prior | none for those 3; for 5,6,7 rule 1 held, but the drawing cut to that half-scene layer scored 0.09 and 0.12 at the saved position, under `PRIOR_UNSURE` |
| the drawing (first guess) | 14.6 % of the photo in 2-9 pieces, 10-13 % of its pixels on the mark; at the saved position (minimum over the pieces) 0.00-0.11 |
| the search | the scene where it moved between shots: Unsure 0.36-0.45 or Found 0.68 at 50-570 px off and scale 0.73-1.03, else NotFound 0.17-0.32; 5-10 s per 24 MP photo |

Photos of one shoot share most of the scene: two shots nearly line up, so the median of three
keeps every edge two of them share. The faint mark is a small part of a large drawing, the scene
in it moved, and the search follows the scene. With all 8 photos the median needs 4 photos per
edge, the layer is the mark, and the prior placed both strip photos.

Fix (`batch::AGREE`, `batch::agreed`): with 3 or 4 photos the layer's gradient takes, per pixel
and per axis, the value 3 photos reach on the same side of zero (all 3, or 3 of 4) instead of
the median. From 5 photos on the median of an odd count is that value already, so larger sets
keep their numbers (set-a's 8-photo layer, the synthetic fixed, styles and negative sets are
unchanged). (Round 2 below replaced this by `batch::agree_count` for 3 to 11 photos.)

| set-a triple (6 measured) | median of 3 | 3 agree |
|---|---|---|
| photo above `BATCH_HIGH` | 0.95-1.64 % | 0.23-0.28 % |
| layer | none for 4 of 6; 1.3-1.5 M px | 0.25-0.32 M px, 55-60 % of the 8-photo layer |
| share of the layer within 10 px of the 8-photo layer | 0.43-0.47 | 0.79-0.99 |

With that layer the first guess is smaller (7.8-9.1 % of the photo, layer share of it
0.13-0.15), rule 1 of the prior holds for every triple, and the drawing cut to the layer scores
0.24-0.44 at the saved position on the other photos.

Second change (`pipeline::match_with`): between `PRIOR_UNSURE` and `PRIOR_FOUND` the result is
`Unsure` at the saved position with no search. Before, the search ran there only to turn the
result `Found` when it agreed with the saved place (IoU >= 0.8); it never did: 0 of the 4 faint
synthetic fixed photos in that band, 0 of the 2 real 8-photo ones, 0 of the 1 in the triples. It cost
2-9 s on a 24 MP photo (9.2 s for one strip photo of triple 1,3,6). A search `Found` elsewhere was
already not trusted there, and the real triples show why: the drawing at the saved position
scored 0.13 and the scene where it moved 0.52 (Found), so "prefer the search when it scores
clearly better than the saved position" would bring the owner's bug back. Parked N1 (an
`Unsure` from the prior discards a correct search placement elsewhere) therefore stays as a
rule, not a bug; on the moving-mark checks below the prior never reaches the `Unsure` band.

Moving marks (`prior_never_places_a_moving_mark`, tightened from "IoU > 0"):
- random and styles: a set-position result must cover at least half of the photo's own mark.
  With the new layers no drawing of either set gets a prior any more (before: 4 of 56, all on
  the random set, whose size groups have 3 photos);
- the fixed set's 8-photo layer (the prior holds) with photos whose mark moved 400 px up: the
  saved position scores 0.00-0.10, no set-position result, and the 5 photos the search alone
  finds at their moved mark (3 Found, 2 Unsure) come out the same.

Random set first guesses (`puw-dev guess --all`, Core ML): recall unchanged (mean 0.975, min
0.704); guess coverage mean 4.64 % -> 2.75 % (max 11.18 % -> 3.58 %), as the 3-photo layers no
longer hold scene edges (layers of 0.30-2.82 % -> two sizes with 0.03 % and 0.13 %, two none).

Synthetic test of the owner's case (`three_photos_of_one_shoot_keep_the_set_position`, models;
`three_photos_of_one_shoot_give_the_mark`, no models): one scene moved by (0, 0), (1, 1) and
(24, -16) px, the fixed set's mark at alpha 0.14 at one place. Median of 3: 3.36 % above
`BATCH_HIGH`, no layer, the strip placed a photo `Found` 79 px off. Now: 0.36 %, the layer holds
95 % of the mark and lies 91 % within 7 px of it; strip and step 3 place all
photos at the saved position, `Found`, as guessed and with the guess cut down to the mark.

Real acceptance (`timings.rs` `real_small_sets_keep_the_set_position`, Core ML): 8 triples of
set-a (0,1,2 / 3,4,5 / 5,6,7 / 0,3,7 / 1,4,6 / 2,5,7 / 0,2,4 / 1,3,6), each with the first guess
as it is and cleaned up (groups of less than a quarter of the largest group dropped, a band of
1 % of the height erased at the top: 2.2-7.7 % of the guess removed, 0.4-7.7 % before the fix), a fresh session each:

| | before | after |
|---|---|---|
| strip photos at the same place (scale and shift within 1 %) | 0 of 32 (19 Unsure elsewhere, 13 NotFound) | 32 of 32 (30 Found, 2 Unsure) |
| strip placement, 24 MP | 6.62 s median, 16.92 s max | 0.94 s median, 2.06 s max (the first call also learns the drawing) |
| step 3, photos at the saved place | 16 of 48 (the 16 references only); the other 32 Unsure elsewhere or NotFound, none Found elsewhere | 48 of 48 (46 Found, 2 Unsure), none Found elsewhere |

The 8 + 1 acceptance (`real_group_from_the_first_guess`) still passes: 2 of 2 strip photos
`Found` at the same place (1.14 s at most), group 1 6 Found and 2 Unsure, all at the saved place,
none elsewhere, the photo of the other size not found. Its match_all takes 1.3 s (was 6.0-6.7 s:
the 2 Unsure photos no longer run the search).

Not covered: a person who erases a whole part of the mark from the drawing (in the first
measurement the "cleanup" kept only the largest group of the guess, which on triple 1,3,6 cut
away half of the mark): then less than 90 % of the layer lies in the drawing, rule 1
fails, rule 2 scores the drawing itself (0.07-0.10), and the search decides (Unsure, moved 128 and 105 px, and
NotFound). The drawing then does not cover the mark anyway.

### Sets of 4-7 photos and the set's own edges (round 2)

After the first fix, subsets of 4-7 photos of set-a (the eight below, as is and cleaned) placed
68 of 72 strip photos and 84 of 88 step-3 photos at the true place, but 48 of the 84 as Unsure,
and set 1,3,5,6,7 gave NotFound for 2 strip photos.

Root cause, measured with the finder's own first guess on one session per subset (code before
this round):

| photos | layer (% of the photo) | share of it off the mark | saved-position scores (rule 1) |
|---|---|---|---|
| 4 (2 sets) | 1.96-3.34 | 0.15-0.41 | 0.22-0.40 |
| 5 (2 sets) | 3.42-4.87 | 0.33-0.47 | 0.13-0.33 |
| 6 (2 sets) | 2.93-3.51 | 0.27-0.37 | 0.19-0.29 |
| 7 (2 sets) | 2.29-3.17 | 0.10-0.33 | 0.17-0.33 |
| 8 | 1.80 | 0.00 | 0.23-0.38 |

"Off the mark" is the share of the layer more than 10 px from the 8-photo median layer. Rule 1 of
the prior held every time (all of the layer inside the grown guess, layer share of the guess
0.19-0.37). Over the 43 photos the scores ran 0.13-0.40, median 0.25: 16 at or over
`PRIOR_FOUND` 0.28, 2 under `PRIOR_UNSURE` 0.16 (those went to the search, which found the
scene: the NotFound of set 1,3,5,6,7).

Two causes:
1. The median keeps an edge that half of the photos share, and in a shoot two or three shots
   nearly line up: 10-47 % of the 4-7 photo layers was scene. The cut template then holds scene
   pixels that the other photos do not have.
2. Even on the clean 8-photo layer the scores sat at 0.23-0.38: the cut template carries the
   reference photo's edges, the faint mark plus the reference's own scene under it, and every
   other photo has another scene there. The synthetic calibration behind `PRIOR_FOUND` had the
   same spread (faint marked photos 0.175-0.331, photos without the mark up to 0.155).

Changes:
- `batch::agree_count`: an edge stays in the layer when `n - (n - 1) / 4` of the `n` photos
  show it with the same sign, at most `AGREE_MAX` 6, and the median once that is half of the
  photos or fewer (from 12 photos). 3 -> 3, 4 -> 4, 5 -> 4, 6 -> 5, 7 -> 6, 8 to 11 -> 6. Layers
  of set-a subsets (the finder's own guess): 0.87-1.09 % of the photo, 0.00-0.01 off the mark
  for 4-8 photos; the 8-photo layer itself 0.99 % (was 1.80 %).
- `SetLayers::edges`: `build_set_layers` also keeps each sampled photo at long side 1536 and
  takes the same agreed median of their gradients there. Rule 1 of the prior scores the cut
  template on those edges (`template::with_edges`), the mark without any one photo's scene.
- `PRIOR_LAYER_SHARE` 0.1 -> 0.05: the agreed layers hold the mark's lines only, so the real first
  guess holds 0.12-0.14 of its layer, and a drawing 1.6 times as large fell under 0.1 (no set
  position, the search found the scene). At 0.05 the layer grown by 120 px (16-18 % of the photo)
  still passes and scores 0.49-0.58. No drawing of the random and styles sets, up to 96 px
  grown, passes rule 1 on the new layers.
- `keep_mark_parts`: a layer counts as the mark only when it also holds at least `SPECK_FRAC` of
  the pixels of the detector's largest group. The styles set's layer shrank to 210 px of scene
  that the detector happens to cover, and only the parts near it were kept (styles/05 recall
  1.000 -> 0.475); that layer is 0.004-0.011 of the styles marks' groups, the fixed set's about
  1, the real set's 3-10.

Scores at the saved position after the change (rule 1, the set's edges):

| photos | before | after |
|---|---|---|
| real set-a subsets of 4-8 photos, finder's guess (43 photos) | 0.13-0.40, median 0.25 | 0.41-0.57, median 0.52 |
| synthetic fixed, faint (alpha 0.12), true area / grown 60 px | 0.18-0.33 / 0.13-0.27 | 0.51-0.95 / 0.45-0.95 |
| synthetic photos without the mark (7 clean scenes, 6 negatives), true area / grown 60 px | 0.00-0.153 / 0.00-0.128 | 0.00-0.07 / 0.01-0.05 |
| a clean photo inside the layer's own set (sets of 5 and 8) | 0.00-0.13 | 0.01-0.07 |
| photos whose mark moved 400 px (fixed layer) | 0.00-0.10 | no set-position result (`prior_never_places_a_moving_mark`) |

The thresholds stay (`PRIOR_FOUND` 0.28, `PRIOR_UNSURE` 0.16): the ceiling of photos without the
mark fell from 0.155 to 0.07, and the real photos rose from a median of 0.25 to 0.52.
`prior_unsure_on_weak_evidence` now uses the set's photo 5 faded to alpha 0.06 (0.23), since at
0.12 it scores 0.49.

Real acceptance (`real_small_sets_keep_the_set_position`, now 16 sets: the 8 triples and the 8
subsets of 4-7 photos, each as is and cleaned, a fresh session each; strip placement on every
other photo):

| | before (round 1) | after |
|---|---|---|
| 3 photos: strip / step 3 | 32 of 32 (30 Found, 2 Unsure) / 48 of 48 (46 Found, 2 Unsure) | 32 of 32 Found / 48 of 48 Found |
| 4-7 photos: strip / step 3 | 68 of 72 / 84 of 88 (36 Found, 48 Unsure), 4 NotFound | 72 of 72 Found / 88 of 88 Found |
| strip placement, 24 MP | 0.94 s median, 2.06 s max (triples); 0.53 s median, 7.81 s max (4-7) | 0.45 s median, 1.26 s max (all 16 sets) |
| Found elsewhere | 0 | 0 |

8 + 1 acceptance (`real_group_from_the_first_guess`): group 1 8 Found, 0 Unsure, all at the saved
place (was 6 Found, 2 Unsure); strip 2 of 2 Found, 1.11 s at most; match_all 1.1 s.

Synthetic first guesses (`puw-dev guess --all`, Core ML): fixed unchanged (recall 1.000,
coverage 2.61 %); random unchanged from round 1 (recall mean 0.975, min 0.704); styles recall mean
0.805 -> 0.796 (styles/04, 0.047 -> 0.002: the old median layer, 20 components of scene, happened
to cover 5 % of that photo's mark; the detector finds none of it either way), coverage mean 11.55
-> 10.01 %.

Memory and time: `build_set_layers` keeps each sampled photo at long side 1536 as well, 2 bytes
per pixel (3 MB for a 3:2 photo, 72 MB for 24), on top of `BATCH_LUMA_BUDGET`; set 1's 8 photos
take 5.6 s (was 4.3 s).

### Review fixes: static scene, clean photos, edited drawings (fix round 1)

The review of rounds 1-2 built synthetic sets (fixed set scenes, 1536x1024) where a set
position gave a false `Found`. The same sets are now committed tests (`patch_set` in
`tests/pipeline.rs`): a 340 x 250 patch of static scene on every photo, and the fixed mark
either moving between photos ("A") or fixed but missing from the last photo ("B"). The patch is
far from the mark or ends 8 px above it. The drawing is the first guess, emulated as
`dilate(mark | layer, grow_for(0.004))`.

| case (3, 4, 5, 8 photos) | 2170b2b | now |
|---|---|---|
| A far: moving mark | every other photo `Found` at the saved place (0.36-0.87), its mark not covered | cautious prior: the search places the moved marks where they are, as `Unsure` (0.37-0.58); one is not found |
| A next to the patch | `Found` at the saved place (0.38-0.94), mark not covered | cautious prior: `Unsure` where the mark is (0.51-0.57), NotFound (0.26-0.34) or once `Unsure` (0.37) where it is not; never `Found` |
| B far: clean last photo | clean photo `Found` (0.61-0.70) at 3-4 photos | clean photo NotFound (0.17-0.23); the marked photos `Found` at their mark |
| B next to the patch | clean photo `Found` (0.45-0.80) at 3-5 photos | clean photo NotFound (0.28) at 3-4 photos, `Unsure` 0.45 / 0.17 at 5 / 8 (set position, a part of the layer missing) |

Three causes, three changes (`pipeline::PositionPrior`, `match_with`):
1. The first guess always holds the layer, so rule 1 held for every untouched guess. Now the
   set must also explain the drawing (`explained_by_set`): no connected stretch of the drawing
   farther than `PRIOR_REACH` (2.4 % of the long side) from the layer may hold more than
   `PRIOR_UNEXPLAINED` 0.1 of it, unless the set's own edges over the far part stand out from
   the photo's edges by at least `PRIOR_FAR_EDGES` 0.05 of how much they stand out over the
   layer.
   - Far part: real set-a triples' first guesses 0.09-0.25 in all (a layer of 3 photos misses
     stretches of the faint mark); the 8-photo guess 0.107 in three blobs of scene of 0.04
     each; the synthetic static-patch cases 0.24-0.44.
   - Edge ratio of the far part: real triples 0.13-0.47 (the mark is there, too faint for the
     layer); synthetic -0.09 to -0.03 (nothing is stamped there).
   - A first version counted the whole far part against 0.1. It refused the 8-photo guess
     (0.107), and the search then put a photo `Found` elsewhere. That led to the next point.
   When the drawing holds part of the layer but the set does not support its position, the
   prior now stays "cautious" (`PositionPrior::supports` false). Nothing is scored at the
   saved position, and a search `Found` that does not overlap the saved placement by
   `PRIOR_AGREE` 0.8 is `Unsure`. A drawing that holds no layer at all gets no prior, and the
   search decides as before.
2. Static scene in the same stencil as the mark lifted a clean photo. Rule 1 now also scores each
   part of the layer under the drawing on its own: components grouped closer than
   `PRIOR_PART_NEAR` 1 % of the long side, parts of at least `PRIOR_PART_MIN` 0.3 of the largest.
   A photo whose weakest part scores under `PRIOR_UNSURE` is at most `Unsure`.
   - Measured as the minimum over parts: synthetic marked photos 0.50-0.69, the clean photo
     beside the patch 0.11-0.15; real set-a subsets of 3-8 photos 0.23-0.51. Counting every
     small part as well drops real photos to 0.15, which is why small parts are left out.
   - A plain minimum over parts as the score would have made most real photos Unsure, so the
     parts only veto `Found`.
3. With a set position, too (score under `PRIOR_UNSURE`), a search `Found` that does not
   overlap the saved placement by `PRIOR_AGREE` is `Unsure`. On the real burst sets the search
   found the moved scene at 0.68. A mark that really moved inside a fixed set keeps its place
   and score, but is opened by the person.

The owner's failing triple (a random 3 of set-a's 8, step 3: the reference Found, one photo
Unsure with the drawing misplaced, one NotFound) came from an edited drawing: the owner erased
the red blobs of scene from the first guess. Those blobs are parts of the 3-photo layer (scene the
three photos share). Rule 1 asked 90 % of the whole layer to lie in the drawing, so erasing them
left rule 2, which scores the reference's own edges. The faint mark scored low there, and the
search found the scene. Rule 1 now looks only at the layer components that reach into the
drawing: a component the person erased whole is scene, not the mark.

All 56 triples of set-a, each with seven drawings (`timings.rs`
`real_triples_with_edited_drawings`: the first guess as is, cleaned, everything farther than
1 % of the long side from the mark erased, a band across the middle erased, four brush dots on
the scene, grown and shrunk by 8 px; 112 photos per drawing):

| drawing | 2170b2b | now |
|---|---|---|
| as is, cleaned, middle erased, brush dots, grown 8 px, shrunk 8 px | 112 of 112 `Found` at the saved place, each | 97 `Found`, 15 `Unsure` at the saved place, each; none elsewhere, none not found |
| scene parts erased | 82 `Found` and 12 `Unsure` at the saved place, 10 not found, 5 `Unsure` and 3 `Found` elsewhere (15 of 56 triples wrong) | 112 of 112 `Found` at the saved place |

The 15 `Unsure` photos come from 9 triples whose 3-photo layer holds a part (at least 0.3 of the
largest) that scores under `PRIOR_UNSURE` on the other photos. On one of them the whole layer scores
0.51, so only the part veto holds it back. Erasing the scene parts of the guess removes those parts
from the drawing, and then all 112 photos are `Found`. This is the price of the I1 fix:
`Unsure` there is opened by the person and not trusted blindly.

Synthetic tests added: `static_scene_never_places_a_moving_mark`,
`clean_photo_of_the_set_is_not_found` (B far and next, 3/4/5/8 photos),
`erased_scene_part_keeps_the_set_position`, `thin_mark_in_a_generous_drawing_keeps_the_set_position`
(pins `PRIOR_LAYER_SHARE` 0.05: the layer share 0.05-0.1, refused at 0.1),
`photos_of_one_shoot_give_the_mark` and `photos_of_one_shoot_keep_the_set_position` (6 shots
with 3 lined up). `prior_never_places_a_moving_mark` part 1 now uses the first guess, with a
premise that the set has a layer. `prior_matches_a_drawing_grown_beyond_the_mark` grows the
drawing by 36 px, as far as `PRIOR_REACH` lets it reach at 1536 (60 px is now refused: 30 % of
it far from the layer, where the set shows nothing).

Real acceptance with this code (Core ML):
- `real_group_from_the_first_guess` (now asserts all 8 photos of the fixed set at the saved
  place): 2 of 2 strip photos `Found` at the same place, 2.01 s at most (was 1.1-1.3 s: the
  set's explanation of the drawing reads the layer at full size); group 1 8 `Found`, 0 elsewhere;
  match_all 2.5 s (was 1.1-1.3 s).
- `real_small_sets_keep_the_set_position` (16 sets, now asserts at most one set per size left
  `Unsure`): 104 of 104 strip photos and 136 of 136 step-3 photos at the true place, 0
  elsewhere. 3 photos: strip 28 `Found` and 4 `Unsure`, step 3 44 `Found` and 4 `Unsure` (one
  triple, as is and cleaned). 4-7 photos: all `Found`. Strip 0.89 s median, 2.29 s max.

### Static scene told apart by its luma, generous drawings kept (fix round 2)

The re-review found the first fix incomplete:
- A thin moving mark (case A with the mark cut to its top 30 rows) lies wholly within
  `PRIOR_REACH` of the static patch, so the set still supported the position. With 5 photos all
  4 others were `Found` at the saved place (0.68-0.87), none covering its mark.
- At 8 photos, `held_back` let a search `Found` (0.49) through at the saved place while the
  prior was cautious.
- Drawings grown by 3.4 % or more of the long side on the fixed set lost the set position (5
  NotFound and 2 `Unsure` of 7 at 52-60 px), because of the 2.4 % reach.

What tells a mark from static scene is the photos' luma under the layer, not where the layer
is. A blended mark lets the different scenes behind it show through; a piece of scene that
stays put has the same luma on every photo. `build_set_layers` keeps, at long side 1536, the
spread of the photos' lumas per pixel (largest minus smallest; `SetLayers::spread_ratio`). The
prior compares the mean spread under the layer the drawing holds with the mean over the whole
photo:

| set | spread ratio |
|---|---|
| synthetic static patch, with a moving mark (far, next to it, thin next to it; 3/5/8 photos; alpha 0.12 and 0.25) | 0.06-0.11 |
| synthetic static patch with the mark missing from the layer (clean last photo, 3 photos) | 0.06-0.11 |
| synthetic fixed mark and a static patch in one layer | 0.42-0.84 |
| synthetic fixed set (3/5/8 photos, alpha 0.12 and 0.25) | 0.74-1.11 |
| real set-a subsets of 3-8 photos | 1.41-1.80 |

`PRIOR_VARIES` 0.25: below it the set is no evidence of a mark. An opaque mark that never
changes looks the same, and gets `Unsure` too.

Any drawing that reaches into the layer now gets a prior; only a drawing that touches none of
it is left to the search alone. The prior supports the position (`Found` possible) only when
all three hold:
- rule 1 (90 % of the layer components it reaches into lie in it, and at least 5 % of it lies
  on the layer) or "the drawing follows the layer";
- the spread test;
- the set explains the drawing (`explained_by_set`).

Otherwise the prior is cautious and never gives `Found`:
- The template is always cut to the layer under the drawing and scored on the set's edges.
- If the drawing holds at least `PRIOR_HELD` 0.5 of the layer, or lies on it by 5 %, a score
  from `PRIOR_UNSURE` up gives `Unsure` at the saved place.
- Else the search runs, and any search `Found`, even at the saved place, is `Unsure`.
- The prior is held back even for a moving logo whose drawing touches a speck of a layer of
  scene: it is now `Unsure` where the search finds it, and the removal test opens it before
  removing.

`PRIOR_REACH` went from 2.4 % to 4 % of the long side: the first guess's detector reach (2 %)
plus as much for a big brush. Static scene beside the mark is caught by the spread test, so the
reach no longer has to stay tight.

Reviewer's cases now (`static_scene_never_places_a_moving_mark`, `clean_photo_of_the_set_is_not_found`):

| case | after the first fix | now |
|---|---|---|
| thin moving mark next to the patch, 5 photos | 4 of 4 `Found` at the saved place (0.68-0.87), mark covered 0.00 | 4 `Unsure` at the saved place (cautious prior) |
| the same, 8 photos | one search `Found` at the saved place (0.49), mark covered 0.00 | 7 `Unsure` at the saved place |
| moving mark far from / next to the patch | `Unsure` where the mark is, or NotFound | `Unsure` at the saved place (0.36-0.94); never `Found` |
| clean last photo, patch far / next, 3-4 photos | NotFound | `Unsure` at the saved place (0.61-0.80); the marked photos `Unsure` there too |
| clean last photo, 5-8 photos | NotFound (far), `Unsure` (next) | the same; the marked photos `Found` |

Moving marks beside static scene now show `Unsure` at the reference's place instead of where
the mark moved. That is the price of never `Found` there. The search no longer runs for them,
which also saves its 2-9 s.

Generous drawings: `generous_drawings_stay_at_the_set_position` (fixed set, 3 and 8 photos, the
true area grown by 16, 31, 46 and 60 px = 1, 2, 3 and 3.9 % of the long side) gives every other
photo `Found` at the saved place, 0.78-0.98. `prior_matches_a_drawing_grown_beyond_the_mark` and
`grown_first_guess_still_matches_fixed_set` are back at 60 px, with their original assertions,
and pass.

Real acceptance (Core ML; the machine was loaded by other work during part of the small-set run):
- `real_group_from_the_first_guess`: 8 of 8 `Found` at the saved place; strip 2.01 s at most,
  match_all 2.5 s.
- `real_small_sets_keep_the_set_position`: unchanged, 104/104 strip and 136/136 step 3 at the
  true place (4 strip and 4 step-3 `Unsure`, one triple); strip 0.92 s median, 2.39 s max.
- `real_triples_with_edited_drawings`, all 56 triples, 13 drawings each (112 photos per
  drawing; drawings shrunk to nothing are left out):

| drawing | at the saved place Found / Unsure | not found | Unsure elsewhere | Found elsewhere |
|---|---|---|---|---|
| as is, cleaned, middle erased, brush dots, grown / shrunk 8 px | 97 / 15 | 0 | 0 | 0 |
| scene parts erased | 112 / 0 | 0 | 0 | 0 |
| grown 1 % of the long side | 96 / 16 | 0 | 0 | 0 |
| grown 2 % | 78 / 34 | 0 | 0 | 0 |
| grown 3 % | 5 / 107 | 0 | 0 | 0 |
| shrunk 1 % (112 photos) | 21 / 42 | 9 | 40 | 0 |
| shrunk 2 % (18 photos; 47 triples shrunk to nothing) | 5 / 5 | 2 | 6 | 0 |
| shrunk 3 % (4 photos) | 2 / 1 | 0 | 1 | 0 |

The re-review measured grown 2 % at 2 NotFound and grown 3 % at 7 of 8 NotFound plus one
`Unsure` elsewhere on 4 triples, at 2170b2b and at the first fix. Now every grown drawing keeps
every photo at the right place, most of the 3 % ones as `Unsure` (the band beyond the 4 %
reach is scene, so the set does not explain it). Shrinking by 1 % of the long side cuts into
the thin mark and leaves scraps of the guess. Those photos may be not found or `Unsure`
elsewhere, but never `Found` elsewhere: at the first stage of this fix one scrap of 6394 px,
only 3 % on the layer, was `Found` elsewhere at 0.50 by the search. Any drawing that reaches
into the layer now holds the search back. The test asserts no `Found` elsewhere for every
drawing, and the right place for all but the shrunk ones.

### The search decides without the set's support; a separate piece is not explained (fix round 3)

The second re-review found two regressions of fix round 2.
- A: a cautious prior put `Unsure` at the saved place without running the search, even where
  the spread test had just shown the layer to be static scene. Correct moved placements were
  lost.
- B: the 4 % reach let a second, moving mark drawn 2-3 % of the long side from the fixed one
  be `Found` at the saved place, with the moving mark uncovered.

Changes (`pipeline::match_with`, `explained_by_set`):
- Without the set's support the search always runs, and its result is held back (never
  `Found`, `Unsure` where it found the mark).
  - The saved place stands instead (`Unsure`) only where the set speaks for it: the layer
    varies like a mark, no piece of the drawing that does not reach the layer holds more
    than `PRIOR_LOOSE_MAIN` 0.5 of it, and at least `PRIOR_SPEAKS` 0.01 of the drawing is on
    the layer.
  - Even then the search wins when it finds a `Found` that scores higher.
  - The styles set's huge tiled drawings around a 210 px layer of scene keep 0.0003 of
    themselves on the layer, so the search decides there.
  - A drawing grown by 3 % around the real mark keeps more than 0.01.
- `explained_by_set` now returns two answers, worked out at long side 1536 (less work than at
  full size):
  - the reach test as before;
  - a piece test: no connected piece of the drawing that does not reach the layer (within the
    0.4 % growth) may hold more than `PRIOR_UNEXPLAINED` 0.1 of the drawing, unless the set's
    edges show something stamped over it.
  - A drawing grown past the layer stays one piece with the layer (the generous case); a
    second mark drawn beside the fixed one is a piece of its own.

Synthetic counts, the first guess as drawing (`static_scene_never_places_a_moving_mark`,
`a_second_mark_beside_the_fixed_one_is_not_found`, `prior_never_places_a_moving_mark`). "At
the mark" means `Found` or `Unsure` covering half of the photo's own mark:

| set | 21bee47 | c2315be | now |
|---|---|---|---|
| random (24 photos) | 19 at the mark, 5 not found | 12 at the mark, 12 `Unsure` astray | 19 at the mark, 5 not found |
| styles (20) | 20 not found | 17 `Unsure` astray, 3 not found | 20 not found |
| static patch far (13 over 3/5/8 photos) | 10 at the mark | 0 (13 `Unsure` at the saved place) | 10 at the mark |
| static patch next | 5 at the mark, 1 astray | 0 (13 astray) | 5 at the mark, 1 astray |
| static patch next, thin mark | 2 at the mark, 5 `Found` astray | 0 (13 astray) | 3 at the mark, 9 `Unsure` astray (where the held-back search put them), 1 not found, 0 `Found` astray |
| faint patch next, thin mark | 2 at the mark, 11 not found | 0 (13 astray) | 2 at the mark, 11 not found |
| two marks, 30 or 45 px apart (13 each) | 9 `Unsure`, 4 not found | 13 `Found` with the moving mark uncovered | 13 `Unsure` at the saved place, the moving mark covered 0.00 (corrected in fix round 4: "9 `Unsure`, 4 not found" was the 21bee47 count) |

The tests pin:
- the 21bee47 counts at the mark as floors (random 19; static 10/5/2/2);
- no `Unsure` astray on random and styles;
- no `Found` covering less than half of its own mark anywhere.

`a_second_mark_beside_the_fixed_one_is_not_found` also paints both marks over with a big brush
(30 px more), so that they make one piece. The reach rule is then what holds the set position
back (the moving mark lies past 4 % of the long side from the layer). Without it, the test
fails: `Found` at 0.90 on the saved place, the moving mark covered 0.00.

The saved place stands only where the set speaks for it. "No piece off the layer" is relaxed
there to "no piece off the layer holds the main part of the drawing" (`PRIOR_LOOSE_MAIN` 0.5).
The specks of a real first guess grown by 3 % become separate pieces of a few tenths of it. In
a drawing of a moving mark that only touches a speck of a layer of scene, the moving mark is
the main piece. With the strict rule, grown 3 % lost 14 photos to NotFound on 7 triples.

Generous drawings stay `Unsure` from about 2 % of the long side on. A drawing grown by 3 % on
the real triples is 5 `Found` and 107 `Unsure` of 112, all at the right place.
- The engine cannot tell a uniform margin of scene around the mark from a second mark painted
  into the same stroke: both lie past the reach with nothing stamped on them.
- Letting the far part through makes the brushed-over-both test `Found` at the wrong place.
- So the fix for the extra clicks belongs in the app: for example, accept every `Unsure`
  photo of a group at once after a look at the strip, since they all sit at the set position.

Real acceptance (Core ML):
- `real_small_sets_keep_the_set_position` and `real_triples_with_edited_drawings` (56 x 13)
  give the same counts as fix round 2. Grown 3 % is 5 `Found` and 107 `Unsure` at the right
  place, none not found and none elsewhere. 0 `Found` elsewhere on every drawing.
- Speed, `real_group_from_the_first_guess` on a quiet machine (load average 3.95 / 11.4 / 17.4
  at the start, 3.58 at the end): strip first look 1.96 s at most, match_all 2.5 s, 8 of 8
  `Found`. The small-set run, under a load average of 25-48 from other work: strip 0.93 s
  median, 2.31 s max.

### An even margin around the mark (fix round 4)

The third re-review found that a drawing joining a fixed mark and a second, moving mark into
one piece was still `Found` at the saved place, the moving mark uncovered, whenever the two lay
within the 4 % reach: a brush of 10-15 px or a box around both was enough. The piece test of
fix round 3 only caught a second mark drawn as a separate piece.

The engine cannot tell a margin of scene from a second mark by the drawing's outline alone, and
the set's edges do not help either: the moving mark is elsewhere on the other photos, and on
photos of one shoot the set's edges also show the scene they share. What it can tell is whether
the drawing keeps about the same margin all round the mark. A brush or a box does; a drawing
that also holds something else sticks out on that side by the other thing's size.

Rule (`explained_by_set`, `even`), worked out at long side 1536 on the pieces of the drawing that
reach the layer:
- the typical margin is the median distance from the layer of the drawing's edge pixels
  (Chebyshev distance, the metric of `mask::dilate`);
- a stretch is the part of the drawing farther from the layer than that plus `PRIOR_EVEN`
  (1 % of the long side);
- the drawing is uneven when one connected stretch holds more than `PRIOR_UNEVEN` (0.12) of the
  mark's own area in the drawing (its pixels on the layer or within the 0.4 % growth of it).

An uneven drawing is at most `Unsure` (`PositionPrior::supports` is false), at the saved place
when the score there reaches `PRIOR_UNSURE`, with no search: the set still backs the mark's
place, it only cannot account for the rest. A search `Found` under such a prior is held back to
`Unsure` too. The separate-piece and reach tests are unchanged.

Measured shares of the largest stretch (of the mark's area):

| drawings | photos | share |
|---|---|---|
| fixed set, grown or boxed by 0-61 px (0-4 % of the long side) | 3, 5, 8 | 0.000 |
| fixed mark and a thin moving mark 10-45 px above it, grown or boxed by 0-61 px | 3, 5, 8 | 0.200-0.525 |
| real set-a, 56 triples: the first guess as it is, cleaned, with brush dots, middle erased, shrunk by 8 px | 3 | 0.000-0.064 |
| the same, grown by 8 px | 3 | 0.003-0.138 (2 triples over 0.12) |
| the same, grown by 1, 2, 3 % of the long side | 3 | up to 0.210, 0.517, 0.649 (38, 40, 45 triples over 0.12) |

- The largest real values come from triples whose first guess caught a blob of scene beside the
  mark; erasing the scene parts of the guess brings them to 0.003 at most. Grown by 1 % or more,
  the guess's specks merge with the mark and stick out like a second mark: those drawings are
  now mostly `Unsure` at the saved place (grown 1 % was 96 `Found` of 112 before).
- Measured against the whole drawing instead, the two-mark stretches fell to 0.080 at a 61 px
  box, against 0.046 for the real first guesses: a big brush makes any stretch look small. The
  mark's own area does not grow with the brush.
- The set's edges cannot excuse a stretch here, unlike the far and separate parts: on photos of
  one shoot they rate shared scene at 0.05-0.15 (synthetic shoot) and up to 0.34 (the real grown
  drawings) of the layer's edges, above the `PRIOR_FAR_EDGES` bar, so they would let a second
  mark on such photos through as well.

The reviewer's harness, reproduced (no models, the emulated first guess, a photo counts as
`Found` astray when `Found` covers less than half of its moving mark):

| drawings over gaps 10-45 px, 3/5/8 photos | f96f498 | now |
|---|---|---|
| reviewer's set (as is, grown 5-30 px, box 5-20 px; gaps 10, 20, 30, 45) | 286 `Found` astray | 0 |
| the same at a gap of 15 px | 117 | 0 |
| sweep: grown and boxed by 0-61 px in 5 px steps, gaps 10, 15, 20, 30, 45 (1820 photos) | 700 | 0 (1820 `Unsure` at the saved place) |

The other synthetic counts are the same as at f96f498 (random 19 at the mark, 5 not found;
styles 20 not found; static patch far 10 at, next 5 at and 1 astray, next thin 3 at, 9 astray and
1 not found, faint 2 at and 11 not found; no `Found` astray anywhere).

Committed: `a_second_mark_beside_the_fixed_one_is_not_found` (the sweep in 0.5 % steps; no
prior that lets a photo be `Found` on any of the 3, 5 and 8 photo sets, and every photo of the
3-photo sets matched: 180 `Unsure` at the saved place, none `Found`; 39 s with the next test)
and
`swept_drawings_stay_at_the_set_position` (the fixed set with the same drawings, every photo
`Found` at the saved place).

Not covered:
- Photos of one shoot (one scene, the camera moving up to 30 px between shots) with a fixed mark
  and a moving second mark beside it, the same drawings: 176 of 1170 photos `Found` astray
  (743 at f96f498), all in the 5-photo set, where 3 shots line up and the layer also holds the
  scene they share. That inflates the mark's area, and the stretch measures 0.058-0.124. With 3
  and 8 photos: none.
- A second mark joined to the fixed one whose stretch holds less than 0.12 of the fixed mark's
  area, or a separate piece holding less than `PRIOR_UNEXPLAINED` 0.1 of the drawing, is not
  caught.

Tried and dropped, on the lead that a second mark recurs elsewhere in the set while a margin of
scene does not:
- The stretch scored on each other photo together with the rest of the drawing, both moved by up
  to 4 % of the long side: the real triples' scene blob scored 0.07-0.44, the two-mark sets up to
  0.34. No bar between them.
- The stretch alone near the saved place, with the photo's layer flattened so the stretch cannot
  match the fixed mark (the test's second mark is the top of the fixed one and recurs on it at
  0.96): the real blob 0.55-0.69, where the camera moved. But on a synthetic shoot with a moving
  second mark the scene around that mark recurs the same way (up to 0.999): 601 of 1456 photos
  `Found` astray.
- Recurring anywhere does not tell either: the scene of one shoot recurs too.

Real acceptance (Core ML; other work kept the machine busy, load averages given):
- `real_group_from_the_first_guess` (8+1), load 4.3-4.4: strip first look 1.93 s at most,
  match_all 2.5 s, 8 of 8 `Found` at the saved place, 0 elsewhere.
- `real_small_sets_keep_the_set_position`, load 12.7 -> 4.4: strip 104 of 104 at the same place
  (1.01 s median, 4.67 s max under load), step 3 136 of 136 (132 `Found`, 4 `Unsure`, the one
  triple of fix round 1), 0 elsewhere.
- `real_triples_with_edited_drawings` (56 x 13), load 12.7 -> 9.4: 0 `Found` elsewhere on every
  drawing, and nothing not found or elsewhere on any drawing but the shrunk ones. `Found` /
  `Unsure` at the saved place, f96f498 -> now: as is, cleaned, middle erased, brush dots and
  shrunk 8 px 97 / 15 -> 97 / 15; scene parts erased 112 / 0 -> 112 / 0; grown 8 px 97 / 15 ->
  91 / 21; grown 1 % 96 / 16 -> 29 / 83; grown 2 % 78 / 34 -> 22 / 90; grown 3 % 5 / 107 -> 2 /
  110; shrunk 1 % (re-run at f96f498) 21 / 27, 9 not found, 55 `Unsure` elsewhere -> 21 / 33, 9
  not found, 49 elsewhere. Fix round 2's shrunk 1 % row (40 elsewhere) was out of date after
  round 3. Plan 2c task 1 (pieces placed apart are held back as `Unsure`, never covered by the
  saved position, ruling 1.3): shrunk 1 % is now 21 / 14, 9 not found, 68 `Unsure` elsewhere (19
  photos moved from the saved place to where the search put them; no `Found` gained or lost).

`search_wins` (fix round 3, Minor 2) is now like for like: a search result elsewhere, `Found` or
`Unsure`, beats the saved place when the scored template (the layer cut, on the set's edges)
scores higher where the search put the drawing than at the saved place (`template::scores_at`).
The search's own score is not compared: it scores the whole drawing, mostly scene, and on photos
of one shoot follows the scene where it moved. Logged on the real triples' drawings shrunk by
1 % (the only real drawings that reach this branch often): on 9 photos the saved place now
stands where a search `Found` elsewhere (0.50-0.88, the layer cut there 0.05-0.25 against
0.23-0.41 here) used to win, and on 3 a search `Unsure` now wins (the cut 0.22-0.43 there
against 0.20-0.24 here). All 12 are `Unsure` either way, and 6 fewer photos sit elsewhere. No
other count changed.

## Detector specks in the first guess (Plan 2 fix wave, C1)

The first guess used to keep every component the detector found, union it with the batch layer
and grow the lot. On the synthetic `fixed` set the batch layer is clean (the mark alone), but the
detector also finds dozens of small specks on fur, vessels and stars, so a guess covered 4-11 %
of the photo for a mark of 1.22 %. Those specks went into the step-3 template (matching found the
mark in 1 of 8 photos) and into the saved watermark (its box spanned most of the photo, and the
offer took minutes on one core).

`pipeline::guess_photo` now passes the detector's mask through `keep_mark_parts` before the face
guard, the union with the layer and the growth:

| step | constant | value |
|---|---|---|
| "near" the layer, and the grouping distance of detector components | `LAYER_NEAR_FRAC` | 0.02 of the long side |
| the layer is the mark when the detector comes near at least this share of its pixels | `LAYER_SEEN` | 0.9 |
| without that, a group with less than this share of the largest group's pixels is a speck | `SPECK_FRAC` | 0.1 |

- Layer seen by the detector (the fixed set: 1.0 on every photo): only components near the layer
  stay.
- Otherwise (no layer, an empty one, or a layer of static scene edges the detector does not see,
  as in the random and styles sets, 0.0-0.95 per photo, mostly below 0.6): components near the
  layer stay, and so does every group of at least 10 % of the largest group. Tiled text is many
  groups of about the same size, so it stays.
- 0.02 is the distance at which components join one piece in `filter_layer` and the template
  (30 px at 1536). The rule "keep only components near any non-empty layer" (as first planned)
  cut the random set's recall to 0.974 and the styles set's to 0.642, because their layers hold
  scene edges while the marks move; the 0.9 gate keeps it to layers that are the mark.

`puw-dev guess --all --set target/synth/<set>` (new `--all`: every photo, with recall against
mask/), Core ML, before -> after:

| set | recall mean (min) | guess coverage % mean (min-max) | mark coverage % mean |
|---|---|---|---|
| fixed (8) | 1.000 (1.000) -> 1.000 (1.000) | 7.60 (3.84-11.03) -> 2.61 (2.48-2.76) | 1.22 |
| random (12) | 0.975 (0.704) -> 0.975 (0.704) | 6.73 (2.44-16.09) -> 4.64 (1.97-11.18) | 1.31 |
| styles (5) | 0.809 (0.049) -> 0.805 (0.047) | 13.34 (7.33-27.21) -> 11.65 (6.58-26.00) | 5.20 |

- fixed: 2.61 % is about the batch layer (1.90 %, the mark grown by 3 px) grown by the guess's
  7 px; the guess holds the whole mark and nothing else.
- styles: the 0.4 point drop is styles/02 (tiled text, 0.996 -> 0.981): the cut-off tiles at the
  photo's edges are small groups. styles/03 (full-frame thin lines) stays at 0.05, as before.
- Real sets (`guess --real`, 3 + 1 photos, coverage only, no ground truth): set 1 9.18 (8.89-9.46)
  -> 8.79 (8.44-9.11) %, set 2 6.40 -> 4.67 %. Set 1's layer is not seen by the detector (the
  faint outline), so it takes the size rule; its coverage is mostly the grown layer (R12). The
  overlay of set 2 was checked by eye: the whole mark is still in the guess.

`puw-dev bench --set ...` (guess and removal at 4096, Core ML), before -> after:

| set | recall mean | mark PSNR after, mean dB | time per photo, mean s |
|---|---|---|---|
| fixed | 1.000 -> 1.000 | 23.62 -> 23.58 | 34.9 -> 13.5 |
| random | 0.975 -> 0.975 | 27.67 -> 27.63 | 20.5 -> 12.5 |
| styles | 0.809 -> 0.805 | 19.98 -> 19.98 | 19.8 -> 14.8 |

The PSNR in the mark is unchanged (within 0.05 dB) and removal is faster, as less is painted.
Times are from one run each on a machine doing other work, so read them as a trend only.

Matching with the first guess as it is (no editing): `first_guess_matches_fixed_set_and_is_offered`
(puw-app session test, needs `PUW_MODELS_DIR`) confirms the representative's guess as the set area,
then `match_all` finds the mark on 8 of 8 fixed photos (was 1 of 8 in the Windows walkthrough).
Saved and offered again for the same photos, `suggest_saved` answers in 0.1 s with that watermark.

### Stray parts far from the mark (`template.rs`)

A piece of a template (components grouped at 2 % of the long side) with less than `CARRY_FRAC`
(0.1) of the largest piece's pixels is not searched for: `find` places the other pieces and
carries it along at its saved offset from the largest piece (same scale). `saved_score` scores
only the searched pieces, `main_bbox` gives their box (the saved watermark's picture uses it).
The smallest real part of a multi-piece mark in the tests (the ring logo beside the fixed
text) holds about 18 % of the text's pixels; a dot of the default 24 px brush about 2 %. Test
`stray_dot_is_carried_along`: random/00's mark plus a 25 px dot 300 px away gives the same
status and confidence as the mark alone on all 11 other photos, the dot lands at its offset, and
the main box is the mark's. Saved templates of earlier versions get this too (it is decided when
matching).

## App timings (Plan 2)

Measured with `cargo test -p puw-app --release --test timings -- --ignored --nocapture` (needs
`PUW_MODELS_DIR`, and `PUW_REAL_DIR` for the real rows), which drives `AppCore` the way the UI
does. Machine: Apple silicon Mac, Core ML (Neural Engine / GPU), nothing else heavy running. Aggregates only; the real set-a has 8 photos of 24.0 MP.
Two full runs were made; the table shows the second (the first differed by a few seconds at most).

| Step | Time |
|---|---|
| Finder load (segmenter + face), cold Core ML cache | 17.0 s |
| Remover load (LaMa), cold Core ML cache | 22.3 s |
| Finder load, warm cache (new engine, same cache folder) | 0.9 s |
| Remover load, warm cache | 1.9 s |
| detect, synthetic `fixed` (8 photos of 1536x1024, models loaded, 3 looked at) | 13.8 s |
| detect, real set-a (8 photos, 3 looked at, finder load and reading the set included) | 25.0 s |
| match_all, synthetic `random` (12 photos; 11 found, 1 not found) | 1.5 s |
| match_all, real set-a (8 photos; 1 found, 3 unsure, 4 not found) | 33.8 s |
| Preview of one 24 MP photo, remover loaded (edit image at 1024) | 13.4 s (was 25.8 s at 1536) |
| Preview of the same photo, first use (includes about 2 s remover load) | 17.4 s (was 29.1 s at 1536) |
| Removal of one 24 MP photo at Best (4096) | 78.0 s and 86.5 s (2 photos) |
| Removal of one 24 MP photo at Faster (2048) | 35.1 s and 33.1 s (2 photos) |

The real match_all row used the finder's own guess as the set area (no hand editing), so its
found/unsure split says nothing about matching quality; only the time is of interest.

Honest comparison with the spec: the preview target is about 15 s. At long side 1024 it measured 13.4 s with a warm
remover and 17.4 s the first time (single run, preview rows only; at 1536 it was 25.8 s and 29.1 s), so a warm preview meets the target and the first one is about 2 s over. Removal at Best takes 78-87 s per 24 MP photo, so a 100-photo set at Best is about
2.3 hours; at Faster it is about 34 s per photo (about 55 minutes for 100). The cold Core ML
compile (17 s + 22 s) happens once per machine and models folder; every later start takes
about 3 s. Where the preview time goes was not profiled here (the photo is decoded at full
size, the area is applied at the working size, then LaMa runs); that is the place to look if
the target matters.

## App timings (Plan 2b, watermark groups)

Same harness and machine as "App timings (Plan 2)" (Core ML, models and cache warm). Aggregates
only. The synthetic mixed set is 8 `fixed` photos, 4 logo photos and 2 photos with no watermark;
the real set is set-a (8 photos of 24.0 MP) plus set-b (1 photo) as one set of 9 photos, with group 1 from
set-a. One run.

| Step | Time |
|---|---|
| detect of the leftovers, synthetic mixed set (6 photos left, 3 looked at) | 4.2 s |
| place_on, one synthetic strip photo, first call (learns the drawing) | 0.34 s |
| place_on, the next 2 synthetic strip photos | 0.57 s in all |
| match_all of group 2, synthetic mixed set (6 photos; 4 found, 2 not found) | 0.3 s |
| use_saved, then match_all for a saved logo watermark (6 photos; 4 found, 2 not found) | 0.00 s + 0.4 s |
| detect of the leftovers, real (7 photos left, 3 looked at) | 23.4 s |
| match_all of group 2, real (7 photos; 1 found, 6 not found) | 6.1 s |
| place_on, one 24 MP strip photo, first call and again | 5.5 s and 5.1 s |

Against the spec's budget (one sample first guess plus one matching pass over the photos with no
group, and nothing more): a new group on the real set costs 23.4 + 6.1 = 29.5 s, which is those
two parts and nothing else; a saved watermark skips the first guess and costs only the matching
pass (0.4 s synthetic). Both rows fit. The real place_on is on a photo that does not carry the
second watermark (not found), and it does not get faster on a repeat: it reads and matches the 24 MP photo each time, so painting in step 2 on a big photo
is the thing to watch by hand (checklist section 11).

Plan 2b final fix, same harness (`real_group_from_the_first_guess`), real set as above, group 1
from the finder's own guess:

| Step | Before | After |
|---|---|---|
| place_on, 24 MP strip photo, first look | 5.5-5.8 s | 1.17 s at most (reads both photos, scores the set position, no search) |
| place_on after a stroke on the drawing, per strip photo | 5-6 s (matched again) | 0.70 s for the first (learns the drawing again), 0.01 s for the rest (placement kept) |
| place_on with the drawing sent back unchanged | 5.9 s (the draft was upsampled and never equal) | 0.01 s |
| full search on a 24 MP photo (a drawing with no set position) | | 7.8 s |
| stop half a second into that search: the call ends after | the rest of the search (about 7 s) | 0.04 s |
| match_all, group 1 (8 photos to match) | 12.2 s (scratch run of the review) | 6.0-6.7 s (three runs) |
| "Looks right" unchanged on a 24 MP photo | group marked edited, matching reset | nothing changes (0.0 s) |

A placement is kept per strip photo while the drawing's main box moves by at most 1 % of the
reference's sides (`KEEP_PLACEMENT`), for `Found` and `Unsure`; `NotFound` is looked for again
after every change of the drawing, as the change may be what finds it.

## Finding speed (Plan 2c)

Task 2 of Plan 2c: a cheap miss (`COARSE_REJECT`), the light finding profile (`FindProfile`,
`GuessOptions::light()`) and the speed of finding against the budgets. Machine: Apple silicon Mac,
Core ML, release build. The machine was busy with other work all through the runs: the load
average is given next to every timing and the numbers are higher than on a quiet machine.

### Cheap miss: `COARSE_REJECT`

A group search whose fast path is below `UNSURE` and whose best coarse score over all scales
(`template::coarse_best`) is below `COARSE_REJECT` ends `NotFound` with no fine look; the
confidence is the fast path's. It applies to the group search only, never per piece in
`search_each`, so a mark whose pieces moved apart is still reached (for a template of several
pieces the per-piece search still runs after a rejected group). `coarse_score_sweep` (ignored test
in `tests/template.rs`) prints the scores:

| Coarse score | Rows | Min | Max |
|---|---|---|---|
| true placement, `random` (template of 00, the 10 visible marks) | 10 | 0.386 | 0.829 |
| true placement, `styles` (own truth on itself shifted by 40 px) | 5 | 0.268 | 0.908 |
| true placement, `fixed` (template of 00) | 7 | 0.253 | 0.397 |
| true placement, all synthetic | 22 | 0.253 | 0.908 |
| `negative`, template of `random` 00 | 6 | 0.168 | 0.206 |
| `negative`, each `styles` template | 30 | 0.033 | 0.297 |
| `negative`, template of `fixed` 00 | 6 | 0.300 | 0.356 |
| real set-a, set-a's drawing (cleaned first guess of its first photo) on the other 7 | 7 | 0.248 | 0.623 |

`COARSE_REJECT` = 0.20: the largest multiple of 0.01 that is at most 0.8 x 0.253. Set-a's lowest
(0.248) stays above it, as required.

Effect on the synthetic sets: only `random 02` (the invisible mark, `NotFound` either way)
changes in `matching_is_unchanged_on_synthetic_sets`: confidence 0.07599 -> 0.00642 (the fast
path's, the search being cut short); that row is re-recorded. None of the `negative` rows
changes, and `cheap_miss_on_photos_without_it` found 0 of the 6 `negative` photos below the
constant with the `fixed` template (coarse 0.30-0.36), not the 4 the brief expected: a faint
`fixed` mark scores at its true place (0.25-0.40) about as high as a photo without it. The
count is printed, not asserted. The cut itself is pinned by `coarse_reject_cuts_the_search_short`
(the `styles` 02 and 03 drawings on the `negative` photos: coarse 0.03-0.19, 11 rows, each
`NotFound` with the fast path's confidence 0.00-0.09; the test fails with the constant at 0).

On the real set (`real_finding_costs`, full profile, photos without the watermark: set-b's drawing
on the 8 set-a photos and set-a's drawing on set-b, 9 searches, load average 8-9) the miss row is
0.571 s per photo with `COARSE_REJECT` at 0 and 0.267 s with 0.20.

### Recall of the profiles (`profile_recall`, ignored test in `tests/detect.rs`)

First guess of `guess_single` against the truth (IoU of the raw guess mask), mean / minimum:

| Profile | `fixed` (8) | `random` (12) | `styles` (5) | logo photos (4) |
|---|---|---|---|---|
| `full()` (scales 768, 1280, 2048, 2 votes) | 0.594 / 0.418 | 0.668 / 0.250 | 0.585 / 0.000 | 0.528 / 0.249 |
| `light()` (scale 1280, 1 vote) | 0.337 / 0.203 | 0.439 / 0.269 | 0.423 / 0.198 | 0.189 / 0.085 |

Matched `Found` or `Unsure` at the true place (the placed drawing covers at least half of the
truth), with the profile's grown guess cleaned by the truth (only what lies within twice the
growth of the truth stays, as a person erasing the scene would leave it): `random` 10 of 11,
`styles` 2 of 5, logo photos 3 of 3, for `full()` and for `light()` alike. False `Found` on the 6
`negative` photos with the `fixed` drawing: 0 for both. So once the drawing is cleaned, light finds
the same photos as full; what it loses is the tightness of the first guess (IoU above: `fixed`
0.59 -> 0.34, logo photos 0.53 -> 0.19, minimum 0.085), which the person pays for in erasing. Under
the brief's gate (no false `Found`, recall at the true place) light passes; if that looseness is
not acceptable for the processor-only machines, the setting to try is a second scale, e.g.
`long_sides: [768, 1280]` with one vote (double the segmenter runs of light, still a third fewer
than full), measured with this test before it is adopted. It was tried in Task 5 and not adopted
(see "The finding in the app" below). The light first guess still finds the
mark of `fixed/00` with IoU 0.41 (`light_guess_runs_one_scale`).
`default_guess_is_unchanged` holds the default guess of `fixed/00` (coverage 0.01593,
confidence 0.958).

### Costs (`real_finding_costs`, `synth_finding_costs` in `crates/puw-app/tests/timings.rs`)

Both measure on the matching pool (half the cores) with the models warm; times per photo unless
noted. `hit` is set-a's (or the fixed set's) drawing over the other photos with the set's layers;
`hit_nb` the same with a drawing the set does not back (the drawing plus a block of as many pixels
beside it, a prior that is `Some` but not backed, so the search runs on every photo); `moved` the
drawing without layers on photos it moved on; `miss` drawings on photos without them. Models
(every round counted as a full sample of `k` first guesses and one matching pass over every photo
left, the worst case):

```
layers24 = 3 x layers8
F   = load + 5 prep + 15 miss + layers24 + k guess
T_A = load + 200 prep + 2 (layers24 + k guess) + 198 hit + (80 + 15) miss
T_B = load + 200 prep + 3 layers24 + (10/8) layers8 + 4 k guess + 158 hit + 29 moved + 165 miss
Mac (full profile):      F <= 40,  T_A <= 300, T_B <= 300
Windows (light profile): F <= 120, T_A <= 300, T_B <= 300
```

The models below use the backed `hit`; the second line of each cell uses `hit_nb` (every photo a
search) as the worst case. They are models with a compact drawing (the truth mask, or the real
set's drawing): the measured scenario B in the app misses 300 s, see "Known budget miss" under
"The 200-photo synthetic set in the app" below.

Real set-a (8 photos of 24 MP) and set-b (1 photo), `real_finding_costs`:

| Profile (sample) | load | prep | hit | hit_nb | moved | miss | layers8 | guess | F | T_A | T_B | load average |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `full()` (3), Core ML | 0.94 s | 0.063 | 0.193 | 2.95 | 1.33 | 0.266 | 5.64 s | 6.47 s | 41.6 | 149.8 | 262.1 | 21 |
| `light()` (1), Core ML | 0.94 s | 0.064 | 0.113 | 2.23 | 0.66 | 0.056 | 5.61 s | 2.07 s | 21.0 | 79.2 | 125.8 | 24 |
| `light()` (1), processor only (proxy for Windows) | 0.29 s | 0.064 | 0.112 | 2.22 | 0.65 | 0.057 | 5.62 s | 10.38 s | 28.7 | 95.1 | 158.0 | 18 |

With `hit_nb` as the hit (worst case: every photo of the set is a search with a big drawing): `full()`
F 41.6, T_A 694.6, T_B 696.8; `light()` 21.0 / 498.8 / 460.7; processor only 28.7 / 512.2 / 490.9.
The moved row on the real set is not at the new place: the real first guess covers about 95 % of the
photo's height, so a shift of 5 % of it takes the drawing out of the frame and the search ends not
found; the row times that full search (the synthetic row below does find its photos).

Synthetic 24 MP photos (8 fixed, 4 logo, 6 without; JPEG 92), `synth_finding_costs`:

| Profile (sample) | load | prep | hit | hit_nb | moved | miss | layers8 | guess | F | T_A | T_B | load average |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `full()` (3), Core ML (`PUW_BUDGET=mac`) | 0.93 s | 0.041 | 0.005 | 0.354 | 0.094 | 0.137 | 4.69 s | 6.62 s | 37.1 | 90.9 | 162.7 | 16 |
| `light()` (1), processor only (`PUW_BUDGET=windows`) | 0.33 s | 0.040 | 0.005 | 0.349 | 0.091 | 0.136 | 4.72 s | 10.36 s | 27.1 | 71.1 | 123.9 | 23 |

Against the targets: the synthetic rows pass both (Mac and the Windows proxy), as models with a
compact drawing; the measured scenario B misses (see "Known budget miss" below). The real Mac row
meets `T_A` and `T_B` and misses `F` by 1.6 s at load average 21 (41.6 against 40): of its 41.6 s,
`layers24` is 16.9, the three first guesses 19.4, the 15 misses 4.0, the load 0.9, the 5
preparations 0.3. The levers of the brief: the cheaper set check is already in (Task 1 shares one
`Target` per photo and `scores_at` runs only when the search is not `NotFound`; the single-photo
split of a search with a big drawing is 0.14 s for the set position, 5.7 s for the search, 0.14 s
for `scores_at`); smaller copies would cut the miss term only (4 s of the 41.6) and were not built;
half-size fine looks cut the worst-case `hit_nb` from 2.95 to 2.28 s on the real set but do nothing
for `F`, so they were not kept. The Windows rows are measured by the CI step (`windows-latest`,
`PUW_BUDGET=windows`); the processor-only Mac row is the proxy.

`real_triples_with_edited_drawings` (56 x 13) with `COARSE_REJECT` 0.20, load average 5-6, 2848 s:
every count equals the Task 1 record (97/15, 112/0, 91/21, 29/83, 22/90, 2/110, shrunk 1 % 21/14
with 9 not found and 68 `Unsure` elsewhere, shrunk 2 % 5/5, shrunk 3 % 2/1); 0 `Found` elsewhere.

### The finding in the app (`find_groups`, Task 5)

Real set-a (8 photos of 24 MP) and set-b (1 photo), `real_finding_rounds` in
`crates/puw-app/tests/timings.rs`, full profile, Core ML, models warm, load average 6-10:

| Total | First group | Rounds | Groups | Prepared | Round: layers (9 photos) | Round: 3 first guesses | F (this round) | T_B (this round) |
|---|---|---|---|---|---|---|---|---|
| 36.1 s | 27.7 s | 1 | 2 | 9 of 9 photos | 5.46 s | 22.29 s | 43.9 s | 271.6 s |

Every set-a photo joined one group `Found` at identity (0 yellow checks, 0 "?"); the set-b photo
made its own group. `F` and `T_B` are the models of the costs above with this run's round in place
of the modelled one (`layers8` = the measured layers, `guess` = a third of the measured guesses,
which here also hold building the drawing's template and preparing each sampled photo from the
same pixels); the other costs are the full Core ML row above. Against the first-group target the
real run is under 40 s (27.7 s for 9 photos); the 200-photo model with this round is 43.9 s, over
by 3.9 s, the same term as Task 2's 41.6 (the first guesses, 7.4 s each here).

Recall of the profiles in the app (`profile_recall_on_the_mixed_set`, ignored test in
`crates/puw-app/tests/find.rs`: `find_groups` with the models on the mixed set plus `random`, 26
photos: 20 with the text, 4 with the logo, 2 without; load average 6-14):

| Profile | Time | Rounds | Text photos in their group | Logo photos in their group | Watermarked in the right group | Plain photos in no group | Group sizes |
|---|---|---|---|---|---|---|---|
| `full()` | 32.1 s | 2 | 16 of 20 | 4 of 4 | 0.83 | 0 of 2 | 16, 4, 2, 4 |
| `light()` | 86.2 s | 6 (capped) | 15 of 20 | 1 of 4 | 0.67 | 0 of 2 | 16, 1, 1, 1, 1, 4 |

At the app level `light()` is clearly worse than `full()`: no group holds more than one of the
logo photos, and the search runs into the round cap. Two ways out were measured, and neither was
adopted:

- The closing setting named above (`light()` with `long_sides: [768, 1280]`, one vote), same test,
  load average 7-13: 73.6 s, 6 rounds (capped), text 14 of 20, logo 1 of 4, right group 0.62
  (full in the same run: 30.0 s, 2 rounds, 16 of 20, 4 of 4, 0.83). It does not match full, so
  it was reverted.
- `full()` with the segmenter on the processor (`real_finding_rounds` with `PUW_PROCESSOR=1`,
  load average 11-13): total 156.8 s, first group 148.1 s, 1 round, 2 groups, set-a all `Found`;
  the round's layers 6.24 s and 3 first guesses 141.91 s. With this round in the models of
  "Costs" (the other costs from the processor-only row): `F` 162.1 s, `T_B` 690.6 s, against the
  gate of 60 s and 180 s for using full everywhere (60 % of the Windows budget).

So processor-only machines keep `light()` (`profile_for`), with app-level right-group 0.67
against 0.83: full on the processor breaks the 5-minute Windows budget, and the board with "Look
for this watermark" is the answer to the photos light misses.

The two plain photos ending in a group were traced: each makes a group from its own first guess
(a drawing of scene), and other photos join it with "?" only, except under `light()`, where one
plain photo joins the text group as `Found` on a scene it shares with that group's frame photo
(the synthetic photos are cropped from 8 shared scenes, a fixture artifact). Two rules pin this:
no plain photo is `Found` or a yellow check in a group beside another sure photo
(`plain_sure_beside_others`, asserted for `full()` in `real_guesses_find_the_fixed_group` and
`profile_recall_on_the_mixed_set`), and a group's frame photo has a "?" unless another photo
joined the group as `Found` or a yellow check (`unconfirmed_frame_is_unsure`), so a drawing of
scene is never cleaned without a look.

## App timings (Plan 2c, groups board)

Harness: `crates/puw-app/tests/timings.rs` (`app_timings`, `real_finding_costs`,
`real_finding_rounds`, `synth_finding_costs`, and `synth_set_finding`, added in Task 15), release
build, Apple silicon Mac with 10 cores, models and Core ML cache warm (the first load is printed
separately and not counted). Run on 2026-11-27 at ed7bbbf plus the harness rows. The machine was
under heavy unrelated load throughout (load average 4-13, one spike to 38 during the shipped run
of the 200-photo set); the load average is given next to each number. Aggregates only.

### Finding in the app (Mac, Core ML, `app_timings`; load average 4.1-5.4 at the 1-minute mark)

| Row | Time | Rounds | Groups |
|---|---|---|---|
| Synthetic fixed set (8 photos) | 14.2 s | 1 | [8] |
| Synthetic random set (12 photos) | 14.7 s | 2 | [9, 2, 1] |
| Synthetic mixed set (14 photos) | 17.0 s | 2 | [8, 4, 2] |
| Synthetic mixed set with a saved watermark (14 photos) | 14.9 s | 1 | [4, 8, 2] |
| Real set-a (8 photos of 24 MP, finder load included) | 29.5 s | 1 | [8] |
| Real set-a + set-b | 37.3 s | 1 | [1, 8], 1 "?" |

Time to the first group (`real_finding_rounds`, as shipped, load average 6.1): total 36.0 s, first
group 27.5 s, 1 round, 2 groups, `photos_prepared` 9 of 9 photos, 3 first guesses 22.06 s, layers
5.48 s.

### `F`, `T_A`, `T_B` per machine and profile

`F` = first group, `T_A` = all of a 200-photo set with one watermark, `T_B` = the mixed 200-photo
set (formulas of "Costs" above), models warm. These are models with a compact drawing: the
measured scenario B misses 300 s, see "Known budget miss" in the next section.

| Set | Machine, profile | F | T_A | T_B | Load average |
|---|---|---|---|---|---|
| Real set-a + set-b | Mac, `full()`, Core ML | 41.0 s | 148.0 s | 260.4 s | 8.65 |
| Real set-a + set-b | Mac, `light()`, Core ML | 20.9 s | 79.6 s | 126.2 s | 8.17 |
| Real set-a + set-b | Mac, `light()`, processor only | 29.0 s | 95.2 s | 159.4 s | 7.69 |
| Synthetic 24 MP | Mac, `full()`, Core ML | 36.9 s | 90.0 s | 161.0 s | 10.36 |
| Synthetic 24 MP | Mac, `light()`, processor only (Windows proxy) | 32.2 s | 83.6 s | 146.6 s | 13.35 |
| Synthetic 24 MP | Windows `windows-latest` runner | ____ (pending: CI windows-latest) | ____ | ____ | ____ |

Recall per profile (Task 5 record, `profile_recall_on_the_mixed_set`, 26 photos): `full()` 0.83
of the watermarked photos in the right group, `light()` 0.67.

### The 200-photo synthetic set in the app (`synth_set_finding`)

100 photos of one text, 60 of a ring logo, 30 of bars, 10 without a watermark (24 MP JPEG; written
by `synth_finding_costs` with `PUW_SYNTH_SET`). The whole app-level finding, models warm:

| Run | First group | Total | Rounds | Groups (sizes) | Not grouped | "?" | Load average (1 min) |
|---|---|---|---|---|---|---|---|
| Mac processor-only proxy, light (prefer_gpu false, `light()`), Task 15 | 28.0 s | 899.3 s | 6 (capped) | 6 [100, 10, 3, 3, 2, 2] | 80 | 7 | 10.4 |
| Mac as shipped (Core ML, `full()`), Task 15 | 33.6 s | 911.0 s | 6 (capped) | 15 [100, 34, 18, 10, 5, 5, 5, 5, 4, 2, 2, 2, 2, 1, 1] | 4 | 61 | 7.7 (spike to 38) |
| Light, processor only, 1fa9db8 with probes (diagnosis) | 22.4 s | 834.7 s | 6 (capped) | 6 [100, 10, 3, 3, 2, 2] | 80 | 7 | 6.9-12.7, mean 8.3 |
| Full, Core ML, 1fa9db8 with probes (diagnosis) | 33.4 s | 938.7 s | 6 (capped) | 15 [100, 34, 18, 10, 5, 5, 5, 5, 4, 2, 2, 2, 2, 1, 1] | 4 | 61 | 6.4-30.7, mean 13.3 |
| Light, processor only, fine windows keep the template's spectra | 24.8 s | 713.7 s | 6 (capped) | 6 [100, 10, 3, 3, 2, 2] | 80 | 7 | 7.0-13.4, mean 9.4 |
| Full, Core ML, fine windows keep the template's spectra | 33.5 s | 748.3 s | 6 (capped) | 15 [100, 34, 18, 10, 5, 5, 5, 5, 4, 2, 2, 2, 2, 1, 1] | 4 | 61 | 5.8-10.4, mean 8.4 |
| Windows test VM, light | ____ (pending: VM) | ____ | | | | | |

By watermark (both profiles, before and after alike): light: w1 100 in one group; the other five
groups hold 6, 2, 2, 2 and 2 ring photos (plus 3 bars and 1 plain in the first, 1 bars in two
others); not grouped: 46 ring, 25 bars, 9 plain. Full: w1 100 in one group; the ring photos are
spread over 7 groups (29, in a group with 32 "?"; 16, 4, 4, 2, 2, 2) and 1 is not grouped, the bars and plain
photos over the rest.

First group: light 24.8 s against the PC target of 120 s, full 33.5 s against 40 s: both meet.
Total: 713.7 s (light) and 748.3 s (full) against 300 s: both miss, by 2.4x and 2.5x. Where it
goes (Task 15 diagnosis: temporary probes per round and matching pass, removed after):

- The cost model's per-photo costs are those of a compact drawing (the truth mask in
  `synth_finding_costs`: miss 0.137 s). The app's drawing is a sampled photo's raw first guess,
  and on this set the first guess of every ring, bars and plain photo holds pieces of scene beside
  the mark (light: 5-10 % of the photo, up to 13 pieces; full: 1-3 %, 4-17 pieces). Searching such
  a drawing costs 5-9 s of thread time per photo: the group template spans the pieces' union box
  (fine windows of about 0.8 Mpx), `search_each` then searches every piece, and `COARSE_REJECT`
  cuts 109 of 548 group searches (full). These passes take 673 s of the light total (5 passes)
  and 723 s of the full one (12 passes), before the fix; they find 0-33 photos each, so the
  rounds run to the cap.
- The ring set splits for the same reason: in light the scene piece is the largest, the ring
  holds under `CARRY_FRAC` of it and is only carried, so the drawing is scene; in full the ring is
  found per piece with the scene pieces placed anywhere, so ring photos join pieces apart ("?")
  or not at all. A round with a batch layer also adds that layer (the majority's mark) to the
  first guess of a photo that does not show it (one extra piece at the text on the ring and bars
  photos of round 1).
- Not causes: every photo is prepared once (199 cache misses, all later lookups hits, no
  eviction: 200 prepared photos take 629 MB of the 800 MB); lock waits 0 ms; the pool runs at
  4.9 of 5 threads.
- Fixed: each fine window of a search recomputed the template's spectra, although the windows of
  one search share a size. `ncc::NccTemplate` keeps them (bit for bit the same scores): NCC time
  -28 to -31 % in a one-thread micro-profile; -14.5 % of the light total, -20 % of the full total
  (partly lower load), the same groups.
- Known budget miss. Scenario B takes 713.7 s (light) and 748.3 s (full) against 300 s (load
  7-13). The cause is the first guess: on these backgrounds the segmenter marks 1-10 % of each
  photo as scene beside the mark (the ring is about 0.2 %), in both profiles, and every drawing
  made of those scattered pieces is expensive to search and finds few photos. Two attempts were
  measured with temporary probes (full profile's first guesses, each piece scored alone) and
  dropped before any code went in:
  - Keep a piece only where it scores at its own place (scale 1, +-2 px) at least `UNSURE` on two
    of up to 8 other photos left. It drops the real set's watermark: on real set-a the main piece
    of every photo (17-34 % of the photo, the mark with the scene around it) scores 0.11-0.30 on
    the other 7, never 0.35 on even one, and 0.11-0.25 in the triples. 5 of the 8 photos and all
    12 triple photos would make no drawing.
  - The same rule, with a piece that holds part of the round's batch layer also kept, a guess
    with no supported piece cut to its largest piece, and the layer added to a first guess only
    when the photo shows it. The real main pieces would stay (every real photo shows its layer at
    0.40-0.58), but the prediction was only about 230 s (full) and 270 s (light) at load 8, too thin a
    margin. It would also make Found groups out of static scene (a supported scene piece scored
    0.87-0.95 on all 4 bars and plain photos checked; the synthetic backgrounds come from 8
    shared scenes), and logo recall in the mixed set would depend on which logo photo is sampled
    (2 of 4 logo guesses in full and all 4 in light would keep a scene piece).
  What would be needed: a segmenter export that marks less scene beside the mark; or a longer
  budget, or a lower round cap (more photos left for "Look for this watermark"), for sets with
  several watermarks; or a test that tells a mark from static scene (the photos' luma under the
  piece varies under a mark), designed and gated like any matching change.

The Mac `F` of the real set stays about 1 s over 40 (41.0 s at load 8.65; the Task 2
record was 41.6 s), while the app's first group on the real set (27.5 s) and on the synthetic
200-photo set (33.5 s) meet 40 s.

### Cleaning one 24 MP photo (`app_timings`, remover loaded; load average 5.2-5.4 at the 1-minute mark)

| Row | Time |
|---|---|
| Best (4096), 2 photos | 106.8 s, 84.0 s |
| Faster (2048), 2 photos | 23.5 s, 22.8 s |
| Best, one photo with a turned spot (3 degrees about the frame's middle) | 74.9 s |

The Best photo 1 of 106.8 s is above the Plan 2 record of 78-87 s: the machine ran at load average
10 over this run, and it was not rerun. The turned spot costs nothing beyond a plain Best clean.

### One painting stroke's `viewOn` (Task 9 carry-over)

`SharedDrawing.viewOn` over a whole 6000 x 4000 frame (24 MP), vitest in node, 5 runs each after a
warm-up, load average 4.6-9.6: identity spot 303-312 ms, moved and scaled spot 303-312 ms, turned
spot 317-322 ms. The view is rebuilt for the whole frame, so one stroke pays this once per photo
view. The cost scales with the frame's pixel count; the editor's frame is the edit size, which
was not measured here, so a smaller frame costs proportionally less. Not optimised in this task.

### Yellow-check trade-off

An uneven drawing (`!whole`) and an `Unsure` result of the `speaks` path at the shared spot are a
yellow check: the photo is cleaned without a look. So a parked two-mark set (one fixed mark, one
that moves) can be cleaned with the moving mark left in the photo. The owner may ask for "?" in
that case instead, which would stop Next until the photo is looked at.

## Thin lines (`thin.rs`, owner report 2026-11-30)

Owner's real set (8 photos, 24 MP, outline lettering): the first guess filled every letter and
was grown, 6.8-7.4 % of the photo, so cleaning repainted the letters' insides. Measured with
`puw-dev guess`, `puw-dev run --find-only` and a scratch prototype (numbers only, no photo
content):

| | before | after |
|---|---|---|
| first guess, share of the photo | 6.76-7.43 % | 2.38-2.44 % (all 8 photos) |
| pixels changed by more than 8 levels, one cleaned photo at Best (prototype drawing) | 3.32 % | 1.11 % |
| `match_photo` with the set's layer, other 7 photos (prototype drawing) | Found 0.461-0.563 | Found 0.510-0.562 |

Matching is unchanged: a template built from the thin drawing scores about as well as one
built from the filled drawing, also in the free search (both miss 4 of 7 photos there).

### Line test, per layer pixel (`LINE_RATIO` 1.0, `LINE_WIDTH_FRAC` 0.1 %)

Profile across the line (half length 0.4 % of the long side, direction from the photos' Sobel
structure tensor over the 3x3 neighbourhood), on at most 8 photos. Thin when the median over the
photos of `|end difference| / largest swing` is below 1.0 (about 0 for a line, 2 for a step) and
the median profile, each photo's profile less the straight line between its ends, is at most
max(3, 0.1 % of the long side) samples wide at half its peak. The width is taken on the median
profile because per photo a busy scene widens it: on the owner's set over half of the per-photo
profiles were wider than 6 samples, the median profiles mostly 1-3.

### Share per bridged part (`LINE_SHARE` 0.6)

Share of a part's judged layer pixels (at most 4000 per part) on thin lines:

| set | shares |
|---|---|
| owner's set, letter parts | 0.79-0.98 |
| owner's set, other parts (scene that stays put) | 0.33-0.46 |
| synthetic solid text (white 0.25, dark 0.2, faint white 0.12; 8 photos) | 0.03-0.07 |
| synthetic fixed set (outline 6 px wide at 1536) | 0.04 |
| synthetic random set (scene edges that stay put) | 0.03-0.24 |

So no synthetic set gets thin lines, and their first guesses are the same as before the change
(solid sets recall 1.000 / 0.853 / 0.760 minimum, fixed 1.000, random 0.704, styles 0.002, as
before).

### When the lines are the whole mark (`LINES_SEEN` 0.3)

Share of the thin lines that the detector's guess (after the face guard's first step, grown)
covers, per photo: owner's set 0.38-0.51; synthetic random set, whose 1536x1024 layer is scene
edges that stay put while the mark moves, 0.00-0.20 (measured with the first version of the
line test). Below it the guess is the same as before.

### Memory and time (`build_set_layers`, release build, macOS peak memory footprint)

The judged photos are cut out around the strong lines before the full photos are dropped, at
most 256 MB (fewer photos, at least 3, when the crops are larger), and the mask work runs on a
crop around the layer. Same photos, before / after:

| set | before | after |
|---|---|---|
| synthetic 36 MP, 40 photos (outline mark) | 2.40 GB, 15.7 s | 2.47 GB, 15.6 s |
| synthetic 36 MP, 8 photos | 1.50 GB, 6.7 s | 1.86 GB, 6.7 s |
| owner's set, 24 MP, 8 photos | 1.37 GB, 5.4 s | 1.58 GB, 6.0 s |

Known leftover: a short faint line that the layer misses is not in the guess before or after, so
it stays in the cleaned photo unless painted by hand. With the lines as the whole mark, a separate
faint part of the mark that the layer misses is dropped from the guess too.

Each connected piece of the layer is also judged on its own: a piece below `LINE_SHARE` that was
bridged into a part of thin lines (a solid dot or logo next to outline lettering) is no line and
keeps its fill.

Parked (review, 2026-11-30): the normal from the 3x3 neighbourhood misses the outer ring of a
line's layer (pixels 3 px from a 1 px line), which likely holds the owner's letter shares down to
0.79 and the need for `LINE_SHARE` 0.6 (scene parts at 0.46); a 5x5 normal could raise the margin.
The judged-pixel cap is per part (4000), not for the whole layer, so a layer of many parts is
judged nearly pixel by pixel. The window is cut around every strong pixel, so scattered static
scene edges give a full-frame crop and only 3 judged photos at 36 MP (this errs towards no thin
lines).
