//! Finding the groups: `find_groups_with` with each photo's truth as its first guess (no model),
//! "Look for this watermark", and `find_groups` with the models (`PUW_MODELS_DIR`).

mod common;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use common::{
    Calls, Recorder, add_synth, assert_counts, board_photo, fixture, group_of, group_sets,
    logo_photos, mixed_set, model_fixture, noop, rect_area, ring_logo, synth, synth_truth,
    truth_guess,
};
use image::{GrayImage, Luma, RgbImage};
use puw_app::{AppCore, BoardState, FindReport, MoveTo, ProgressEvent, ROUND_CAP, Spot};
use puw_core::{FindProfile, Guess, Library, LoadedPhoto, Mask, SavedWatermark, SetLayers};

fn find(core: &AppCore) -> (FindReport, Vec<u32>) {
    let calls = Calls::default();
    let r = core.find_groups_with(&noop, &truth_guess(&calls)).unwrap();
    (r, calls.into_inner().unwrap())
}

fn sorted(mut v: Vec<u32>) -> Vec<u32> {
    v.sort_unstable();
    v
}

fn near(a: &Spot, b: &Spot, tol: f32) -> bool {
    [
        (a.a, b.a),
        (a.b, b.b),
        (a.c, b.c),
        (a.d, b.d),
        (a.e, b.e),
        (a.f, b.f),
    ]
    .iter()
    .all(|(x, y)| (x - y).abs() <= tol)
}

fn photos_of(b: &BoardState, n: u32) -> Vec<u32> {
    group_sets(b)
        .into_iter()
        .find(|g| g.0 == n)
        .map(|g| g.1)
        .unwrap_or_default()
}

/// The group holding exactly `ids`, if any.
fn group_with(b: &BoardState, ids: &[u32]) -> Option<u32> {
    let want = sorted(ids.to_vec());
    group_sets(b).into_iter().find(|g| g.1 == want).map(|g| g.0)
}

#[test]
fn mixed_set_makes_two_groups() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let (r, calls) = find(&f.core);
    assert_counts(&f.core);
    let b = f.core.board();
    assert!(!b.finding && b.still_looking.is_empty());
    assert_eq!(b.groups.len(), 2, "{:?}", group_sets(&b));
    assert!(group_with(&b, &m.fixed).is_some(), "{:?}", group_sets(&b));
    assert!(group_with(&b, &m.logos).is_some(), "{:?}", group_sets(&b));
    assert_eq!(sorted(b.not_grouped.clone()), sorted(m.plain.clone()));
    let unique: HashSet<u32> = calls.iter().copied().collect();
    assert_eq!(
        unique.len(),
        calls.len(),
        "a photo guessed twice: {calls:?}"
    );
    assert!(calls.len() as u32 <= 3 * r.rounds, "{r:?} {calls:?}");
    assert_eq!(r.new_groups, 2);
    assert!(!r.stopped && !r.capped);
    // Every group has its drawing; the board's current group is the first one.
    assert!(b.groups.iter().all(|g| g.has_drawing && g.can_save));
    assert_eq!(b.current, Some(b.groups[0].number));
}

#[test]
fn moving_watermark_is_one_group() {
    let f = fixture(None);
    let names: Vec<String> = (0..12).map(|k| format!("{k:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut ids = add_synth(&f.core, "fixed", &refs[..8]);
    ids.extend(add_synth(&f.core, "random", &refs));
    let sizes: HashSet<(u32, u32)> = f
        .core
        .photos()
        .iter()
        .map(|p| (p.width, p.height))
        .collect();
    assert_eq!(sizes.len(), 4, "{sizes:?}");
    find(&f.core);
    assert_counts(&f.core);
    let b = f.core.board();
    let first = &b.groups[0];
    // Every photo but two: `random/02` (its mark cannot be seen) and `random/05`, on which
    // the round's drawing (the truth of `fixed/05`) scores 0.15; that one is found by its own
    // queued guess instead, which is found nowhere else.
    assert!(first.photos.len() >= 18, "{:?}", group_sets(&b));
    for g in &b.groups[1..] {
        assert_eq!(g.photos.len(), 1, "{:?}", group_sets(&b));
        assert!(g.photos[0].unsure, "{g:?}");
    }
    // Each photo the group holds without a "?" has the drawing at its own watermark, wherever
    // that is on the photo: the shape's box on the photo is the truth's box.
    let truth_of = |id: u32| {
        let k = ids.iter().position(|&i| i == id).unwrap();
        if k < 8 {
            synth_truth("fixed", refs[k])
        } else {
            synth_truth("random", refs[k - 8])
        }
    };
    let mut checked = 0;
    for p in first.photos.iter().filter(|p| !p.unsure) {
        let t = truth_of(p.id);
        let want = puw_core::mask::bbox(&t).unwrap();
        let got = f
            .core
            .clean_bounds_for_tests(p.id)
            .expect("an area on the photo");
        let tol = (0.01 * t.width().max(t.height()) as f32).max(4.0) as i64;
        let want = [
            want.left() as i64,
            want.top() as i64,
            want.width() as i64,
            want.height() as i64,
        ];
        let got = got.map(i64::from);
        assert!(
            got.iter().zip(want).all(|(g, w)| (g - w).abs() <= tol),
            "photo {}: area {got:?}, watermark {want:?}",
            p.id
        );
        checked += 1;
    }
    // 14 today: the other 4 of the 18 joined with a "?" and are looked at before cleaning.
    assert!(
        checked >= 14,
        "{checked} photos checked: {:?}",
        group_sets(&b)
    );
}

/// Saves the template of `logos[0]` (built from its truth) in the library as "Studio logo".
fn save_logo(core_dirs: &puw_app::DataDirs, photo: &Path, truth: &GrayImage) {
    let img = image::open(photo).unwrap().to_rgb8();
    let t = puw_core::build_template(&img, truth);
    let w = SavedWatermark::new("Studio logo", t, Vec::new());
    Library::open(&core_dirs.watermarks)
        .unwrap()
        .save(&w)
        .unwrap();
}

#[test]
fn saved_watermarks_go_first() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    save_logo(
        &f.dirs,
        &dir.path().join("marked").join("logo-00.png"),
        &m.logo_truths[0],
    );
    let (r, calls) = find(&f.core);
    assert_counts(&f.core);
    let b = f.core.board();
    let g = &b.groups[0];
    assert_eq!(g.number, 1);
    assert_eq!(g.saved_name.as_deref(), Some("Studio logo"));
    assert_eq!(photos_of(&b, 1), sorted(m.logos.clone()));
    assert!(g.has_drawing && !g.can_save && !g.edited);
    assert!(
        calls.iter().all(|id| !m.logos.contains(id)),
        "a logo was guessed: {calls:?}"
    );
    assert!(group_with(&b, &m.fixed).is_some(), "{:?}", group_sets(&b));
    assert_eq!(r.new_groups, 2);
}

#[test]
fn saved_watermark_off_the_sample_is_not_matched_everywhere() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let logo = logo_photos(dir.path(), 1);
    save_logo(&f.dirs, &logo[0].0, &logo[0].1);
    let names: Vec<String> = (0..8).map(|k| format!("{k:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    add_synth(&f.core, "fixed", &refs);
    add_synth(&f.core, "negative", &["04", "05"]);
    find(&f.core);
    assert_counts(&f.core);
    let b = f.core.board();
    assert!(b.groups.iter().all(|g| g.saved_name.is_none()), "{b:?}");
    assert!(
        f.core.photos_prepared() <= f.core.photos().len(),
        "{} prepared",
        f.core.photos_prepared()
    );
}

#[test]
fn each_photo_is_prepared_once() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    find(&f.core);
    assert!(
        f.core.photos_prepared() <= f.core.photos().len(),
        "{} prepared for {} photos",
        f.core.photos_prepared(),
        f.core.photos().len()
    );
}

/// A box of `w` x `h` at `(x, y)` on a photo of `size`.
fn box_mask(size: (u32, u32), x: u32, y: u32, w: u32, h: u32) -> Mask {
    Mask::from_fn(size.0, size.1, |px, py| {
        let inside = px >= x && px < x + w && py >= y && py < y + h;
        Luma([if inside { 255 } else { 0 }])
    })
}

#[test]
fn a_guess_found_nowhere_else_is_a_one_photo_group() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let calls = Calls::default();
    let truth = truth_guess(&calls);
    let lone = m.plain[0];
    let guess = |id: u32, photo: &LoadedPhoto, layers: &SetLayers| {
        if id == lone {
            return Ok(Guess {
                mask: box_mask(photo.rgb.dimensions(), 100, 100, 200, 60),
                confidence: 0.9,
            });
        }
        truth(id, photo, layers)
    };
    f.core.find_groups_with(&noop, &guess).unwrap();
    assert_counts(&f.core);
    let b = f.core.board();
    let g = group_of(&b, lone).expect("the box made a group");
    assert_eq!(photos_of(&b, g), vec![lone]);
    assert!(board_photo(&b, lone).unwrap().unsure);
    assert!(group_with(&b, &m.fixed).is_some() && group_with(&b, &m.logos).is_some());
}

#[test]
fn empty_guesses_end_the_search() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    let calls = Calls::default();
    let empty = |id: u32, photo: &LoadedPhoto, _: &SetLayers| {
        calls.lock().unwrap().push(id);
        let (w, h) = photo.rgb.dimensions();
        Ok(Guess {
            mask: Mask::new(w, h),
            confidence: 0.0,
        })
    };
    let r = f.core.find_groups_with(&noop, &empty).unwrap();
    assert_eq!(r.rounds, 1, "{r:?}");
    assert_eq!(r.new_groups, 0);
    assert_eq!(calls.lock().unwrap().len(), 3);
    let b = f.core.board();
    assert!(b.groups.is_empty());
    let all: Vec<u32> = f.core.photos().iter().map(|p| p.id).collect();
    assert_eq!(b.not_grouped, all);
    assert_counts(&f.core);
}

/// `n` photos of noise, each its own (seeded by its index), in two sizes, written into `dir`.
fn noise_photos(dir: &Path, n: u32) -> Vec<PathBuf> {
    (0..n)
        .map(|k| {
            let (w, h) = if k % 2 == 0 { (800, 600) } else { (600, 800) };
            let mut state = 0x9E37_79B9u32.wrapping_mul(k + 1);
            let img = RgbImage::from_fn(w, h, |_, _| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                let v = (state >> 24) as u8;
                image::Rgb([v, v / 2 + 60, 255 - v])
            });
            let p = dir.join(format!("noise-{k:02}.png"));
            img.save(&p).unwrap();
            p
        })
        .collect()
}

#[test]
fn round_cap_stops_the_search() {
    // A box drawn on a scene is found on every photo of the synthetic sets (it is mostly
    // texture), so the photos here are noise, where a box is found nowhere else.
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let added = f.core.add_paths(&noise_photos(dir.path(), 26)).unwrap();
    assert_eq!(added.added.len(), 26);
    let calls = Calls::default();
    let boxes = |id: u32, photo: &LoadedPhoto, _: &SetLayers| {
        calls.lock().unwrap().push(id);
        let x = 40 + (id * 97) % 400;
        let y = 40 + (id * 53) % 300;
        Ok(Guess {
            mask: box_mask(photo.rgb.dimensions(), x, y, 120, 40),
            confidence: 0.9,
        })
    };
    let r = f.core.find_groups_with(&noop, &boxes).unwrap();
    assert!(r.capped && r.rounds == ROUND_CAP, "{r:?}");
    let calls = calls.into_inner().unwrap();
    assert!(calls.len() <= 18, "{calls:?}");
    assert_counts(&f.core);
    let b = f.core.board();
    // Every guess made a one-photo group, and the photos the cap left are Not grouped.
    assert_eq!(r.new_groups as usize, calls.len());
    assert!(
        b.groups
            .iter()
            .all(|g| g.photos.len() == 1 && g.photos[0].unsure)
    );
    assert_eq!(b.not_grouped.len(), 26 - calls.len());
}

#[test]
fn light_profile_samples_one_photo_per_round() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    f.core.set_find_profile(Some(FindProfile::light()));
    let (r, calls) = find(&f.core);
    // One photo per round, and no queued guess.
    assert!(calls.len() as u32 <= r.rounds, "{r:?} {calls:?}");
    let b = f.core.board();
    assert_eq!(b.groups.len(), 2);
    assert!(group_with(&b, &m.fixed).is_some() && group_with(&b, &m.logos).is_some());
    assert_counts(&f.core);
}

#[test]
fn stop_keeps_what_was_found() {
    let full = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&full.core, dir.path());
    find(&full.core);
    let unstopped = group_sets(&full.core.board());

    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    let core = &f.core;
    let stopped = AtomicBool::new(false);
    let ev = |e: ProgressEvent| {
        if let ProgressEvent::Finding { groups, .. } = &e
            && !groups.is_empty()
            && !stopped.swap(true, Ordering::Relaxed)
        {
            core.cancel();
        }
    };
    let calls = Calls::default();
    let r = core.find_groups_with(&ev, &truth_guess(&calls)).unwrap();
    assert!(r.stopped, "{r:?}");
    assert_counts(core);
    let b = core.board();
    assert!(!b.finding && b.still_looking.is_empty());
    assert_eq!(b.groups.len(), 1, "{:?}", group_sets(&b));
    // Its frame photo (the first photo guessed) is in it.
    let frame = calls.lock().unwrap()[0];
    assert_eq!(group_of(&b, frame), Some(b.groups[0].number));
    let grouped = b.groups[0].photos.len();
    assert_eq!(b.not_grouped.len(), core.photos().len() - grouped);

    let r = core
        .find_groups_with(&noop, &truth_guess(&Calls::default()))
        .unwrap();
    assert!(!r.stopped);
    assert_counts(core);
    assert_eq!(group_sets(&core.board()), unstopped);
}

#[test]
fn stop_during_a_first_guess_leaves_no_half_group() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    let core = &f.core;
    let calls = Calls::default();
    let truth = truth_guess(&calls);
    let guess = |id: u32, photo: &LoadedPhoto, layers: &SetLayers| {
        core.cancel();
        truth(id, photo, layers)
    };
    let r = core.find_groups_with(&noop, &guess).unwrap();
    assert!(r.stopped);
    assert_eq!(calls.lock().unwrap().len(), 1);
    let b = core.board();
    assert!(b.groups.iter().all(|g| !g.photos.is_empty()), "{b:?}");
    assert!(
        b.groups.is_empty(),
        "no group before its drawing's guess is done"
    );
    assert_counts(core);
    // The photos stay new: the next finding sorts them all.
    let r = core
        .find_groups_with(&noop, &truth_guess(&Calls::default()))
        .unwrap();
    assert!(!r.stopped);
    assert_eq!(core.board().groups.len(), 2);
}

#[test]
fn progress_never_goes_back() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    let rec = Recorder::default();
    let calls = Calls::default();
    let r = f
        .core
        .find_groups_with(&|e| rec.push(e), &truth_guess(&calls))
        .unwrap();
    let finding: Vec<(f32, Vec<puw_app::GroupCount>, u32, u64)> = rec
        .events()
        .into_iter()
        .filter_map(|e| match e {
            ProgressEvent::Finding {
                fraction,
                groups,
                left,
                revision,
            } => Some((fraction, groups, left, revision)),
            _ => None,
        })
        .collect();
    assert_eq!(finding.first().unwrap().0, 0.0);
    assert_eq!(finding.last().unwrap().0, 1.0);
    assert!(
        finding.windows(2).all(|p| p[0].0 <= p[1].0),
        "{:?}",
        finding.iter().map(|e| e.0).collect::<Vec<_>>()
    );
    assert!(finding.windows(2).all(|p| p[0].3 <= p[1].3));
    let b = f.core.board();
    let joined: usize = b.groups.iter().map(|g| g.photos.len()).sum();
    assert!(
        finding.len() >= r.new_groups as usize + joined,
        "{} events",
        finding.len()
    );
    // The first event with a group comes when the group is made, before its matching.
    let first = finding.iter().find(|e| !e.1.is_empty()).unwrap();
    assert_eq!(first.1.len(), 1);
    assert_eq!(first.1[0].photos, 1);
    // The last one is the board at the end.
    let (_, groups, left, revision) = finding.last().unwrap();
    assert_eq!(*revision, b.revision);
    assert_eq!(*left, 0);
    let want: Vec<(u32, u32)> = b
        .groups
        .iter()
        .map(|g| (g.number, g.photos.len() as u32))
        .collect();
    let got: Vec<(u32, u32)> = groups.iter().map(|g| (g.number, g.photos)).collect();
    assert_eq!(got, want);
}

#[test]
fn new_photos_join_existing_groups() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..8).map(|k| format!("{k:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixed = add_synth(&f.core, "fixed", &refs[..4]);
    let logos = logo_photos(dir.path(), 4);
    let paths: Vec<PathBuf> = logos.iter().map(|l| l.0.clone()).collect();
    let mut logo_ids: Vec<u32> = f
        .core
        .add_paths(&paths[..2])
        .unwrap()
        .added
        .iter()
        .map(|p| p.id)
        .collect();
    find(&f.core);
    let b = f.core.board();
    let gf = group_with(&b, &fixed).expect("the fixed group");
    assert!(group_with(&b, &logo_ids).is_some(), "{:?}", group_sets(&b));
    f.core
        .set_spot(gf, fixed[1], Spot::shift(3.0, -2.0))
        .unwrap();
    let spot = board_photo(&f.core.board(), fixed[1]).unwrap().spot;

    let more = add_synth(&f.core, "fixed", &refs[4..]);
    let more_logos: Vec<u32> = f
        .core
        .add_paths(&paths[2..])
        .unwrap()
        .added
        .iter()
        .map(|p| p.id)
        .collect();
    let (r, calls) = find(&f.core);
    assert!(calls.is_empty(), "guessed again: {calls:?}");
    assert_eq!((r.rounds, r.new_groups), (0, 0));
    fixed.extend(more);
    logo_ids.extend(more_logos);
    let b = f.core.board();
    assert_eq!(group_with(&b, &fixed), Some(gf), "{:?}", group_sets(&b));
    assert!(group_with(&b, &logo_ids).is_some(), "{:?}", group_sets(&b));
    assert_eq!(board_photo(&b, fixed[1]).unwrap().spot, spot);
    assert_counts(&f.core);
}

/// `img` with [`ring_logo`] blended in white at alpha 0.3 with its top-left corner at `at`; the
/// ring's pixels are set in `truth`.
fn blend_ring(img: &mut RgbImage, truth: &mut GrayImage, at: (u32, u32)) {
    for (lx, ly, p) in ring_logo().enumerate_pixels() {
        if p.0[0] == 0 {
            continue;
        }
        for c in &mut img.get_pixel_mut(at.0 + lx, at.1 + ly).0 {
            *c = (*c as f32 * 0.7 + 255.0 * 0.3).round() as u8;
        }
        truth.put_pixel(at.0 + lx, at.1 + ly, Luma([255]));
    }
}

/// Adds two photos to `core` (written into `dir`): `fixed/00` with the ring blended at (60, 60),
/// whose truth is the text and the ring, and `fixed/01` with the ring at (880, 560), so the
/// drawing's pieces do not match there together. Returns their ids.
fn pieces_apart_pair(core: &AppCore, dir: &Path) -> Vec<u32> {
    let (marked, mask) = (dir.join("marked"), dir.join("mask"));
    std::fs::create_dir_all(&marked).unwrap();
    std::fs::create_dir_all(&mask).unwrap();
    let open = |n: &str| {
        image::open(synth("fixed").join("marked").join(format!("{n}.png")))
            .unwrap()
            .to_rgb8()
    };
    let mut frame = open("00");
    let mut drawing = synth_truth("fixed", "00");
    blend_ring(&mut frame, &mut drawing, (60, 60));
    frame.save(marked.join("a.png")).unwrap();
    drawing.save(mask.join("a.png")).unwrap();
    let mut other = open("01");
    let mut none = GrayImage::new(other.width(), other.height());
    blend_ring(&mut other, &mut none, (880, 560));
    other.save(marked.join("b.png")).unwrap();
    core.add_paths(&[marked.join("a.png"), marked.join("b.png")])
        .unwrap()
        .added
        .iter()
        .map(|p| p.id)
        .collect()
}

#[test]
fn pieces_apart_join_unsure() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let ids = pieces_apart_pair(&f.core, dir.path());
    find(&f.core);
    assert_counts(&f.core);
    let b = f.core.board();
    let g = group_of(&b, ids[0]).expect("a group from the drawing");
    assert_eq!(group_of(&b, ids[1]), Some(g), "{b:?}");
    let p = board_photo(&b, ids[1]).unwrap();
    assert!(p.unsure && !p.likely, "{p:?}");
    assert!(near(&p.spot, &Spot::IDENTITY, 3.0), "{:?}", p.spot);
    assert!((p.spot.a - 1.0).abs() < 0.01 && (p.spot.e - 1.0).abs() < 0.01);
}

#[test]
fn unconfirmed_frame_is_unsure() {
    // A drawing whose only join is a "?": nothing confirmed it, so its frame photo is a "?" too.
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let ids = pieces_apart_pair(&f.core, dir.path());
    find(&f.core);
    let b = f.core.board();
    let g = group_of(&b, ids[0]).unwrap();
    assert_eq!(photos_of(&b, g), sorted(ids.clone()));
    let frame = board_photo(&b, ids[0]).unwrap();
    assert!(frame.unsure && !frame.likely, "{frame:?}");
    assert!(near(&frame.spot, &Spot::IDENTITY, 1e-6));
    assert_eq!(b.unsure, 2);
    // Settled like any "?", and finding leaves it so.
    f.core.show_photo(ids[0]).unwrap();
    assert!(!board_photo(&f.core.board(), ids[0]).unwrap().unsure);
    assert_eq!(f.core.board().unsure, 1);
    assert_counts(&f.core);

    // A drawing that other photos joined as Found: its frame photo has no "?".
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let (_, calls) = find(&f.core);
    let b = f.core.board();
    let frame = calls[0];
    assert!(m.fixed.contains(&frame));
    let p = board_photo(&b, frame).unwrap();
    assert!(!p.unsure && !p.likely, "{p:?}");
}

#[test]
fn look_for_more_takes_from_not_grouped() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let (_, calls) = find(&f.core);
    let b = f.core.board();
    let gl = group_with(&b, &m.logos).unwrap();
    // Two logo photos that are not the group's frame photo.
    let out: Vec<u32> = m
        .logos
        .iter()
        .copied()
        .filter(|id| !calls.contains(id))
        .take(2)
        .collect();
    assert_eq!(out.len(), 2);
    f.core.move_photos(&out, MoveTo::NotGrouped).unwrap();
    let rec = Recorder::default();
    let n = f.core.look_for_more(gl, &|e| rec.push(e)).unwrap();
    assert_eq!(n, 2);
    assert_counts(&f.core);
    let matching = common::matching(&rec.events());
    assert_eq!(matching.first(), Some(&(0, 4)), "{matching:?}");
    assert_eq!(matching.last(), Some(&(4, 4)), "{matching:?}");
    let b = f.core.board();
    let long = 1024.0;
    for &id in &out {
        assert_eq!(group_of(&b, id), Some(gl));
        let p = board_photo(&b, id).unwrap();
        // Same size as the frame photo: the shared spot is the frame photo's (identity).
        let at_shared = p.spot.close_to(&Spot::IDENTITY, (1024, 683), 0.01 * long);
        if p.likely {
            assert!(at_shared, "{p:?}");
        }
        if p.unsure {
            assert!(!at_shared, "{p:?}");
        }
    }
    assert!(f.core.undo_move().unwrap());
    let b = f.core.board();
    for &id in &out {
        assert!(b.not_grouped.contains(&id), "{id} back in Not grouped");
    }
    assert_counts(&f.core);
}

#[test]
fn look_for_more_never_moves_placed_photos() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let (_, calls) = find(&f.core);
    let b = f.core.board();
    let gf = group_with(&b, &m.fixed).unwrap();
    let gl = group_with(&b, &m.logos).unwrap();
    let out: Vec<u32> = m
        .logos
        .iter()
        .copied()
        .filter(|id| !calls.contains(id))
        .take(2)
        .collect();
    f.core.move_photos(&out, MoveTo::NotGrouped).unwrap();
    let core = &f.core;
    let moved = AtomicBool::new(false);
    let ev = |e: ProgressEvent| {
        if let ProgressEvent::Matching { .. } = e
            && !moved.swap(true, Ordering::Relaxed)
        {
            core.move_photos(&out[..1], MoveTo::Group(gf)).unwrap();
        }
    };
    let n = core.look_for_more(gl, &ev).unwrap();
    assert_eq!(n, 1);
    let b = core.board();
    assert_eq!(group_of(&b, out[0]), Some(gf));
    assert_eq!(group_of(&b, out[1]), Some(gl));
    assert_counts(core);
}

/// The person moves a photo "Look for this watermark" just joined while it still runs: Undo first
/// takes back the other photos it joined, then the person's move.
#[test]
fn look_for_more_undo_leaves_a_photo_the_person_moved() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let (_, calls) = find(&f.core);
    let b = f.core.board();
    let gf = group_with(&b, &m.fixed).unwrap();
    let gl = group_with(&b, &m.logos).unwrap();
    let out: Vec<u32> = m
        .logos
        .iter()
        .copied()
        .filter(|id| !calls.contains(id))
        .take(2)
        .collect();
    f.core.move_photos(&out, MoveTo::NotGrouped).unwrap();
    let core = &f.core;
    let moved = AtomicBool::new(false);
    let ev = |e: ProgressEvent| {
        if let ProgressEvent::Matching { .. } = e
            && group_of(&core.board(), out[0]) == Some(gl)
            && !moved.swap(true, Ordering::Relaxed)
        {
            core.move_photos(&out[..1], MoveTo::Group(gf)).unwrap();
        }
    };
    assert_eq!(core.look_for_more(gl, &ev).unwrap(), 2);
    assert!(moved.load(Ordering::Relaxed));
    let b = core.board();
    assert_eq!(
        (group_of(&b, out[0]), group_of(&b, out[1])),
        (Some(gf), Some(gl))
    );
    assert!(core.undo_move().unwrap());
    let b = core.board();
    assert_eq!(group_of(&b, out[0]), Some(gf), "the person's move stays");
    assert!(b.not_grouped.contains(&out[1]));
    assert!(core.undo_move().unwrap());
    assert_eq!(group_of(&core.board(), out[0]), Some(gl));
    assert_counts(core);
}

/// "Move drawing on all photos" carries into the group's learned drawing: photos found later
/// (by "Look for this watermark" or by a finding after Add more photos) get the moved spot.
#[test]
fn photos_found_later_land_at_the_moved_drawing() {
    let f = fixture(None);
    let names: Vec<String> = (0..5).map(|k| format!("{k:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let ids = add_synth(&f.core, "fixed", &refs[..2]);
    let n = f
        .core
        .move_photos(&ids[..1], MoveTo::NewGroup)
        .unwrap()
        .unwrap();
    let truth = synth_truth("fixed", "00");
    f.core
        .put_shape(n, truth.width(), truth.height(), truth.as_raw().clone())
        .unwrap();
    // Learned on the frame photo, with photo 01 found at the watermark (the identity).
    assert_eq!(f.core.look_for_more(n, &noop).unwrap(), 1);
    assert!(near(
        &board_photo(&f.core.board(), ids[1]).unwrap().spot,
        &Spot::IDENTITY,
        1.5
    ));
    // The fixed photos are below the edit size: edit pixels are native pixels.
    let moved = Spot::shift(30.0, -12.0);
    f.core.move_all(n, moved).unwrap();
    let later = add_synth(&f.core, "fixed", &refs[2..4]);
    assert_eq!(f.core.look_for_more(n, &noop).unwrap(), 2);
    let b = f.core.board();
    for &id in &later {
        let p = board_photo(&b, id).unwrap();
        assert!(near(&p.spot, &moved, 1.5), "photo {id}: {:?}", p.spot);
        assert!(!p.unsure, "{p:?}");
    }
    // Added later and sorted by a finding: the same.
    f.core.move_photos(&later, MoveTo::NotGrouped).unwrap();
    let more = add_synth(&f.core, "fixed", &refs[4..]);
    let (_, guessed) = find(&f.core);
    assert!(guessed.is_empty(), "{guessed:?}");
    let p = board_photo(&f.core.board(), more[0]).unwrap();
    assert_eq!(group_of(&f.core.board(), more[0]), Some(n));
    assert!(near(&p.spot, &moved, 1.5), "{:?}", p.spot);
    // Undo of the move takes it back for later photos too.
    f.core.move_photos(&more, MoveTo::NotGrouped).unwrap();
    for _ in 0..4 {
        assert!(f.core.undo_move().unwrap());
    }
    assert!(near(
        &board_photo(&f.core.board(), ids[0]).unwrap().spot,
        &Spot::IDENTITY,
        1e-3
    ));
    f.core.move_photos(&more, MoveTo::NotGrouped).unwrap();
    assert!(f.core.look_for_more(n, &noop).unwrap() >= 1);
    let p = board_photo(&f.core.board(), more[0]).unwrap();
    assert!(near(&p.spot, &Spot::IDENTITY, 1.5), "{:?}", p.spot);
    assert_counts(&f.core);
}

/// A frame photo settled by a finding keeps no "?" through a later finding, also when the
/// photos that confirmed it were dragged out.
#[test]
fn a_later_finding_never_puts_a_frame_question_back() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..4).map(|k| format!("{k:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    add_synth(&f.core, "fixed", &refs);
    let (_, calls) = find(&f.core);
    let frame = calls[0];
    let b = f.core.board();
    let g = group_of(&b, frame).unwrap();
    assert!(!board_photo(&b, frame).unwrap().unsure);
    let others: Vec<u32> = photos_of(&b, g)
        .into_iter()
        .filter(|&id| id != frame)
        .collect();
    assert_eq!(others.len(), 3);
    f.core.move_photos(&others, MoveTo::NotGrouped).unwrap();
    // Add more photos (another watermark), then Find.
    let paths: Vec<PathBuf> = logo_photos(dir.path(), 2)
        .into_iter()
        .map(|l| l.0)
        .collect();
    f.core.add_paths(&paths).unwrap();
    find(&f.core);
    let b = f.core.board();
    assert_eq!(group_of(&b, frame), Some(g));
    let p = board_photo(&b, frame).unwrap();
    assert!(!p.unsure, "{p:?}");
    assert_counts(&f.core);
}

/// A first guess that fails on one photo skips that photo; the finding goes on and ends.
#[test]
fn a_failed_guess_skips_its_photo() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let calls = Calls::default();
    let truth = truth_guess(&calls);
    let bad = std::sync::Mutex::new(None);
    let guess = |id: u32, photo: &LoadedPhoto, layers: &SetLayers| {
        let mut bad = bad.lock().unwrap();
        if bad.is_none() || *bad == Some(id) {
            *bad = Some(id);
            return Err(puw_core::Error::Model("the segmenter failed".into()));
        }
        drop(bad);
        truth(id, photo, layers)
    };
    let r = f.core.find_groups_with(&noop, &guess).unwrap();
    assert!(!r.stopped, "{r:?}");
    let bad = bad.into_inner().unwrap().unwrap();
    let b = f.core.board();
    assert!(group_with(&b, &m.logos).is_some(), "{:?}", group_sets(&b));
    // The photo is not damaged: it was still matched (the fixed group takes it).
    assert!(f.core.photos().iter().all(|p| p.problem.is_none()));
    assert!(group_with(&b, &m.fixed).is_some(), "{:?}", group_sets(&b));
    assert!(m.fixed.contains(&bad) || m.logos.contains(&bad) || m.plain.contains(&bad));
    // It is not guessed again on the next Find.
    let (_, again) = find(&f.core);
    assert!(!again.contains(&bad), "{again:?}");
    assert_counts(&f.core);
}

/// First guesses that all fail say the models are broken: the finding fails with their error.
#[test]
fn guesses_that_all_fail_end_the_finding() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    let calls = Calls::default();
    let broken = |id: u32, _: &LoadedPhoto, _: &SetLayers| -> puw_core::Result<Guess> {
        calls.lock().unwrap().push(id);
        Err(puw_core::Error::Model("the segmenter failed".into()))
    };
    let e = f.core.find_groups_with(&noop, &broken).unwrap_err();
    assert!(
        matches!(e, puw_app::AppError::Core(puw_core::Error::Model(_))),
        "{e:?}"
    );
    assert_eq!(calls.lock().unwrap().len(), 3);
    let b = f.core.board();
    assert!(b.groups.is_empty() && !b.finding);
    assert_counts(&f.core);
}

#[test]
fn look_for_more_needs_a_drawing() {
    let f = fixture(None);
    let ids = add_synth(&f.core, "fixed", &["00", "01"]);
    let n = f
        .core
        .move_photos(&ids[..1], MoveTo::NewGroup)
        .unwrap()
        .unwrap();
    assert!(matches!(
        f.core.look_for_more(n, &noop),
        Err(puw_app::AppError::NothingToRemove)
    ));
    f.core
        .put_shape(n, 1536, 1024, rect_area(1536, 1024, 600, 400, 800, 460))
        .unwrap();
    assert!(f.core.look_for_more(n, &noop).is_ok());
}

#[test]
fn unsure_spots_keep_turn_zero() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    find(&f.core);
    for g in &f.core.board().groups {
        for p in &g.photos {
            assert!(p.spot.b == 0.0 && p.spot.d == 0.0, "{p:?}");
        }
    }

    // A frame photo the person turned before the drawing was learned: joins carry that turn
    // and no turn of their own.
    let f = fixture(None);
    let names: Vec<String> = (0..8).map(|k| format!("{k:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let ids = add_synth(&f.core, "fixed", &refs[..1]);
    let n = f.core.move_photos(&ids, MoveTo::NewGroup).unwrap().unwrap();
    let truth = synth_truth("fixed", "00");
    f.core
        .put_shape(n, truth.width(), truth.height(), truth.as_raw().clone())
        .unwrap();
    let turn = Spot::turn_about(0.02, 768.0, 512.0);
    f.core.set_spot(n, ids[0], turn).unwrap();
    let more = add_synth(&f.core, "fixed", &refs[1..]);
    let (_, calls) = find(&f.core);
    assert!(calls.is_empty(), "{calls:?}");
    let b = f.core.board();
    let mut joined = 0;
    for &id in &more {
        let Some(p) = board_photo(&b, id) else {
            continue;
        };
        joined += 1;
        // The spot is `turn` then a match transform (scale and shift only).
        let (sx, sy) = (p.spot.a / turn.a, p.spot.e / turn.e);
        assert!((p.spot.b - sx * turn.b).abs() < 1e-4, "{p:?}");
        assert!((p.spot.d - sy * turn.d).abs() < 1e-4, "{p:?}");
        assert!(p.spot.b != 0.0, "the turn is carried: {p:?}");
    }
    assert!(joined >= 5, "{:?}", group_sets(&b));
}

#[test]
fn evicted_photos_are_still_matched() {
    let full = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&full.core, dir.path());
    find(&full.core);
    let want = group_sets(&full.core.board());

    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    // Room for two prepared photos of 1536 x 1024.
    f.core.set_match_cache_budget(2 * 1536 * 1024 * 2);
    find(&f.core);
    assert_eq!(group_sets(&f.core.board()), want);
    assert!(f.core.photos_prepared() > f.core.photos().len());
    assert_counts(&f.core);
}

/// A plain photo (no watermark) that is Found or a yellow check in a group with another photo
/// Found or a yellow check: it would be cleaned by default as one of a set.
fn plain_sure_beside_others(b: &BoardState, plain: &[u32]) -> Option<u32> {
    b.groups.iter().find_map(|g| {
        let sure: Vec<u32> = g
            .photos
            .iter()
            .filter(|p| !p.unsure)
            .map(|p| p.id)
            .collect();
        plain
            .iter()
            .copied()
            .find(|id| sure.contains(id) && sure.len() > 1)
    })
}

#[test]
fn real_guesses_find_the_fixed_group() {
    let Some(f) = model_fixture() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let t = Instant::now();
    let r = f.core.find_groups(&noop).unwrap();
    eprintln!(
        "find_groups on the mixed set: {:.1} s, {r:?}",
        t.elapsed().as_secs_f64()
    );
    assert_counts(&f.core);
    let b = f.core.board();
    let g = m
        .fixed
        .iter()
        .find_map(|&id| group_of(&b, id))
        .expect("a fixed photo in a group");
    let members = photos_of(&b, g);
    assert!(
        m.fixed.iter().all(|id| members.contains(id)),
        "{:?}",
        group_sets(&b)
    );
    assert!(m.plain.iter().all(|id| !members.contains(id)));
    // No plain photo is sorted in surely beside a photo found surely: a plain photo in a
    // group is a "?", or the frame of a drawing made from its own guess that every other
    // photo joined with a "?".
    assert_eq!(plain_sure_beside_others(&b, &m.plain), None, "{b:?}");
    // A plain photo in a group, the frame of a drawing made from its own guess included, has
    // a "?": nothing it holds is found surely elsewhere.
    for &id in &m.plain {
        if let Some(p) = board_photo(&b, id) {
            assert!(p.unsure, "plain photo {id}: {p:?}");
        }
    }
}

/// Per profile: the share of watermarked photos in the right group (the group holding most of
/// their watermark's photos) and of plain photos in no group, with the finder's models on the
/// mixed set plus `random`. `PUW_MODELS_DIR=$PWD/models cargo test -p puw-app --release --test
/// find profile_recall -- --ignored --nocapture`.
#[test]
#[ignore = "measurement, needs models"]
fn profile_recall_on_the_mixed_set() {
    for (label, profile) in [
        ("full", FindProfile::full()),
        ("light", FindProfile::light()),
    ] {
        let Some(f) = model_fixture() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let m = mixed_set(&f.core, dir.path());
        let names: Vec<String> = (0..12).map(|k| format!("{k:02}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let random = add_synth(&f.core, "random", &refs);
        f.core.set_find_profile(Some(profile));
        let t = Instant::now();
        let r = f.core.find_groups(&noop).unwrap();
        let secs = t.elapsed().as_secs_f64();
        assert_counts(&f.core);
        let b = f.core.board();
        // The fixed and random photos carry the same text.
        let mut text = m.fixed.clone();
        text.extend(&random);
        let right = |ids: &[u32]| {
            let mut counts: std::collections::HashMap<u32, usize> = Default::default();
            for &id in ids {
                if let Some(g) = group_of(&b, id) {
                    *counts.entry(g).or_default() += 1;
                }
            }
            counts.values().copied().max().unwrap_or(0)
        };
        // Pinned for the full profile. With the light one a plain photo joins the text group
        // as Found: it is cut from the same source scene as that group's frame photo (the
        // synthetic sets share 8 scenes), so only printed.
        let plain_sure = plain_sure_beside_others(&b, &m.plain);
        eprintln!("{label}: plain photo sure beside others: {plain_sure:?}");
        let plain_marks: Vec<(u32, bool)> = m
            .plain
            .iter()
            .filter_map(|&id| board_photo(&b, id).map(|p| (id, p.unsure)))
            .collect();
        eprintln!("{label}: plain photos in a group (id, \"?\"): {plain_marks:?}");
        if label == "full" {
            assert_eq!(plain_sure, None, "{b:?}");
            assert!(plain_marks.iter().all(|p| p.1), "{plain_marks:?}");
        }
        let (t_in, l_in) = (right(&text), right(&m.logos));
        let plain_out = m
            .plain
            .iter()
            .filter(|&&id| group_of(&b, id).is_none())
            .count();
        for &id in &m.plain {
            let Some(g) = group_of(&b, id) else {
                continue;
            };
            let group = b.groups.iter().find(|x| x.number == g).unwrap();
            let p = board_photo(&b, id).unwrap();
            let others: Vec<u32> = group
                .photos
                .iter()
                .map(|q| q.id)
                .filter(|&q| q != id)
                .collect();
            eprintln!(
                "{label}: plain {id} in group {g} of {} (with {others:?}), unsure {} likely {}, spot {:?}",
                group.photos.len(),
                p.unsure,
                p.likely,
                p.spot
            );
        }
        eprintln!(
            "{label}: {:.1} s, {r:?}; text {t_in} of {}, logo {l_in} of {}, watermarked in the right group {:.2}, plain in no group {plain_out} of {} ({:.2}); groups {:?}",
            secs,
            text.len(),
            m.logos.len(),
            (t_in + l_in) as f64 / (text.len() + m.logos.len()) as f64,
            m.plain.len(),
            plain_out as f64 / m.plain.len() as f64,
            group_sets(&b).iter().map(|g| g.1.len()).collect::<Vec<_>>()
        );
    }
}

#[test]
fn look_for_more_learns_a_painted_shape() {
    // A group made by hand with a painted shape learns its drawing when asked.
    let f = fixture(None);
    let ids = add_synth(&f.core, "fixed", &["00", "01", "02", "03"]);
    let n = f
        .core
        .move_photos(&ids[..1], MoveTo::NewGroup)
        .unwrap()
        .unwrap();
    let truth = synth_truth("fixed", "00");
    f.core
        .put_shape(n, truth.width(), truth.height(), truth.as_raw().clone())
        .unwrap();
    let joined = f.core.look_for_more(n, &noop).unwrap();
    assert_eq!(joined, 3, "{:?}", group_sets(&f.core.board()));
    assert_eq!(photos_of(&f.core.board(), n), sorted(ids.clone()));
    // Undo takes back the three joins only; the hand-made group stays.
    assert!(f.core.undo_move().unwrap());
    assert_eq!(photos_of(&f.core.board(), n), vec![ids[0]]);
    assert_counts(&f.core);
}
