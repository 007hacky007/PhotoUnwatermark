//! The session: photos, the finding with the finder's models, saved watermarks, drafts, the
//! pictures and the jobs that exclude one another. (The board's own rules are in `board.rs`
//! and `find.rs`, cleaning in `remove.rs`.)
//!
//! Tests that need models read them from `PUW_MODELS_DIR` and return early with a message when
//! it is not set. They run the models as the app ships them (Core ML on Macs, the processor
//! elsewhere) and share one compiled-model cache, so Core ML compiles each model once, not once
//! per test.

mod common;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use common::{
    Calls, Recorder, add_synth, assert_counts, assert_one_group_at_set_position, fixture,
    group_sets, model_fixture, noop, rect_area, truth_guess,
};
use image::{GrayImage, Rgb, RgbImage};
use puw_app::images::jpeg;
use puw_app::photos::Problem;
use puw_app::{
    AppCore, AppError, DataDirs, LoadPurpose, MoveTo, ProgressEvent, Settings, user_message,
};
use puw_core::{
    FindProfile, Guess, Library, LoadedPhoto, ModelKind, SavedWatermark, SetLayers, build_template,
    find, guess_photo, load, mask, pick_representative, representative_sample,
};

fn fixed() -> PathBuf {
    common::synth_dir().join("fixed")
}

/// Adds the 8 marked photos of the synthetic `fixed` set; their ids are 0..8 in name order.
fn add_fixed(core: &AppCore) {
    let added = core.add_paths(&[fixed().join("marked")]).unwrap();
    assert_eq!(added.added.len(), 8, "{:?}", added.skipped);
}

fn ground_truth(name: &str) -> GrayImage {
    image::open(fixed().join("mask").join(name))
        .unwrap()
        .to_luma8()
}

/// Share of the ground-truth pixels that `area` (same size, row-major) covers.
fn covered(truth: &GrayImage, area: &[u8]) -> f64 {
    assert_eq!(truth.as_raw().len(), area.len());
    let (mut all, mut hit) = (0u64, 0u64);
    for (t, a) in truth.as_raw().iter().zip(area) {
        if *t != 0 {
            all += 1;
            hit += (*a != 0) as u64;
        }
    }
    assert!(all > 0);
    hit as f64 / all as f64
}

fn load_fractions(events: &[ProgressEvent]) -> Vec<(f32, LoadPurpose)> {
    events
        .iter()
        .filter_map(|e| match e {
            ProgressEvent::LoadingModels { fraction, which } => Some((*fraction, *which)),
            _ => None,
        })
        .collect()
}

/// The finder's own guess on every photo: the models are loaded and the guess is made as the
/// finding makes it (the full profile), then `shape` may change it (it gets the photo's path).
/// Counts the guesses in `calls`.
fn finder_guess<'a>(
    core: &'a AppCore,
    calls: &'a Calls,
    shape: impl Fn(&Path, GrayImage) -> GrayImage + Sync + 'a,
) -> impl Fn(u32, &LoadedPhoto, &SetLayers) -> puw_core::Result<Guess> + Sync + 'a {
    core.ensure_models(
        &[ModelKind::Segmenter, ModelKind::Face],
        LoadPurpose::Finder,
        &noop,
    )
    .unwrap();
    let engine = core.engine().unwrap();
    let opts = FindProfile::full().guess;
    move |id, photo, layers| {
        calls.lock().unwrap().push(id);
        let g = guess_photo(&engine, photo, layers, &opts)?;
        Ok(Guess {
            mask: shape(&photo.path, g.mask),
            confidence: g.confidence,
        })
    }
}

/// What the finder guesses on the representative photo of `paths`: the photo (an index) and its
/// guess, at the photo's size.
fn representative_guess(core: &AppCore, paths: &[PathBuf]) -> (usize, GrayImage) {
    core.ensure_models(
        &[ModelKind::Segmenter, ModelKind::Face],
        LoadPurpose::Finder,
        &noop,
    )
    .unwrap();
    let engine = core.engine().unwrap();
    let layers = puw_core::build_set_layers(paths, &puw_core::Progress::none()).unwrap();
    let opts = FindProfile::full().guess;
    let picks = representative_sample(paths.len());
    let guesses: Vec<Guess> = picks
        .iter()
        .map(|&i| guess_photo(&engine, &load(&paths[i]).unwrap(), &layers, &opts).unwrap())
        .collect();
    let at = pick_representative(&guesses);
    (picks[at], guesses.into_iter().nth(at).unwrap().mask)
}

#[test]
fn core_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<AppCore>();
}

#[test]
fn nothing_loads_at_start() {
    let Some(f) = model_fixture() else { return };
    add_fixed(&f.core);
    let r = f.core.engine().unwrap().report();
    assert!(
        r.segmenter.is_none() && r.lama.is_none() && r.face.is_none(),
        "{r:?}"
    );
}

/// The finder's first guesses make one group of the fixed set with every photo in it, and once
/// that group's watermark is saved, a new set of the same photos is grouped with the saved one
/// (no guess is needed), quickly.
#[test]
fn first_guess_groups_fixed_set_and_the_saved_one_is_used() {
    let Some(f) = model_fixture() else { return };
    add_fixed(&f.core);
    let r = f.core.find_groups(&noop).unwrap();
    eprintln!("first guess as the group: {r:?}");
    assert_counts(&f.core);
    let b = f.core.board();
    assert_eq!(
        group_sets(&b),
        vec![(1, (0..8).collect::<Vec<u32>>())],
        "{b:?}"
    );
    assert!(b.groups[0].photos.iter().all(|p| !p.unsure), "{b:?}");

    let id = f.core.save_group(1, "From the guess").unwrap();
    f.core.clear_photos().unwrap();
    add_fixed(&f.core);
    let start = Instant::now();
    f.core.find_groups(&noop).unwrap();
    let secs = start.elapsed().as_secs_f32();
    eprintln!("finding with the saved watermark in {secs:.1} s");
    assert_counts(&f.core);
    let b = f.core.board();
    assert_eq!(b.groups.len(), 1, "{b:?}");
    assert_eq!(b.groups[0].saved_name.as_deref(), Some("From the guess"));
    assert_eq!(b.groups[0].photos.len(), 8, "{b:?}");
    assert!(
        Library::open(&f.dirs.watermarks)
            .unwrap()
            .list()
            .unwrap()
            .iter()
            .any(|w| w.id == id)
    );
    assert!(secs < 30.0, "{secs:.1} s");
}

/// The fixed set with its watermark blended at `alpha` (the stored photos have 0.25), written
/// as PNGs into `dir`.
fn faint_fixed(alpha: f32, dir: &Path) -> Vec<PathBuf> {
    (0..8)
        .map(|i| {
            let clean = image::open(fixed().join("clean").join(format!("0{i}.png")))
                .unwrap()
                .to_rgb8();
            let mut img = image::open(fixed().join("marked").join(format!("0{i}.png")))
                .unwrap()
                .to_rgb8();
            for (m, c) in img.pixels_mut().zip(clean.pixels()) {
                for ch in 0..3 {
                    let d = m.0[ch] as f32 - c.0[ch] as f32;
                    m.0[ch] = (c.0[ch] as f32 + d * alpha / 0.25).round() as u8;
                }
            }
            let path = dir.join(format!("faint-0{i}.png"));
            img.save(&path).unwrap();
            path
        })
        .collect()
}

/// The finder's own guess, grown much further (60 px around it: about five times the
/// watermark's area, as a generous hand drawing or the grown guess on a real set), as every
/// photo's first guess on a fainter copy of the fixed set. The search alone misses most photos
/// with it, and most of the drawing lies off the set's batch layer (so the drawing does not
/// follow the layer). Yet the finding puts every photo in one group at the same place through
/// the set's position, Found or a yellow check, none astray.
#[test]
fn grown_first_guess_still_matches_fixed_set() {
    let Some(f) = model_fixture() else { return };
    let dir = tempfile::tempdir().unwrap();
    let paths = faint_fixed(0.14, dir.path());
    f.core.add_paths(&paths).unwrap();

    // The premise, on the photo the finder would draw the group on.
    let (rep, guess) = representative_guess(&f.core, &paths);
    let drawing = mask::dilate(&guess, 60);
    let (w, h) = drawing.dimensions();
    let img = |i: usize| image::open(&paths[i]).unwrap().to_rgb8();
    let t = build_template(&img(rep), &drawing);
    let missed = (0..paths.len())
        .filter(|&i| i != rep && find(&t, &img(i)).status != puw_core::MatchStatus::Found)
        .count();
    let layers = puw_core::build_set_layers(&paths, &puw_core::Progress::none()).unwrap();
    let near = mask::dilate(
        layers.get(w, h).expect("the set has a layer"),
        mask::grow_for(w, h, 0.004),
    );
    let (all, on) = drawing
        .as_raw()
        .iter()
        .zip(near.as_raw())
        .filter(|(d, _)| **d != 0)
        .fold((0u64, 0u64), |(a, o), (_, n)| (a + 1, o + (*n != 0) as u64));
    let on_layer = on as f64 / all as f64;
    eprintln!("search alone misses {missed} of 7; {on_layer:.2} of the drawing near the layer");
    assert!(
        missed >= 4,
        "premise: the search alone misses most photos ({missed})"
    );
    assert!(
        on_layer < 0.5,
        "premise: the drawing does not follow the layer ({on_layer:.2})"
    );

    let calls = Calls::default();
    let guess = finder_guess(&f.core, &calls, |_, m| mask::dilate(&m, 60));
    let r = f.core.find_groups_with(&noop, &guess).unwrap();
    eprintln!("grown guesses: {r:?}");
    assert_counts(&f.core);
    let ids: Vec<u32> = (0..8).collect();
    assert_one_group_at_set_position(&f.core.board(), &ids, w.max(h));
}

/// Photos of one shoot: the scene of fixed photo `scene` moved by each of `shifts` (pixels,
/// edges repeated), with the fixed set's watermark blended at `alpha` at the same place on all
/// of them. Some shots nearly line up, as in a burst, so most scene edges are shared by several
/// photos. Written as PNGs into `dir`.
fn one_shoot(scene: u32, shifts: &[(i64, i64)], alpha: f32, dir: &Path) -> Vec<PathBuf> {
    let clean0 = image::open(fixed().join("clean/00.png")).unwrap().to_rgb8();
    let marked0 = image::open(fixed().join("marked/00.png"))
        .unwrap()
        .to_rgb8();
    let mask = image::open(fixed().join("mask/00.png")).unwrap().to_luma8();
    let src = image::open(fixed().join(format!("clean/0{scene}.png")))
        .unwrap()
        .to_rgb8();
    let (w, h) = src.dimensions();
    shifts
        .iter()
        .enumerate()
        .map(|(i, &(sx, sy))| {
            let img = RgbImage::from_fn(w, h, |x, y| {
                let px = (x as i64 + sx).clamp(0, w as i64 - 1) as u32;
                let py = (y as i64 + sy).clamp(0, h as i64 - 1) as u32;
                let mut p = *src.get_pixel(px, py);
                if mask.get_pixel(x, y).0[0] != 0 {
                    // The mark's own colour, from photo 0 where it is blended at 0.25.
                    let (c, m) = (clean0.get_pixel(x, y), marked0.get_pixel(x, y));
                    for ch in 0..3 {
                        let mark = c.0[ch] as f32 + (m.0[ch] as f32 - c.0[ch] as f32) / 0.25;
                        let b = p.0[ch] as f32;
                        p.0[ch] = (b + alpha * (mark - b)).round().clamp(0.0, 255.0) as u8;
                    }
                }
                p
            });
            let path = dir.join(format!("shoot-{i}.png"));
            img.save(&path).unwrap();
            path
        })
        .collect()
}

/// Sets of one shoot with a faint watermark at the same place (the owner's case), 3 photos
/// (two shots lined up) and 6 (three lined up): the finder's first guess, as it is and with its
/// specks removed, groups every photo together at the same place, Found or a yellow check.
#[test]
fn photos_of_one_shoot_keep_the_set_position() {
    let Some(models) = common::models_dir() else {
        eprintln!("skipped: PUW_MODELS_DIR not set");
        return;
    };
    let shoots: [&[(i64, i64)]; 2] = [
        &[(0, 0), (1, 1), (24, -16)],
        &[(0, 0), (1, 1), (0, 1), (24, -16), (-18, 12), (30, 20)],
    ];
    for (shifts, cleaned) in shoots.iter().flat_map(|s| [(s, false), (s, true)]) {
        let dir = tempfile::tempdir().unwrap();
        let paths = one_shoot(3, shifts, 0.14, dir.path());
        let f = fixture(Some(models.clone()));
        f.core.add_paths(&paths).unwrap();
        let truth = ground_truth("00.png");
        let (_, guess) = representative_guess(&f.core, &paths);
        assert!(
            covered(&truth, guess.as_raw()) >= 0.8,
            "premise: the guess holds the watermark"
        );
        let (w, h) = guess.dimensions();
        let calls = Calls::default();
        let near = mask::dilate(&truth, 40);
        let shape = |_: &Path, g: GrayImage| {
            if !cleaned {
                return g;
            }
            // The part of the guess around the watermark, a little erased at its top.
            let mut d = GrayImage::new(w, h);
            for (x, y, p) in g.enumerate_pixels() {
                if p.0[0] != 0 && near.get_pixel(x, y).0[0] != 0 && y > 768 + 4 {
                    d.put_pixel(x, y, *p);
                }
            }
            d
        };
        let guess = finder_guess(&f.core, &calls, shape);
        let n = shifts.len();
        let r = f.core.find_groups_with(&noop, &guess).unwrap();
        eprintln!("{n} photos, cleaned {cleaned}: {r:?}");
        assert_counts(&f.core);
        let ids: Vec<u32> = (0..n as u32).collect();
        assert_one_group_at_set_position(&f.core.board(), &ids, w.max(h));
    }
}

/// Model files that are gone are missing app data (download again), not a photo problem.
#[test]
fn missing_models_are_missing_data() {
    let f = fixture(None);
    add_fixed(&f.core);
    let err = f.core.find_groups(&noop).unwrap_err();
    assert!(matches!(err, AppError::MissingModels(_)), "{err:?}");
    let u = puw_app::UserError::from(err);
    assert!(u.missing_data);
    assert!(!u.message.contains("photo"), "{}", u.message);
    // Nothing was grouped and the photos are still new.
    assert_counts(&f.core);
    assert!(!f.core.board().finding);

    // A file deleted after the engine was made is reported the same way.
    for a in puw_app::download::model_assets() {
        std::fs::write(f.dirs.models.join(a.name), b"x").unwrap();
    }
    f.core.engine().unwrap();
    std::fs::remove_file(f.dirs.models.join("segmenter.onnx")).unwrap();
    let err = f.core.find_groups(&noop).unwrap_err();
    assert!(matches!(err, AppError::MissingModels(_)), "{err:?}");
}

#[test]
fn find_reports_load_progress_monotonic() {
    let Some(f) = model_fixture() else { return };
    add_fixed(&f.core);
    let rec = Recorder::default();
    f.core.find_groups(&|e| rec.push(e)).unwrap();

    let loads = load_fractions(&rec.events());
    eprintln!("load fractions: {loads:?}");
    assert!(loads.len() >= 2, "{loads:?}");
    assert!(loads.iter().all(|(_, w)| *w == LoadPurpose::Finder));
    assert!(loads.windows(2).all(|p| p[0].0 <= p[1].0), "{loads:?}");
    assert!(loads.iter().all(|(x, _)| (0.0..=1.0).contains(x)));
    assert_eq!(loads.last().unwrap().0, 1.0);
    assert!(loads[..loads.len() - 1].iter().all(|(x, _)| *x <= 0.95));

    // The measured load times are kept for the next estimate, in memory and on disk.
    for s in [f.core.settings(), Settings::load(&f.dirs.settings)] {
        for kind in [ModelKind::Segmenter, ModelKind::Face] {
            assert!(s.load_seconds.get(&kind).is_some_and(|x| *x > 0.0), "{s:?}");
        }
        assert!(!s.load_seconds.contains_key(&ModelKind::Lama));
    }

    // Loaded models stay: finding again loads nothing.
    f.core.clear_board().unwrap();
    let rec = Recorder::default();
    f.core.find_groups(&|e| rec.push(e)).unwrap();
    assert!(load_fractions(&rec.events()).is_empty());
}

#[test]
fn second_job_is_busy() {
    let Some(f) = model_fixture() else { return };
    add_fixed(&f.core);
    let core = &f.core;
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    std::thread::scope(|s| {
        let first = s.spawn(|| {
            core.ensure_models(&[ModelKind::Segmenter], LoadPurpose::Finder, &|e| {
                let _ = tx.lock().unwrap().send(e);
            })
        });
        rx.recv_timeout(Duration::from_secs(60))
            .expect("the first job reports progress");
        assert!(matches!(core.find_groups(&noop), Err(AppError::Busy)));
        assert!(matches!(core.look_for_more(1, &noop), Err(AppError::Busy)));
        assert!(matches!(core.save_group(1, "x"), Err(AppError::Busy)));
        assert!(matches!(core.clean(&noop), Err(AppError::Busy)));
        assert!(matches!(core.clear_board(), Err(AppError::Busy)));
        assert!(matches!(
            core.ensure_models(&[ModelKind::Lama], LoadPurpose::Remover, &noop),
            Err(AppError::Busy)
        ));
        assert!(matches!(core.add_paths(&[]), Err(AppError::Busy)));
        assert!(matches!(core.remove_photo(0), Err(AppError::Busy)));
        assert!(matches!(core.clear_photos(), Err(AppError::Busy)));
        // Not jobs: they answer at once.
        assert_eq!(core.photos().len(), 8);
        assert_eq!(core.board().not_grouped.len(), 8);
        first.join().unwrap().unwrap();
    });
    // The slot is free again once the job is done.
    core.clear_board().unwrap();
}

/// Stopping the finding keeps the session usable: the photos stay, and the next finding is not
/// stopped.
#[test]
fn cancel_find() {
    let Some(f) = model_fixture() else { return };
    add_fixed(&f.core);
    let core = &f.core;
    let r = core
        .find_groups(&|e| {
            if matches!(e, ProgressEvent::Reading { .. }) {
                core.cancel();
            }
        })
        .unwrap();
    assert!(r.stopped, "{r:?}");
    assert_counts(core);
    assert!(core.board().groups.is_empty());

    assert_eq!(core.photos().len(), 8);
    let r = core.find_groups(&noop).unwrap();
    assert!(!r.stopped, "{r:?}");
    assert_eq!(core.board().groups.len(), 1);
    assert_eq!(
        user_message(&AppError::Core(puw_core::Error::Cancelled)),
        "Stopped."
    );
}

/// Saves "Studio", learned from the ground truth of the fixed set's first photo.
fn save_fixed_watermark(dirs: &DataDirs) -> SavedWatermark {
    let marked = image::open(fixed().join("marked/00.png"))
        .unwrap()
        .to_rgb8();
    let t = build_template(&marked, &ground_truth("00.png"));
    let w = SavedWatermark::new("Studio", t, jpeg(&RgbImage::new(4, 4), 80));
    Library::open(&dirs.watermarks).unwrap().save(&w).unwrap();
    w
}

/// The fixed set's marked photos copied into `marked/` of a folder of their own (their truths
/// next to it in `mask/`, so the test guess knows them), so files can be spoiled. Returns the
/// folder.
fn copy_fixed() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for sub in ["marked", "mask"] {
        std::fs::create_dir(dir.path().join(sub)).unwrap();
        for e in std::fs::read_dir(fixed().join(sub)).unwrap() {
            let p = e.unwrap().path();
            std::fs::copy(&p, dir.path().join(sub).join(p.file_name().unwrap())).unwrap();
        }
    }
    dir
}

/// A saved watermark groups the photos it is found on at once: the finding loads no model and
/// guesses nothing.
#[test]
fn saved_watermark_find_skips_models() {
    // Without PUW_MODELS_DIR the models folder is empty, so loading any model would fail.
    let f = fixture(common::models_dir());
    add_fixed(&f.core);
    save_fixed_watermark(&f.dirs);

    let rec = Recorder::default();
    let r = f.core.find_groups(&|e| rec.push(e)).unwrap();
    assert_eq!(r.new_groups, 1, "{r:?}");
    assert_counts(&f.core);
    let b = f.core.board();
    assert_eq!(b.groups.len(), 1, "{b:?}");
    assert_eq!(b.groups[0].saved_name.as_deref(), Some("Studio"));
    assert_eq!(b.groups[0].photos.len(), 8, "{b:?}");
    assert!(load_fractions(&rec.events()).is_empty());

    if common::models_dir().is_some() {
        let r = f.core.engine().unwrap().report();
        assert!(
            r.segmenter.is_none() && r.lama.is_none() && r.face.is_none(),
            "{r:?}"
        );
    }
}

#[test]
fn unreadable_photo_stays_out_of_a_saved_group() {
    let f = fixture(None);
    let photos = copy_fixed();
    f.core.add_paths(&[photos.path().join("marked")]).unwrap();
    save_fixed_watermark(&f.dirs);
    std::fs::write(photos.path().join("marked/04.png"), b"not a photo").unwrap();

    f.core
        .find_groups_with(&noop, &truth_guess(&Calls::default()))
        .unwrap();
    assert_counts(&f.core);
    let b = f.core.board();
    assert_eq!(b.groups[0].saved_name.as_deref(), Some("Studio"));
    assert_eq!(b.groups[0].photos.len(), 7, "{b:?}");
    assert_eq!(b.unreadable, vec![4]);
    assert!(b.not_grouped.is_empty(), "{b:?}");
}

fn write_big_jpeg(dir: &Path) -> PathBuf {
    let img = RgbImage::from_fn(5000, 3000, |x, y| {
        Rgb([(x % 251) as u8, (y % 241) as u8, ((x + y) % 239) as u8])
    });
    let p = dir.join("big.jpg");
    std::fs::write(&p, jpeg(&img, 85)).unwrap();
    p
}

#[test]
fn big_photo_edit_size_and_drafts() {
    let f = fixture(None);
    let photos = tempfile::tempdir().unwrap();
    let big = write_big_jpeg(photos.path());
    let added = f.core.add_paths(&[big]).unwrap().added;
    let id = added[0].id;

    let (ew, eh) = f.core.edit_size(id).unwrap();
    assert_eq!((ew, eh), (4096, 2458));
    assert!(f.core.edit_size(99).is_err());

    // A draft of the wrong size is refused.
    assert!(f.core.put_draft(id, ew, eh, vec![0; 10]).is_err());
    assert!(
        f.core
            .put_draft(id, 1536, 1024, vec![0; 1536 * 1024])
            .is_err()
    );
    // One of the edit size is kept.
    f.core
        .put_draft(id, ew, eh, rect_area(ew, eh, 200, 100, 900, 300))
        .unwrap();
}

#[test]
fn images_are_jpeg() {
    let f = fixture(None);
    add_fixed(&f.core);
    let edit = f.core.edit_image(4).unwrap();
    let thumb = f.core.thumb_image(4).unwrap();
    for bytes in [&edit, &thumb] {
        assert!(bytes.starts_with(&[0xFF, 0xD8]));
    }
    let edit = image::load_from_memory(&edit).unwrap();
    assert_eq!((edit.width(), edit.height()), (1536, 1024));
    let thumb = image::load_from_memory(&thumb).unwrap();
    assert_eq!(thumb.width().max(thumb.height()), 320);
    // Served from memory the second time, with the same bytes.
    assert_eq!(
        f.core.thumb_image(4).unwrap(),
        f.core.thumb_image(4).unwrap()
    );
    assert!(f.core.thumb_image(99).is_err());
}

#[test]
fn photo_list_changes() {
    let f = fixture(None);
    add_fixed(&f.core);
    f.core.remove_photo(3).unwrap();
    assert_eq!(f.core.photos().len(), 7);
    assert!(f.core.edit_size(3).is_err());
    f.core.clear_photos().unwrap();
    assert!(f.core.photos().is_empty());
    // Ids are never reused.
    add_fixed(&f.core);
    assert!(f.core.photos().iter().all(|p| p.id >= 8));
}

/// The photo list, the board and the sizes answer while the finding runs.
#[test]
fn images_served_during_job() {
    let Some(f) = model_fixture() else { return };
    add_fixed(&f.core);
    let core = &f.core;
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    std::thread::scope(|s| {
        let job = s.spawn(|| {
            core.find_groups(&|e| {
                if matches!(e, ProgressEvent::Reading { .. }) {
                    let _ = tx.lock().unwrap().send(());
                }
            })
        });
        rx.recv_timeout(Duration::from_secs(120))
            .expect("finding reaches the guesses");
        for _ in 0..5 {
            let t = Instant::now();
            assert_eq!(core.photos().len(), 8);
            let photos_took = t.elapsed();
            let t = Instant::now();
            assert_eq!(core.edit_size(0).unwrap(), (1536, 1024));
            assert_eq!(
                core.board().not_grouped.len()
                    + core.board().still_looking.len()
                    + core
                        .board()
                        .groups
                        .iter()
                        .map(|g| g.photos.len())
                        .sum::<usize>(),
                8
            );
            let board_took = t.elapsed();
            assert!(
                photos_took < Duration::from_millis(100) && board_took < Duration::from_millis(100),
                "photos {photos_took:?}, board {board_took:?}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!job.is_finished(), "the job was still running");
        job.join().unwrap().unwrap();
    });
}

/// A draft is only the area the editor sent for a preview; one that was dropped is gone, so a
/// preview never uses it.
#[test]
fn dropped_draft_is_gone() {
    let f = fixture(None);
    let ids = add_synth(&f.core, "random", &["00", "01"]);
    let (w, h) = f.core.edit_size(ids[1]).unwrap();
    // Without a draft there is nothing to try (before any model is asked for).
    assert!(matches!(
        f.core.preview(ids[1], &noop),
        Err(AppError::NothingToRemove)
    ));
    f.core
        .put_draft(ids[1], w, h, rect_area(w, h, 5, 5, 50, 50))
        .unwrap();
    f.core.drop_draft(ids[1]);
    assert!(matches!(
        f.core.preview(ids[1], &noop),
        Err(AppError::NothingToRemove)
    ));
    // An empty draft is nothing to try either.
    f.core
        .put_draft(ids[1], w, h, vec![0; (w * h) as usize])
        .unwrap();
    assert!(matches!(
        f.core.preview(ids[1], &noop),
        Err(AppError::NothingToRemove)
    ));
    assert!(f.core.preview_image(ids[1]).is_err());
}

/// A photo cut short after it was added, and one deleted: both are "cannot be read" (with
/// why), listed apart on the board, never in a group or counted as not grouped, and they do not
/// hold up the output check.
#[test]
fn unreadable_photos_get_their_own_state() {
    let f = fixture(None);
    let photos = copy_fixed();
    f.core.add_paths(&[photos.path().join("marked")]).unwrap();
    let marked = photos.path().join("marked");
    let bytes = std::fs::read(marked.join("02.png")).unwrap();
    std::fs::write(marked.join("02.png"), &bytes[..bytes.len() / 3]).unwrap();
    std::fs::remove_file(marked.join("05.png")).unwrap();
    // The thumbnail of the cut-short photo fails and says so.
    assert!(f.core.thumb_image(2).is_err());
    let problem = |id: u32| {
        f.core
            .photos()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap()
            .problem
    };
    assert_eq!(problem(2), Some(Problem::Damaged));
    assert_eq!(problem(5), None);

    f.core
        .find_groups_with(&noop, &truth_guess(&Calls::default()))
        .unwrap();
    assert_eq!(problem(2), Some(Problem::Damaged));
    assert_eq!(problem(5), Some(Problem::Gone));
    assert_counts(&f.core);
    let b = f.core.board();
    assert_eq!(b.unreadable, vec![2, 5]);
    assert_eq!(group_sets(&b), vec![(1, vec![0, 1, 3, 4, 6, 7])], "{b:?}");
    assert!(
        b.not_grouped.is_empty() && b.still_looking.is_empty(),
        "{b:?}"
    );
    // Dropping one onto a group is refused, and the output check is about the others.
    assert!(f.core.move_photos(&[2], MoveTo::Group(1)).is_err());
    assert_eq!(f.core.board().unreadable, vec![2, 5]);
    assert!(f.core.check_output().unwrap().ok);
}

/// The finding leaves out a photo that cannot be read and groups the rest.
#[test]
fn find_leaves_out_unreadable_photo() {
    let Some(f) = model_fixture() else { return };
    let photos = copy_fixed();
    f.core.add_paths(&[photos.path().join("marked")]).unwrap();
    std::fs::write(photos.path().join("marked/04.png"), b"not a photo").unwrap();
    f.core.find_groups(&noop).unwrap();
    assert_counts(&f.core);
    let b = f.core.board();
    assert_eq!(b.unreadable, vec![4]);
    assert_eq!(
        group_sets(&b),
        vec![(1, vec![0, 1, 2, 3, 5, 6, 7])],
        "{b:?}"
    );
}

/// Windows without the graphics card helper: the models load on the processor, and the chip
/// offers the helper download.
#[cfg(windows)]
#[test]
fn helper_missing_runs_on_processor() {
    let Some(f) = model_fixture() else { return };
    f.core
        .set_settings(Settings {
            prefer_gpu: true,
            ..f.core.settings()
        })
        .unwrap();
    assert!(!f.core.helper_present());
    f.core
        .ensure_models(&[ModelKind::Face], LoadPurpose::Finder, &noop)
        .unwrap();
    let face = f.core.engine().unwrap().report().face;
    assert!(
        matches!(face, Some(puw_core::Backend::Cpu { .. })),
        "{face:?}"
    );
    let status = f.core.device_status();
    assert_eq!(status.state, puw_app::DeviceState::Cpu);
    assert_eq!(
        status.reason.as_deref(),
        Some("The graphics card helper is not downloaded.")
    );
}
