//! Dev-only timing harness: `cargo test -p puw-app --release --test timings -- --ignored
//! --nocapture`. It drives `AppCore` the way the UI does and prints aggregate numbers only (no
//! file names). Needs `PUW_MODELS_DIR`; the real photos come from `PUW_REAL_DIR/set-a`. Its
//! outputs and the Core ML cache go under `<workspace>/local/timing`, which is gitignored.

mod common;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use puw_app::images::jpeg;
use puw_app::{AppCore, DataDirs, Detail, LoadPurpose, ProgressEvent, Settings};
use puw_core::{
    FindProfile, Guess, Library, LoadedPhoto, ModelKind, SavedWatermark, SetLayers, build_template,
    guess_photo,
};

fn secs(t: Instant) -> f64 {
    t.elapsed().as_secs_f64()
}

fn core(models: &Path, cache: &Path, tmp: &Path, detail: Detail) -> AppCore {
    fs::create_dir_all(tmp).unwrap();
    let mut dirs = DataDirs::at(tmp);
    dirs.models = models.to_path_buf();
    dirs.cache = cache.to_path_buf();
    Settings {
        prefer_gpu: cfg!(target_os = "macos"),
        detail,
        ..Settings::default()
    }
    .save(&dirs.settings)
    .unwrap();
    AppCore::new(dirs).unwrap()
}

fn photos_in(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file())
        .collect();
    v.sort();
    v
}

fn add(core: &AppCore, paths: &[PathBuf]) -> Vec<u32> {
    core.add_paths(paths)
        .unwrap()
        .added
        .iter()
        .map(|p| p.id)
        .collect()
}

fn load_times(core: &AppCore) -> (f64, f64) {
    let t = Instant::now();
    core.ensure_models(
        &[ModelKind::Segmenter, ModelKind::Face],
        LoadPurpose::Finder,
        &|_| {},
    )
    .unwrap();
    let finder = secs(t);
    let t = Instant::now();
    core.ensure_models(&[ModelKind::Lama], LoadPurpose::Remover, &|_| {})
        .unwrap();
    (finder, secs(t))
}

/// The person looked at every photo with a "?" or a yellow check, as the board asks before
/// cleaning.
fn look_at_all(core: &AppCore) {
    for g in core.board().groups {
        for p in g.photos.iter().filter(|p| p.unsure || p.likely) {
            core.show_photo(p.id).unwrap();
        }
    }
}

/// `(groups, photos in groups)` of the board now, for the lines printed below.
fn board_line(core: &AppCore) -> String {
    let b = core.board();
    let sizes: Vec<usize> = b.groups.iter().map(|g| g.photos.len()).collect();
    format!(
        "{} groups {sizes:?}, {} not grouped, {} \"?\"",
        b.groups.len(),
        b.not_grouped.len(),
        b.unsure
    )
}

/// Finds the groups of `c` and says how long it took, with the load average.
fn timed_find(c: &AppCore, label: &str, say: &mut impl FnMut(String)) {
    let t = Instant::now();
    let r = c.find_groups(&|_| {}).unwrap();
    say(format!(
        "find_groups {label}: {:.1} s, load {} ({} rounds; {})",
        secs(t),
        load_avg(),
        r.rounds,
        board_line(c)
    ));
}

#[test]
#[ignore = "timing harness, needs models and local photos"]
fn app_timings() {
    let Some(models) = common::models_dir() else {
        eprintln!("skipped: PUW_MODELS_DIR not set");
        return;
    };
    let work = common::synth_dir()
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("local")
        .join("timing");
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).unwrap();
    let cache = work.join("coreml-cache");
    let synth = common::synth_dir();
    let mut lines: Vec<String> = Vec::new();
    let mut say = |s: String| {
        eprintln!("{s}");
        lines.push(s);
    };

    // Model load, cold (empty Core ML cache) then warm (new engine, same cache).
    for label in ["cold", "warm"] {
        let c = core(
            &models,
            &cache,
            &work.join(format!("data-{label}")),
            Detail::Best,
        );
        let (f, r) = load_times(&c);
        say(format!("load {label}: finder {f:.1} s, remover {r:.1} s"));
    }

    // Synthetic fixed.
    let c = core(&models, &cache, &work.join("data-fixed"), Detail::Best);
    let fixed = photos_in(&synth.join("fixed").join("marked"));
    let ids = add(&c, &fixed);
    load_times(&c);
    timed_find(
        &c,
        &format!(
            "synthetic fixed ({} photos, models warm in engine)",
            ids.len()
        ),
        &mut say,
    );

    // Synthetic random.
    let c = core(&models, &cache, &work.join("data-random"), Detail::Best);
    let random = photos_in(&synth.join("random").join("marked"));
    let ids = add(&c, &random);
    load_times(&c);
    timed_find(
        &c,
        &format!("synthetic random ({} photos)", ids.len()),
        &mut say,
    );

    // Synthetic mixed set: two watermarks and photos with none.
    let mdir = work.join("mixed");
    let c = core(&models, &cache, &work.join("data-mixed"), Detail::Best);
    let m = common::mixed_set(&c, &mdir);
    load_times(&c);
    timed_find(
        &c,
        &format!("synthetic mixed set ({} photos)", c.photos().len()),
        &mut say,
    );

    // The same logo as a saved watermark: the finding takes it before any guess.
    let c = core(&models, &cache, &work.join("data-saved"), Detail::Best);
    let m = {
        let _ = m;
        common::mixed_set(&c, &mdir)
    };
    load_times(&c);
    let logo = image::open(mdir.join("marked").join("logo-00.png"))
        .unwrap()
        .to_rgb8();
    let w = SavedWatermark::new(
        "Ring",
        build_template(&logo, &m.logo_truths[0]),
        jpeg(&image::RgbImage::new(4, 4), 80),
    );
    let lib = DataDirs::at(&work.join("data-saved")).watermarks;
    Library::open(&lib).unwrap().save(&w).unwrap();
    timed_find(
        &c,
        &format!(
            "synthetic mixed set with a saved watermark ({} photos)",
            c.photos().len()
        ),
        &mut say,
    );

    // Real set-a.
    let Some(real) = std::env::var_os("PUW_REAL_DIR").map(PathBuf::from) else {
        eprintln!("PUW_REAL_DIR not set, real set skipped");
        fs::write(work.join("timings.txt"), lines.join("\n")).unwrap();
        return;
    };
    let a = photos_in(&real.join("set-a"));
    let c = core(&models, &cache, &work.join("data-real"), Detail::Best);
    let ids = add(&c, &a);
    let info = c.photos();
    let mp: Vec<f64> = info
        .iter()
        .map(|p| p.width as f64 * p.height as f64 / 1e6)
        .collect();
    say(format!(
        "real set-a: {} photos, {:.1}-{:.1} MP",
        ids.len(),
        mp.iter().cloned().fold(f64::MAX, f64::min),
        mp.iter().cloned().fold(0.0, f64::max)
    ));
    timed_find(
        &c,
        "real set-a (finder load included, warm cache)",
        &mut say,
    );

    // Real set-a and set-b as one set: two groups (the set-b photo makes the second).
    let b = photos_in(&real.join("set-b"));
    let c2 = core(&models, &cache, &work.join("data-real2"), Detail::Best);
    let mut all = a.clone();
    all.extend(b.iter().cloned());
    add(&c2, &all);
    timed_find(&c2, "real set-a + set-b", &mut say);

    // Preview of one photo: remover load, then the preview itself, on the first group's
    // drawing.
    let board = c.board();
    let group = &board.groups[0];
    let target = group.photos[0].id;
    let shape = c.group_shape(group.number).unwrap();
    c.put_draft(target, group.frame.width, group.frame.height, shape)
        .unwrap();
    let events = Mutex::new(Vec::<(f64, ProgressEvent)>::new());
    let start = Instant::now();
    c.preview(target, &|e| events.lock().unwrap().push((secs(start), e)))
        .unwrap();
    let total = secs(start);
    let ev = events.into_inner().unwrap();
    let loaded = ev
        .iter()
        .filter(|(_, e)| matches!(e, ProgressEvent::LoadingModels { .. }))
        .map(|(t, _)| *t)
        .fold(0.0, f64::max);
    say(format!(
        "preview of one photo (remover load first time): total {total:.1} s, of which load about {loaded:.1} s"
    ));
    let start = Instant::now();
    c.preview(target, &|_| {}).unwrap();
    say(format!(
        "preview of the same photo again: {:.1} s",
        secs(start)
    ));

    // Cleaning per photo at Best and Faster, one photo at a time, remover already loaded.
    look_at_all(&c);
    let ready: Vec<u32> = group.photos.iter().map(|p| p.id).take(2).collect();
    let out_dir = work.join("results");
    for detail in [Detail::Best, Detail::Faster] {
        let mut s = c.settings();
        s.detail = detail;
        c.set_settings(s).unwrap();
        for (i, id) in ready.iter().enumerate() {
            c.set_picked(&ids, false).unwrap();
            c.set_picked(&[*id], true).unwrap();
            let _ = fs::remove_dir_all(&out_dir);
            c.set_output_override(Some(out_dir.clone()));
            let t = Instant::now();
            let rep = c.clean(&|_| {}).unwrap();
            say(format!(
                "cleaning at {:?} ({}), photo {}: {:.1} s (done {}, failed {})",
                detail,
                detail.work_long_side(),
                i + 1,
                secs(t),
                rep.done.len(),
                rep.failed.len()
            ));
        }
    }
    // One photo with a turned spot (3 degrees about the frame's middle), at Best: the cleaning
    // warps the drawing, so this is the dearest placement the board allows.
    let mut s = c.settings();
    s.detail = Detail::Best;
    c.set_settings(s).unwrap();
    let (fw, fh) = (group.frame.width as f32, group.frame.height as f32);
    let (sin, cos) = 3f32.to_radians().sin_cos();
    let (cx, cy) = (fw / 2.0, fh / 2.0);
    let turned = puw_app::Spot {
        a: cos,
        b: -sin,
        c: cx - cos * cx + sin * cy,
        d: sin,
        e: cos,
        f: cy - sin * cx - cos * cy,
    };
    c.set_spot(group.number, ready[0], turned).unwrap();
    c.set_picked(&ids, false).unwrap();
    c.set_picked(&[ready[0]], true).unwrap();
    let _ = fs::remove_dir_all(&out_dir);
    c.set_output_override(Some(out_dir.clone()));
    let t = Instant::now();
    let rep = c.clean(&|_| {}).unwrap();
    say(format!(
        "cleaning at Best, one photo with a turned spot (3 degrees): {:.1} s, load {} (done {}, failed {})",
        secs(t),
        load_avg(),
        rep.done.len(),
        rep.failed.len()
    ));
    let _ = fs::remove_dir_all(&out_dir);
    fs::write(work.join("timings.txt"), lines.join("\n")).unwrap();
}

/// The finder's guess on every photo, as `find_groups_with` is given it (the models are loaded
/// and the full profile's options used, as `find_groups_with` assumes), each photo's own guess
/// made once (kept in `guessed`), then `edit` applied (edit-size bytes in and out, with the
/// photo's edit size): what a person makes of the first guess.
fn edited_finder_guess<'a>(
    core: &'a AppCore,
    guessed: &'a Mutex<HashMap<PathBuf, Guess>>,
    edit: impl Fn(&[u8], u32, u32) -> Vec<u8> + Sync + 'a,
) -> impl Fn(u32, &LoadedPhoto, &SetLayers) -> puw_core::Result<Guess> + Sync + 'a {
    core.ensure_models(
        &[ModelKind::Segmenter, ModelKind::Face],
        LoadPurpose::Finder,
        &|_| {},
    )
    .unwrap();
    let engine = core.engine().unwrap();
    let opts = FindProfile::full().guess;
    move |_, photo, layers| {
        let base = {
            let known = guessed.lock().unwrap().get(&photo.path).cloned();
            match known {
                Some(g) => g,
                None => {
                    let g = guess_photo(&engine, photo, layers, &opts)?;
                    guessed
                        .lock()
                        .unwrap()
                        .insert(photo.path.clone(), g.clone());
                    g
                }
            }
        };
        if puw_core::mask::is_empty(&base.mask) {
            return Ok(base);
        }
        let (w, h) = base.mask.dimensions();
        let (ew, eh) = puw_app::images::edit_size(w, h);
        let small =
            puw_core::mask::binarize(&puw_core::mask::resize_any(&base.mask, ew, eh)).into_raw();
        let edited = edit(&small, ew, eh);
        let mask = puw_core::Mask::from_raw(ew, eh, edited).unwrap();
        Ok(Guess {
            mask: puw_core::mask::binarize(&puw_core::mask::resize_any(&mask, w, h)),
            confidence: base.confidence,
        })
    }
}

/// Per photo of `ids`, where it stands on the board of `core` after a finding: at the frame's
/// place Found (0) or a yellow check (1); in no group (2); a "?" (3); Found anywhere but the
/// frame's place (4). `long` is the edit image's long side.
fn standing(core: &AppCore, ids: &[u32], long: u32) -> [usize; 5] {
    let b = core.board();
    let mut counts = [0usize; 5];
    for &id in ids {
        let slot = match common::board_photo(&b, id) {
            None => 2,
            Some(p) if p.unsure => 3,
            Some(p) if p.likely => 1,
            Some(p) if common::at_set_position(&p, long) => 0,
            Some(_) => 4,
        };
        counts[slot] += 1;
    }
    counts
}

/// The drawing a person makes of the first guess before switching photos: its specks removed
/// (every group of parts, grouped as the template groups them, with less than a quarter of the
/// largest group's pixels) and a band of 1 % of the photo's height erased across its top.
/// Edit-size bytes in, edit-size bytes out.
fn cleaned_guess(guess: &[u8], ew: u32, eh: u32) -> Vec<u8> {
    let m = puw_core::Mask::from_raw(ew, eh, guess.to_vec()).unwrap();
    let comps = puw_core::mask::components(&m);
    let groups = puw_core::mask::group_near(&comps, 0.02 * ew.max(eh) as f32);
    let size = |g: &Vec<usize>| g.iter().map(|&i| u64::from(comps[i].pixels)).sum::<u64>();
    let most = groups.iter().map(size).max().unwrap();
    let kept: Vec<usize> = groups
        .iter()
        .filter(|g| 4 * size(g) >= most)
        .flatten()
        .copied()
        .collect();
    let mut out = puw_core::Mask::new(ew, eh);
    for c in kept.iter().map(|&i| &comps[i]) {
        let (ox, oy) = (c.bbox.left() as u32, c.bbox.top() as u32);
        for (x, y, p) in c.mask.enumerate_pixels() {
            if p.0[0] != 0 {
                out.put_pixel(ox + x, oy + y, *p);
            }
        }
    }
    let top = puw_core::mask::bbox(&out).unwrap().top() as u32;
    for y in top..(top + eh / 100).min(eh) {
        for x in 0..ew {
            out.put_pixel(x, y, image::Luma([0]));
        }
    }
    out.into_raw()
}

/// Small sets of the real set-a (3 to 7 photos, one fixed watermark): the finding groups every
/// photo together at the same place, Found or a yellow check (spot within 1 % of the identity),
/// with the finder's first guess as it is (`find_groups`) and cleaned up by hand
/// ([`cleaned_guess`]); none is Found anywhere else. Counts Found and yellow checks per set
/// size. Aggregates only. `cargo test -p puw-app --release --test timings real_small --
/// --ignored --nocapture`; needs `PUW_MODELS_DIR` and `PUW_REAL_DIR`. `PUW_SET_SIZES=4,5` runs
/// only the sets of those sizes.
#[test]
#[ignore = "acceptance run, needs models and local photos"]
fn real_small_sets_keep_the_set_position() {
    let Some(models) = common::models_dir() else {
        eprintln!("skipped: PUW_MODELS_DIR not set");
        return;
    };
    let Some(real) = std::env::var_os("PUW_REAL_DIR").map(PathBuf::from) else {
        eprintln!("skipped: PUW_REAL_DIR not set");
        return;
    };
    let work = common::synth_dir()
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("local")
        .join("timing");
    let a = photos_in(&real.join("set-a"));
    assert_eq!(a.len(), 8, "set-a has 8 photos");
    let sets: Vec<Vec<usize>> = vec![
        vec![0, 1, 2],
        vec![3, 4, 5],
        vec![5, 6, 7],
        vec![0, 3, 7],
        vec![1, 4, 6],
        vec![2, 5, 7],
        vec![0, 2, 4],
        vec![1, 3, 6],
        vec![0, 1, 2, 3],
        vec![4, 5, 6, 7],
        vec![0, 2, 4, 6, 7],
        vec![1, 3, 5, 6, 7],
        vec![0, 1, 2, 3, 4, 5],
        vec![2, 3, 4, 5, 6, 7],
        vec![0, 1, 2, 3, 4, 5, 6],
        vec![1, 2, 3, 4, 5, 6, 7],
    ];
    let sizes: Option<Vec<usize>> = std::env::var("PUW_SET_SIZES")
        .ok()
        .map(|v| v.split(',').map(|n| n.trim().parse().unwrap()).collect());
    let mut all = [0usize; 5];
    let mut by_size = [[0usize; 5]; 8];
    let mut times = Vec::new();
    for (k, set) in sets.iter().enumerate() {
        if sizes.as_ref().is_some_and(|z| !z.contains(&set.len())) {
            continue;
        }
        for cleaned in [false, true] {
            let data = work.join("data-small");
            let _ = fs::remove_dir_all(&data);
            let c = core(&models, &work.join("coreml-cache"), &data, Detail::Best);
            let paths: Vec<PathBuf> = set.iter().map(|&i| a[i].clone()).collect();
            let ids = add(&c, &paths);
            let t = Instant::now();
            if cleaned {
                let guessed = Mutex::new(HashMap::new());
                let guess = edited_finder_guess(&c, &guessed, cleaned_guess);
                c.find_groups_with(&|_| {}, &guess).unwrap();
            } else {
                c.find_groups(&|_| {}).unwrap();
            }
            times.push(secs(t));
            let (ew, eh) = c.edit_size(ids[0]).unwrap();
            let counts = standing(&c, &ids, ew.max(eh));
            let b = c.board();
            eprintln!(
                "set {} ({} photos){}: Found {} yellow {} no group {} \"?\" {} Found elsewhere {}",
                k + 1,
                set.len(),
                if cleaned { " cleaned" } else { "" },
                counts[0],
                counts[1],
                counts[2],
                counts[3],
                counts[4]
            );
            for (n, v) in counts.iter().enumerate() {
                all[n] += v;
                by_size[set.len()][n] += v;
            }
            assert_eq!(b.groups.len(), 1, "set {}: {}", k + 1, board_line(&c));
            assert_eq!(counts[0] + counts[1], set.len(), "set {}", k + 1);
        }
    }
    let _ = fs::remove_dir_all(work.join("data-small"));
    times.sort_by(f64::total_cmp);
    eprintln!(
        "finding: {:.1} s median, {:.1} s max, load {}",
        times[times.len() / 2],
        times[times.len() - 1],
        load_avg()
    );
    for (n, [f, y, ..]) in by_size
        .iter()
        .enumerate()
        .filter(|(_, c)| c.iter().any(|v| *v > 0))
    {
        eprintln!("{n} photos: Found {f}, yellow check {y}");
    }
    eprintln!(
        "all: Found {}, yellow {}, no group {}, \"?\" {}, Found elsewhere {}",
        all[0], all[1], all[2], all[3], all[4]
    );
    assert_eq!(all[4], 0, "Found elsewhere");
    assert_eq!(all[2] + all[3], 0, "photos not placed at the set position");
}

/// `m` (edit-size bytes, `ew` x `eh`) with every pixel within `r` px of an unset one cleared.
fn shrunk(m: &[u8], ew: u32, eh: u32, r: u32) -> Vec<u8> {
    let inv: Vec<u8> = m.iter().map(|v| if *v == 0 { 255 } else { 0 }).collect();
    let grown = puw_core::mask::dilate(&puw_core::Mask::from_raw(ew, eh, inv).unwrap(), r);
    grown
        .as_raw()
        .iter()
        .map(|v| if *v == 0 { 255 } else { 0 })
        .collect()
}

/// The drawings a person may confirm, made from the first guess `g` (edit-size bytes): as it
/// is; cleaned up ([`cleaned_guess`]); with everything farther than 1 % of the long side from
/// the watermark `mark` (native size) erased; with a band of 3 % of the height erased across
/// its middle; with four brush dots (radius 1 % of the long side) on the scene away from it;
/// grown and shrunk by 8 px and by 1, 2 and 3 % of the long side.
fn edited_drawings(
    g: &[u8],
    ew: u32,
    eh: u32,
    mark: &puw_core::Mask,
) -> Vec<(&'static str, Vec<u8>)> {
    let m = puw_core::Mask::from_raw(ew, eh, g.to_vec()).unwrap();
    let long = ew.max(eh);
    // Everything of the guess away from the mark erased, as a careful person erases the parts
    // of the scene the guess caught.
    let around = puw_core::mask::dilate(&puw_core::mask::resize(mark, ew, eh), ew.max(eh) / 100);
    let only_mark: Vec<u8> = g
        .iter()
        .zip(around.as_raw())
        .map(|(v, a)| if *a != 0 { *v } else { 0 })
        .collect();
    let bb = puw_core::mask::bbox(&m).unwrap();
    let mut erased = g.to_vec();
    let mid = (bb.top() + bb.bottom()) as u32 / 2;
    for y in mid.saturating_sub(eh * 3 / 200)..(mid + eh * 3 / 200).min(eh) {
        for x in 0..ew {
            erased[(y * ew + x) as usize] = 0;
        }
    }
    let mut dots = g.to_vec();
    let r = (ew.max(eh) / 100) as i64;
    let near = puw_core::mask::dilate(&m, (4 * r) as u32);
    for (fx, fy) in [(0.12, 0.2), (0.88, 0.45), (0.15, 0.8), (0.85, 0.12)] {
        let (cx, cy) = ((fx * ew as f32) as i64, (fy * eh as f32) as i64);
        if near.get_pixel(cx as u32, cy as u32).0[0] != 0 {
            continue;
        }
        for y in (cy - r).max(0)..(cy + r).min(eh as i64) {
            for x in (cx - r).max(0)..(cx + r).min(ew as i64) {
                if (x - cx).pow(2) + (y - cy).pow(2) <= r * r {
                    dots[(y as u32 * ew + x as u32) as usize] = 255;
                }
            }
        }
    }
    vec![
        ("as is", g.to_vec()),
        ("cleaned", cleaned_guess(g, ew, eh)),
        ("scene parts erased", only_mark),
        ("middle erased", erased),
        ("brush dots", dots),
        ("grown 8 px", puw_core::mask::dilate(&m, 8).into_raw()),
        ("shrunk 8 px", shrunk(g, ew, eh, 8)),
        (
            "grown 1 %",
            puw_core::mask::dilate(&m, long / 100).into_raw(),
        ),
        (
            "grown 2 %",
            puw_core::mask::dilate(&m, long / 50).into_raw(),
        ),
        (
            "grown 3 %",
            puw_core::mask::dilate(&m, long * 3 / 100).into_raw(),
        ),
        ("shrunk 1 %", shrunk(g, ew, eh, long / 100)),
        ("shrunk 2 %", shrunk(g, ew, eh, long / 50)),
        ("shrunk 3 %", shrunk(g, ew, eh, long * 3 / 100)),
    ]
}

/// Every 3-photo set of the real set-a (56), each with the drawings of [`edited_drawings`] as
/// the finder's first guess on every photo: the finding never puts a photo Found elsewhere, and
/// puts every photo at the frame's place (Found or a yellow check, in one group) unless the
/// drawing was shrunk by 1 % of the long side or more. `PUW_TRIPLES=0,1,2;3,4,5` runs only
/// those sets, `PUW_DRAWINGS=as is;cleaned` only those drawings. Aggregates and set indices
/// only. `cargo test -p puw-app --release --test timings real_triples -- --ignored
/// --nocapture`; needs `PUW_MODELS_DIR` and `PUW_REAL_DIR`.
#[test]
#[ignore = "acceptance run, needs models and local photos"]
fn real_triples_with_edited_drawings() {
    let Some(models) = common::models_dir() else {
        eprintln!("skipped: PUW_MODELS_DIR not set");
        return;
    };
    let Some(real) = std::env::var_os("PUW_REAL_DIR").map(PathBuf::from) else {
        eprintln!("skipped: PUW_REAL_DIR not set");
        return;
    };
    let work = common::synth_dir()
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("local")
        .join("timing");
    let a = photos_in(&real.join("set-a"));
    assert_eq!(a.len(), 8, "set-a has 8 photos");
    // Where the watermark is: the batch layer of all 8 photos.
    let all = puw_core::build_set_layers(&a, &puw_core::Progress::none()).unwrap();
    let (_, mark) = all.iter().next().expect("set-a has a layer");
    let mark = mark.clone();
    let triples: Vec<Vec<usize>> = match std::env::var("PUW_TRIPLES") {
        Ok(v) => v
            .split(';')
            .map(|t| t.split(',').map(|n| n.trim().parse().unwrap()).collect())
            .collect(),
        Err(_) => (0..8)
            .flat_map(|i| (i + 1..8).flat_map(move |j| (j + 1..8).map(move |k| vec![i, j, k])))
            .collect(),
    };
    let only: Option<Vec<String>> = std::env::var("PUW_DRAWINGS")
        .ok()
        .map(|v| v.split(';').map(str::to_owned).collect());
    // The drawings' names, from a small stand-in.
    let names: Vec<&'static str> = {
        let probe = GrayImage::from_fn(100, 100, |x, y| {
            Luma([if (30..70).contains(&x) && (45..55).contains(&y) {
                255
            } else {
                0
            }])
        });
        edited_drawings(probe.as_raw(), 100, 100, &probe)
            .into_iter()
            .map(|d| d.0)
            .collect()
    };
    // Per drawing: at the frame's place Found, yellow check; not grouped; "?"; Found elsewhere.
    let mut counts: Vec<(&str, [usize; 5])> = Vec::new();
    for (n, triple) in triples.iter().enumerate() {
        let data = work.join("data-triples");
        let _ = fs::remove_dir_all(&data);
        let c = core(&models, &work.join("coreml-cache"), &data, Detail::Best);
        let paths: Vec<PathBuf> = triple.iter().map(|&i| a[i].clone()).collect();
        let ids = add(&c, &paths);
        let (ew, eh) = c.edit_size(ids[0]).unwrap();
        let long = ew.max(eh);
        let guessed = Mutex::new(HashMap::new());
        let mut line = Vec::new();
        for name in &names {
            if only.as_ref().is_some_and(|o| !o.iter().any(|d| d == name)) {
                continue;
            }
            let edit = |g: &[u8], ew: u32, eh: u32| {
                edited_drawings(g, ew, eh, &mark)
                    .into_iter()
                    .find(|d| d.0 == *name)
                    .unwrap()
                    .1
            };
            let guess = edited_finder_guess(&c, &guessed, edit);
            c.clear_board().unwrap();
            c.find_groups_with(&|_| {}, &guess).unwrap();
            let got = standing(&c, &ids, long);
            let k = match counts.iter().position(|(d, _)| d == name) {
                Some(k) => k,
                None => {
                    counts.push((name, [0; 5]));
                    counts.len() - 1
                }
            };
            for (slot, v) in got.iter().enumerate() {
                counts[k].1[slot] += v;
            }
            line.push(format!("{name}: {got:?}"));
        }
        eprintln!("set {} {:?}: {}", n + 1, triple, line.join("; "));
    }
    let _ = fs::remove_dir_all(work.join("data-triples"));
    for (name, [f, y, nf, q, fe]) in &counts {
        eprintln!(
            "{name}: at the frame's place Found {f} yellow check {y}; not grouped {nf}; \"?\" {q}; Found elsewhere {fe}"
        );
    }
    // Never `Found` anywhere but the frame's place. Every photo placed there (a yellow check
    // allowed), whatever the person did to the drawing, except when it was shrunk by 1 % of
    // the long side or more: that cuts into a thin mark (or leaves nothing), and the photo
    // may then be left out of the group or be a "?".
    for (name, [_, _, nf, q, fe]) in &counts {
        assert_eq!(*fe, 0, "{name}: Found elsewhere");
        if !name.starts_with("shrunk") || *name == "shrunk 8 px" {
            assert_eq!((nf, q), (&0, &0), "{name}");
        }
    }
}

// ---- Finding costs (Plan 2c, task 2) ----

use std::sync::atomic::AtomicBool;

use image::{GrayImage, Luma, RgbImage};
use puw_core::{
    Engine, EngineOptions, MatchImage, MatchStatus, ModelPaths, PositionPrior, WatermarkTemplate,
};
use rayon::prelude::*;

/// The one-line load average, for the numbers printed below ("n/a" where `uptime` has none).
fn load_avg() -> String {
    std::process::Command::new("uptime")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| {
            s.split("load average")
                .nth(1)
                .map(|t| t.trim_start_matches(['s', ':', ' ']).trim().to_owned())
        })
        .unwrap_or_else(|| "n/a".into())
}

/// An engine as the app builds it (`AppCore::engine`), with the models of the finder loaded:
/// the load time of the second one (the first fills the compiled-model cache).
fn finder_engine(models: &Path, prefer_gpu: bool) -> (Engine, f64) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let opts = EngineOptions {
        prefer_gpu,
        gpu_helper_dir: None,
        intra_threads: Some(threads.saturating_sub(1).max(1)),
        cache_dir: Some(common::model_cache_dir()),
    };
    let paths = ModelPaths::from_dir(models).unwrap();
    let load = |opts: &EngineOptions| {
        let t = Instant::now();
        let e = Engine::new(&paths, opts.clone()).unwrap();
        e.load(ModelKind::Segmenter).unwrap();
        e.load(ModelKind::Face).unwrap();
        (e, secs(t))
    };
    drop(load(&opts));
    let (e, warm) = load(&opts);
    (e, warm)
}

/// A drawing: the photo it is made on (`None`: the representative photo of the set, picked as
/// the finder picks it) and its mask over that photo (`None`: the cleaned first guess of the
/// finder on that photo, [`cleaned_guess`]).
struct Drawing {
    photo: Option<PathBuf>,
    mask: Option<GrayImage>,
}

/// A photo the watermark moved on: the photo, an in-memory shift in shares of its width and
/// height applied before matching, and where the drawing must be found, as shares of the
/// photo's width and height from where it was drawn.
struct Moved {
    path: PathBuf,
    shift: (f32, f32),
    expect: (f32, f32),
}

/// What [`finding_rows`] times.
struct Scenario {
    /// The set of one watermark: the photos (the first is the representative) and its drawing.
    set: Vec<PathBuf>,
    set_drawing: Drawing,
    /// The drawing of `moved_drawing` (the set's own when `None`) on the photos it moved on,
    /// without layers.
    moved_drawing: Option<Drawing>,
    moved: Vec<Moved>,
    /// Instead of `moved`: the set's photos but the representative, each shifted in memory by
    /// these shares of its width and height, where the drawing must be found.
    moved_set: Option<(f32, f32)>,
    /// Whether every moved photo must be found at its new place (else the count is printed).
    strict_moved: bool,
    /// Drawings and the photos that do not have their watermark
    /// (`None`: the set's own drawing).
    misses: Vec<(Option<Drawing>, Vec<PathBuf>)>,
}

/// Seconds per photo (`prep`, `hit`, `hit_nb`, `moved`, `miss`) and per call (`layers8`,
/// `guess`), with the model's `load`.
#[derive(Debug, Clone, Copy)]
struct Costs {
    load: f64,
    prep: f64,
    hit: f64,
    hit_nb: f64,
    moved: f64,
    miss: f64,
    layers8: f64,
    guess: f64,
}

impl Costs {
    /// First look, and the two whole-set runs of the brief (every round counted as a full
    /// sample of `k` first guesses and one matching pass over every photo left).
    fn models(&self, k: usize) -> (f64, f64, f64) {
        self.models_with(k, self.hit)
    }

    /// The same with the `hit` row of a prior the set does not back (a search on every photo).
    fn worst_models(&self, k: usize) -> (f64, f64, f64) {
        self.models_with(k, self.hit_nb)
    }

    fn models_with(&self, k: usize, hit: f64) -> (f64, f64, f64) {
        let k = k as f64;
        let layers24 = 3.0 * self.layers8;
        let f = self.load + 5.0 * self.prep + 15.0 * self.miss + layers24 + k * self.guess;
        let t_a = self.load
            + 200.0 * self.prep
            + 2.0 * (layers24 + k * self.guess)
            + 198.0 * hit
            + 95.0 * self.miss;
        let t_b = self.load
            + 200.0 * self.prep
            + 3.0 * layers24
            + 10.0 / 8.0 * self.layers8
            + 4.0 * k * self.guess
            + 158.0 * hit
            + 29.0 * self.moved
            + 165.0 * self.miss;
        (f, t_a, t_b)
    }
}

fn pool() -> rayon::ThreadPool {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()) / 2;
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .build()
        .unwrap()
}

/// `img` moved by `(dx, dy)` px, the uncovered edge filled by repeating the border.
fn shifted(img: &RgbImage, dx: i64, dy: i64) -> RgbImage {
    let (w, h) = img.dimensions();
    RgbImage::from_fn(w, h, |x, y| {
        *img.get_pixel(
            (x as i64 - dx).clamp(0, w as i64 - 1) as u32,
            (y as i64 - dy).clamp(0, h as i64 - 1) as u32,
        )
    })
}

/// The template of a drawing on `photo`, and with `block` set a copy of the drawing with a block
/// of scene beside it added: a drawing the set does not back, whose search runs
/// on every photo.
fn template_of(
    engine: &Engine,
    profile: &FindProfile,
    layers: &SetLayers,
    photo: &Path,
    given: Option<&GrayImage>,
    block: bool,
) -> WatermarkTemplate {
    let photo = puw_core::load(photo).unwrap();
    let (w, h) = photo.rgb.dimensions();
    let mut mask = match given {
        Some(m) => m.clone(),
        None => {
            let g = puw_core::guess_photo(engine, &photo, layers, &profile.guess).unwrap();
            let bytes = cleaned_guess(g.mask.as_raw(), w, h);
            puw_core::Mask::from_raw(w, h, bytes).unwrap()
        }
    };
    if block {
        // A second block with as many pixels as the drawing, in the proportions of its box,
        // beside it (3 % of the long side apart, on the side with room): a mark the set does
        // not show.
        let b = puw_core::mask::bbox(&mask).unwrap();
        let count = mask.pixels().filter(|p| p.0[0] != 0).count() as f32;
        let f = (count / (b.width() as f32 * b.height() as f32))
            .sqrt()
            .min(1.0);
        let (bw, bh) = (
            (b.width() as f32 * f) as u32,
            (b.height() as f32 * f) as u32,
        );
        let gap = (0.03 * w.max(h) as f32) as u32;
        let right = b.left() as u32 + b.width() + gap + bw <= w;
        let x0 = if right {
            b.left() as u32 + b.width() + gap
        } else {
            b.left() as u32 - gap - bw
        };
        let y0 = b.top() as u32 + (b.height() - bh) / 2;
        for y in y0..y0 + bh {
            for x in x0..x0 + bw {
                mask.put_pixel(x, y, Luma([255]));
            }
        }
    }
    puw_core::build_template(&photo.rgb, &mask)
}

/// Runs every row of the finding costs for `profile` and prints them.
fn finding_rows(
    label: &str,
    engine: &Engine,
    load: f64,
    profile: &FindProfile,
    sc: &Scenario,
) -> Costs {
    let pool = pool();
    let never = AtomicBool::new(false);
    let mut paths: Vec<PathBuf> = sc.set.clone();
    paths.extend(sc.moved.iter().map(|m| m.path.clone()));
    for (_, ps) in &sc.misses {
        paths.extend(ps.iter().cloned());
    }
    paths.sort();
    paths.dedup();

    let t = Instant::now();
    let prepared: Vec<MatchImage> = pool.install(|| {
        paths
            .par_iter()
            .map(|p| puw_core::prepare(p).unwrap())
            .collect()
    });
    let prep = secs(t) / paths.len() as f64;
    let prepared: HashMap<&PathBuf, &MatchImage> = paths.iter().zip(&prepared).collect();

    let t = Instant::now();
    let layers = puw_core::build_set_layers(&sc.set, &puw_core::Progress::none()).unwrap();
    let layers8 = secs(t);

    let mut runs: Vec<f64> = (0..3)
        .map(|_| {
            let t = Instant::now();
            let photo = puw_core::load(&sc.set[0]).unwrap();
            puw_core::guess_photo(engine, &photo, &SetLayers::none(), &profile.guess).unwrap();
            secs(t)
        })
        .collect();
    runs.sort_by(f64::total_cmp);
    let guess = runs[1];

    let near = |tr: &puw_core::Transform, (ex, ey): (f32, f32), (w, h): (u32, u32)| {
        let long = w.max(h) as f32;
        (tr.scale_x - 1.0).abs() < 0.01
            && (tr.scale_y - 1.0).abs() < 0.01
            && (tr.dx - ex * w as f32).abs() < 0.01 * long
            && (tr.dy - ey * h as f32).abs() < 0.01 * long
    };

    // The set's drawing, made on the photo the finder would show first.
    let (rep, rep_mask) = match (&sc.set_drawing.photo, &sc.set_drawing.mask) {
        (None, None) => {
            let sample = puw_core::representative_sample(sc.set.len());
            let sample = &sample[..profile.sample.min(sample.len())];
            let guesses: Vec<_> = sample
                .iter()
                .map(|&i| {
                    let photo = puw_core::load(&sc.set[i]).unwrap();
                    puw_core::guess_photo(engine, &photo, &layers, &profile.guess).unwrap()
                })
                .collect();
            let k = puw_core::pick_representative(&guesses);
            let (w, h) = guesses[k].mask.dimensions();
            let bytes = cleaned_guess(guesses[k].mask.as_raw(), w, h);
            (sample[k], Some(GrayImage::from_raw(w, h, bytes).unwrap()))
        }
        (Some(p), m) => (sc.set.iter().position(|q| q == p).unwrap(), m.clone()),
        (None, Some(m)) => (0, Some(m.clone())),
    };
    let t_set = template_of(
        engine,
        profile,
        &layers,
        &sc.set[rep],
        rep_mask.as_ref(),
        false,
    );

    // hit: the set's drawing over the other photos, with the set's layers.
    let prior = PositionPrior::new(&t_set, &layers);
    let others: Vec<PathBuf> = sc
        .set
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != rep)
        .map(|(_, p)| p.clone())
        .collect();
    let others = &others[..];
    let t = Instant::now();
    let results: Vec<_> = pool.install(|| {
        others
            .par_iter()
            .map(|p| puw_core::match_in(&t_set, prior.as_ref(), prepared[p], &never))
            .collect()
    });
    let hit = secs(t) / others.len() as f64;
    let mut bad = 0;
    for (r, p) in results.iter().zip(others) {
        let ok = r.status != MatchStatus::NotFound
            && r.transform
                .is_some_and(|tr| near(&tr, (0.0, 0.0), prepared[p].native_size()));
        bad += (!ok) as usize;
    }
    eprintln!(
        "{label}: hit {} of {} Found or Unsure at the same place (backed: {})",
        others.len() - bad,
        others.len(),
        prior.as_ref().is_some_and(PositionPrior::backed)
    );
    assert_eq!(bad, 0, "{label}: hit rows not at the same place");

    // hit_nb: the same with a prior the set does not back.
    let t_nb = template_of(
        engine,
        profile,
        &layers,
        &sc.set[rep],
        rep_mask.as_ref(),
        true,
    );
    let prior_nb = PositionPrior::new(&t_nb, &layers);
    assert!(
        prior_nb.as_ref().is_some_and(|p| !p.backed()),
        "{label}: premise: a prior the set does not back"
    );
    let t = Instant::now();
    let nb: Vec<_> = pool.install(|| {
        others
            .par_iter()
            .map(|p| puw_core::match_in(&t_nb, prior_nb.as_ref(), prepared[p], &never))
            .collect()
    });
    let hit_nb = secs(t) / others.len() as f64;
    assert!(
        nb.iter().all(|r| r.status != MatchStatus::Found),
        "{label}: a Found held back by no support"
    );

    // moved: the drawing on photos the watermark moved on, without layers.
    let t_moved = match &sc.moved_drawing {
        Some(d) => template_of(
            engine,
            profile,
            &SetLayers::none(),
            d.photo.as_ref().unwrap(),
            d.mask.as_ref(),
            false,
        ),
        None => t_set.clone(),
    };
    let moved_list: Vec<Moved> = match sc.moved_set {
        Some(by) => others
            .iter()
            .map(|p| Moved {
                path: p.clone(),
                shift: by,
                expect: by,
            })
            .collect(),
        None => sc
            .moved
            .iter()
            .map(|m| Moved {
                path: m.path.clone(),
                shift: m.shift,
                expect: m.expect,
            })
            .collect(),
    };
    let moved_imgs: Vec<MatchImage> = moved_list
        .iter()
        .map(|m| {
            if m.shift == (0.0, 0.0) {
                return prepared[&m.path].clone();
            }
            let photo = puw_core::load(&m.path).unwrap();
            let (w, h) = photo.rgb.dimensions();
            let s = shifted(
                &photo.rgb,
                (m.shift.0 * w as f32).round() as i64,
                (m.shift.1 * h as f32).round() as i64,
            );
            MatchImage::new(&s)
        })
        .collect();
    let t = Instant::now();
    let results: Vec<_> = pool.install(|| {
        moved_imgs
            .par_iter()
            .map(|img| puw_core::match_in(&t_moved, None, img, &never))
            .collect()
    });
    let moved = secs(t) / moved_imgs.len() as f64;
    let mut bad = 0;
    for ((r, img), m) in results.iter().zip(&moved_imgs).zip(&moved_list) {
        let ok = r.status != MatchStatus::NotFound
            && r.transform
                .is_some_and(|tr| near(&tr, (m.expect.0, m.expect.1), img.native_size()));
        bad += (!ok) as usize;
    }
    eprintln!(
        "{label}: moved {} of {} Found or Unsure within 1 % of the move",
        moved_imgs.len() - bad,
        moved_imgs.len()
    );
    if sc.strict_moved {
        assert_eq!(bad, 0, "{label}: moved rows not at the new place");
    }

    // miss: drawings on photos without their watermark.
    let templates: Vec<(WatermarkTemplate, &Vec<PathBuf>)> = sc
        .misses
        .iter()
        .map(|(d, ps)| {
            let t = match d {
                None => t_set.clone(),
                Some(d) => template_of(
                    engine,
                    profile,
                    &SetLayers::none(),
                    d.photo.as_ref().unwrap(),
                    d.mask.as_ref(),
                    false,
                ),
            };
            (t, ps)
        })
        .collect();
    let jobs: Vec<(&WatermarkTemplate, &MatchImage)> = templates
        .iter()
        .flat_map(|(t, ps)| {
            let prepared = &prepared;
            ps.iter().map(move |p| (t, prepared[p]))
        })
        .collect();
    let t = Instant::now();
    let results: Vec<_> = pool.install(|| {
        jobs.par_iter()
            .map(|(t, img)| puw_core::match_in(t, None, img, &never))
            .collect()
    });
    let miss = secs(t) / jobs.len() as f64;
    let found = results
        .iter()
        .filter(|r| r.status == MatchStatus::Found)
        .count();
    eprintln!("{label}: miss {found} Found of {}", jobs.len());
    assert_eq!(found, 0, "{label}: a Found on a photo without it");

    let c = Costs {
        load,
        prep,
        hit,
        hit_nb,
        moved,
        miss,
        layers8,
        guess,
    };
    let (f, t_a, t_b) = c.models(profile.sample);
    let (wf, wt_a, wt_b) = c.worst_models(profile.sample);
    eprintln!(
        "{label} (sample {}, load average {}): load {load:.2} s, prep {prep:.3}, hit {hit:.3}, hit_nb {hit_nb:.3}, moved {moved:.3}, miss {miss:.3} s per photo; layers8 {layers8:.2}, guess {guess:.2} s; F {f:.1}, T_A {t_a:.1}, T_B {t_b:.1} s; with every photo a search (hit_nb): F {wf:.1}, T_A {wt_a:.1}, T_B {wt_b:.1} s",
        profile.sample,
        load_avg()
    );
    c
}

/// Asserts the targets of the brief for `c`: `mac` is 40 / 300 / 300 s, else 120 / 300 / 300.
fn assert_budget(label: &str, c: &Costs, k: usize, mac: bool) {
    let (f, t_a, t_b) = c.models(k);
    let first = if mac { 40.0 } else { 120.0 };
    eprintln!("{label}: budget F <= {first}, T_A <= 300, T_B <= 300");
    assert!(f <= first, "{label}: F {f:.1} s");
    assert!(t_a <= 300.0, "{label}: T_A {t_a:.1} s");
    assert!(t_b <= 300.0, "{label}: T_B {t_b:.1} s");
}

/// The profiles to run: with `PUW_BUDGET=mac` the full one with the graphics engine, with
/// `PUW_BUDGET=windows` the light one on the processor, otherwise every row (full and light with
/// the engine as shipped, light on the processor alone). Each is (label, profile, prefer_gpu).
fn finding_profiles() -> (Vec<(&'static str, FindProfile, bool)>, Option<bool>) {
    match std::env::var("PUW_BUDGET").as_deref() {
        Ok("mac") => (
            vec![("full", FindProfile::full(), cfg!(target_os = "macos"))],
            Some(true),
        ),
        Ok("windows") => (
            vec![("light, processor only", FindProfile::light(), false)],
            Some(false),
        ),
        _ => (
            vec![
                ("full", FindProfile::full(), cfg!(target_os = "macos")),
                ("light", FindProfile::light(), cfg!(target_os = "macos")),
                ("light, processor only", FindProfile::light(), false),
            ],
            None,
        ),
    }
}

fn run_finding_costs(models: &Path, sc: &Scenario) {
    let (profiles, budget) = finding_profiles();
    let mut engines: HashMap<bool, (Engine, f64)> = HashMap::new();
    for (label, profile, gpu) in profiles {
        let (engine, load) = engines
            .entry(gpu)
            .or_insert_with(|| finder_engine(models, gpu));
        let c = finding_rows(label, engine, *load, &profile, sc);
        if let Some(mac) = budget {
            assert_budget(label, &c, profile.sample, mac);
        }
    }
}

/// Finding costs on the real set-a (8 photos, one fixed watermark) and set-b (one photo):
/// `prep`, `hit`, `moved`, `miss`, `guess`, `layers8`, `load` and the models `F`, `T_A`, `T_B` per
/// profile (see the plan). With `PUW_BUDGET=mac` the full profile must meet the Mac targets,
/// with `PUW_BUDGET=windows` the light profile on the processor alone the Windows ones; without
/// it everything is printed. Aggregates only. `PUW_MODELS_DIR=$PWD/models
/// PUW_REAL_DIR=$PWD/local/real cargo test -p puw-app --release --test timings real_finding_costs
/// -- --ignored --nocapture`.
#[test]
#[ignore = "acceptance run, needs models and local photos"]
fn real_finding_costs() {
    let Some(models) = common::models_dir() else {
        eprintln!("skipped: PUW_MODELS_DIR not set");
        return;
    };
    let Some(real) = std::env::var_os("PUW_REAL_DIR").map(PathBuf::from) else {
        eprintln!("skipped: PUW_REAL_DIR not set");
        return;
    };
    let a = photos_in(&real.join("set-a"));
    assert_eq!(a.len(), 8, "set-a has 8 photos");
    let b = photos_in(&real.join("set-b"));
    assert_eq!(b.len(), 1, "set-b has 1 photo");
    let sc = Scenario {
        set: a.clone(),
        set_drawing: Drawing {
            photo: None,
            mask: None,
        },
        moved_drawing: None,
        moved: Vec::new(),
        moved_set: Some((0.07, 0.05)),
        // The first guess of the real set covers about 95 % of the photo's height, so a shift
        // of 5 % of it takes the drawing out of the frame: the search runs in full and ends
        // not found, which is the cost this row measures.
        strict_moved: false,
        misses: vec![
            (
                Some(Drawing {
                    photo: Some(b[0].clone()),
                    mask: None,
                }),
                a.clone(),
            ),
            (None, b.clone()),
        ],
    };
    run_finding_costs(&models, &sc);
}

const SYNTH_W: u32 = 6000;
const SYNTH_H: u32 = 4000;

/// `img` upscaled to 24 MP (Triangle) and written to `path` as JPEG, quality 92.
fn write_24mp(img: &RgbImage, path: &Path) {
    let big = image::imageops::resize(img, SYNTH_W, SYNTH_H, image::imageops::FilterType::Triangle);
    let file = std::io::BufWriter::new(fs::File::create(path).unwrap());
    image::codecs::jpeg::JpegEncoder::new_with_quality(file, 92)
        .encode_image(&big)
        .unwrap();
}

fn upscaled_mask(m: &GrayImage) -> GrayImage {
    image::imageops::resize(m, SYNTH_W, SYNTH_H, image::imageops::FilterType::Nearest)
}

/// Synthetic 24 MP photos in `dir`: 8 of `fixed/marked`, 4 logo photos, 6 of `negative/marked`.
fn synth_scenario(dir: &Path) -> Scenario {
    let open = |p: PathBuf| image::open(p).unwrap().to_rgb8();
    let fixed: Vec<PathBuf> = (0..8)
        .map(|k| {
            let p = dir.join(format!("fixed-{k:02}.jpg"));
            write_24mp(
                &open(
                    common::synth("fixed")
                        .join("marked")
                        .join(format!("{k:02}.png")),
                ),
                &p,
            );
            p
        })
        .collect();
    let truth = image::open(common::synth("fixed").join("mask").join("00.png"))
        .unwrap()
        .to_luma8();
    let png = dir.join("png");
    let logos = common::logo_photos(&png, 4);
    let mut logo_paths = Vec::new();
    for (k, (p, _)) in logos.iter().enumerate() {
        let out = dir.join(format!("logo-{k:02}.jpg"));
        write_24mp(&open(p.clone()), &out);
        logo_paths.push(out);
    }
    let plain: Vec<PathBuf> = (0..6)
        .map(|k| {
            let p = dir.join(format!("plain-{k:02}.jpg"));
            write_24mp(
                &open(
                    common::synth("negative")
                        .join("marked")
                        .join(format!("{k:02}.png")),
                ),
                &p,
            );
            p
        })
        .collect();
    let (lw, lh) = logos[0].1.dimensions();
    let at = |k: usize| common::LOGO_AT[k % common::LOGO_AT.len()];
    let moved = (1..4)
        .map(|k| Moved {
            path: logo_paths[k].clone(),
            shift: (0.0, 0.0),
            expect: (
                (at(k).0 as f32 - at(0).0 as f32) / lw as f32,
                (at(k).1 as f32 - at(0).1 as f32) / lh as f32,
            ),
        })
        .collect();
    let sc = Scenario {
        set: fixed.clone(),
        set_drawing: Drawing {
            photo: Some(fixed[0].clone()),
            mask: Some(upscaled_mask(&truth)),
        },
        moved_drawing: Some(Drawing {
            photo: Some(logo_paths[0].clone()),
            mask: Some(upscaled_mask(&logos[0].1)),
        }),
        moved,
        moved_set: None,
        strict_moved: true,
        misses: vec![(None, plain)],
    };
    let _ = fs::remove_dir_all(&png);
    sc
}

/// Writes the 200-photo scenario B set into `dir` as 24 MP JPEGs, for timing the app by hand:
/// W1 the `fixed` text at its place on 100 photos made from the `clean` photos of every
/// synthetic set, W2 `ring_logo` at one place on 60, W3 `bars_logo` at a different place on each
/// of 30, and 10 with none. Nothing here comes from real photos.
fn write_scenario_b(dir: &Path) {
    fs::create_dir_all(dir).unwrap();
    let synth = common::synth_dir();
    let mut clean: Vec<PathBuf> = Vec::new();
    for set in ["fixed", "random", "styles", "negative"] {
        let mut v: Vec<PathBuf> = fs::read_dir(synth.join(set).join("clean"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == "png"))
            .collect();
        v.sort();
        clean.extend(v);
    }
    let base = |k: usize| -> RgbImage {
        let img = image::open(&clean[k % clean.len()]).unwrap().to_rgb8();
        image::imageops::resize(&img, 1536, 1024, image::imageops::FilterType::Triangle)
    };
    // The fixed set's text: what photo 00 shows over its clean version, inside its truth.
    let f = synth.join("fixed");
    let (marked, clean0, truth) = (
        image::open(f.join("marked").join("00.png"))
            .unwrap()
            .to_rgb8(),
        image::open(f.join("clean").join("00.png"))
            .unwrap()
            .to_rgb8(),
        image::open(f.join("mask").join("00.png"))
            .unwrap()
            .to_luma8(),
    );
    let ring = common::ring_logo();
    let bars = common::bars_logo();
    let blend = |img: &mut RgbImage, logo: &GrayImage, x: u32, y: u32| {
        for (lx, ly, p) in logo.enumerate_pixels() {
            if p.0[0] != 0 {
                for c in &mut img.get_pixel_mut(x + lx, y + ly).0 {
                    *c = (*c as f32 * 0.7 + 255.0 * 0.3).round() as u8;
                }
            }
        }
    };
    for k in 0..200usize {
        let mut img = base(k);
        let name = if k < 100 {
            for (x, y, t) in truth.enumerate_pixels() {
                if t.0[0] != 0 {
                    let (m, c) = (marked.get_pixel(x, y), clean0.get_pixel(x, y));
                    let p = img.get_pixel_mut(x, y);
                    for i in 0..3 {
                        p.0[i] =
                            (p.0[i] as i32 + m.0[i] as i32 - c.0[i] as i32).clamp(0, 255) as u8;
                    }
                }
            }
            format!("w1-{k:03}")
        } else if k < 160 {
            blend(&mut img, &ring, 1100, 800);
            format!("w2-{k:03}")
        } else if k < 190 {
            let j = (k - 160) as u32;
            blend(&mut img, &bars, 60 + (j * 97) % 1300, 40 + (j * 61) % 900);
            format!("w3-{k:03}")
        } else {
            format!("none-{k:03}")
        };
        write_24mp(&img, &dir.join(format!("{name}.jpg")));
    }
}

/// Finding costs on synthetic 24 MP photos (any machine): 8 of the fixed set, 4 logo photos
/// and 6 without a watermark, as JPEG in a temporary folder. `PUW_BUDGET=mac` asserts the Mac
/// targets with the full profile, `PUW_BUDGET=windows` the Windows ones with the light profile
/// on the processor alone; without it everything is printed. `PUW_SYNTH_SET=<folder>` also
/// writes the 200-photo scenario B set there. `PUW_MODELS_DIR=$PWD/models cargo test -p puw-app
/// --release --test timings synth_finding_costs -- --ignored --nocapture`.
#[test]
#[ignore = "timing run, needs models"]
fn synth_finding_costs() {
    let Some(models) = common::models_dir() else {
        eprintln!("skipped: PUW_MODELS_DIR not set");
        return;
    };
    if let Some(dir) = std::env::var_os("PUW_SYNTH_SET").map(PathBuf::from) {
        write_scenario_b(&dir);
        eprintln!("wrote the scenario B set to the folder given");
    }
    let tmp = tempfile::tempdir().unwrap();
    let sc = synth_scenario(tmp.path());
    run_finding_costs(&models, &sc);
}

/// The finding on the real set-a (8 photos, one fixed watermark) and set-b (one photo of another
/// size), with the models warm: one group holds every set-a photo, each `Found` or a yellow
/// check with its spot within 1 % of identity, and not the set-b photo; the first group comes
/// within 40 s. Prints the total time, the time to the first group, the rounds, the photos
/// prepared, and `F` and `T_B` of the finding costs with this run's round (its layers and first
/// guesses) in place of the modelled one; the other costs are the full Core ML row recorded by
/// `real_finding_costs` (`docs/notes/thresholds.md`, "Finding speed (Plan 2c)"). Aggregates only.
/// `PUW_MODELS_DIR=$PWD/models PUW_REAL_DIR=$PWD/local/real cargo test -p puw-app --release
/// --test timings real_finding_rounds -- --ignored --nocapture`.
#[test]
#[ignore = "acceptance run, needs models and local photos"]
fn real_finding_rounds() {
    let Some(models) = common::models_dir() else {
        eprintln!("skipped: PUW_MODELS_DIR not set");
        return;
    };
    let Some(real) = std::env::var_os("PUW_REAL_DIR").map(PathBuf::from) else {
        eprintln!("skipped: PUW_REAL_DIR not set");
        return;
    };
    let work = common::synth_dir()
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("local")
        .join("timing");
    let data = work.join("data-rounds");
    let _ = fs::remove_dir_all(&data);
    let c = core(&models, &work.join("coreml-cache"), &data, Detail::Best);
    // `PUW_PROCESSOR=1`: the segmenter on the processor (the stand-in for a PC without a usable
    // graphics card), with the full profile.
    let processor = std::env::var("PUW_PROCESSOR").is_ok_and(|v| v == "1");
    if processor {
        c.set_settings(Settings {
            prefer_gpu: false,
            ..c.settings()
        })
        .unwrap();
        c.set_find_profile(Some(puw_core::FindProfile::full()));
    }
    let a = photos_in(&real.join("set-a"));
    assert_eq!(a.len(), 8, "set-a has 8 photos");
    let b = photos_in(&real.join("set-b"));
    assert_eq!(b.len(), 1, "set-b has 1 photo");
    let mut all = a.clone();
    all.extend(b.iter().cloned());
    let ids = add(&c, &all);
    let (set_a, other) = (&ids[..a.len()], ids[a.len()]);
    // Warm: the models are loaded (and compiled into the cache) before the finding starts.
    c.ensure_models(
        &[ModelKind::Segmenter, ModelKind::Face],
        LoadPurpose::Finder,
        &|_| {},
    )
    .unwrap();

    let start = Instant::now();
    // Seconds from the start: the first and last `Reading` event of the first round, and the
    // first event with a group.
    let marks: Mutex<(Option<f64>, Option<f64>, Option<f64>)> = Mutex::new((None, None, None));
    let ev = |e: ProgressEvent| {
        let t = secs(start);
        let mut m = marks.lock().unwrap();
        match e {
            ProgressEvent::Reading { .. } if m.2.is_none() => {
                m.0.get_or_insert(t);
                m.1 = Some(t);
            }
            ProgressEvent::Finding { groups, .. } if !groups.is_empty() => {
                m.2.get_or_insert(t);
            }
            _ => {}
        }
    };
    let r = c.find_groups(&ev).unwrap();
    let total = secs(start);
    let (read_from, read_to, first) = *marks.lock().unwrap();
    let first = first.expect("a group was made");
    let (read_from, read_to) = (read_from.unwrap(), read_to.unwrap());
    let layers = read_to - read_from;
    let sample = puw_core::FindProfile::full().sample.min(ids.len());
    let guesses = first - read_to;
    eprintln!(
        "real_finding_rounds ({}, load average {}): total {total:.1} s, first group {first:.1} s, {r:?}, {} prepared for {} photos; round: layers {layers:.2} s over {} photos, {sample} first guesses {guesses:.2} s",
        if processor {
            "full, processor only"
        } else {
            "as shipped"
        },
        load_avg(),
        c.photos_prepared(),
        ids.len(),
        ids.len()
    );

    let board = c.board();
    let n = board.groups.len();
    let mut seen: Vec<u32> = board
        .groups
        .iter()
        .flat_map(|g| g.photos.iter().map(|p| p.id))
        .chain(board.not_grouped.iter().copied())
        .chain(board.still_looking.iter().copied())
        .chain(board.unreadable.iter().copied())
        .collect();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), ids.len(), "counts add up ({n} groups)");
    let g = board
        .groups
        .iter()
        .find(|g| g.photos.iter().any(|p| p.id == set_a[0]))
        .expect("set-a is in a group");
    let (fw, fh) = (g.frame.width, g.frame.height);
    for &id in set_a {
        let p = g
            .photos
            .iter()
            .find(|p| p.id == id)
            .expect("every set-a photo in the group");
        let (ew, eh) = c.edit_size(id).unwrap();
        assert_eq!((ew, eh), (fw, fh), "set-a photos share one size");
        let tol = 0.01 * ew.max(eh) as f32;
        assert!(!p.unsure, "a set-a photo with a \"?\"");
        assert!(
            p.spot.close_to(&puw_app::Spot::IDENTITY, (ew, eh), tol),
            "a set-a photo placed elsewhere"
        );
    }
    assert!(
        g.photos.iter().all(|p| p.id != other),
        "the set-b photo is in the set-a group"
    );
    let found = g.photos.iter().filter(|p| !p.likely).count();
    eprintln!(
        "set-a group: {} photos, {found} found, {} yellow checks; {} groups in all",
        g.photos.len(),
        g.likely,
        n
    );
    if !processor {
        assert!(first <= 40.0, "first group after {first:.1} s");
    }

    // F and T_B with this run's round: `layers8` from the layers of these 9 photos, `guess`
    // from its first guesses; the rest as `real_finding_costs` recorded them (full, Core ML; on
    // the processor its processor-only row).
    let (load, prep, hit, hit_nb, moved, miss) = if processor {
        (0.29, 0.064, 0.112, 2.22, 0.65, 0.057)
    } else {
        (0.94, 0.063, 0.193, 2.95, 1.33, 0.266)
    };
    let costs = Costs {
        load,
        prep,
        hit,
        hit_nb,
        moved,
        miss,
        layers8: layers,
        guess: guesses / sample as f64,
    };
    let (f, _, t_b) = costs.models(sample);
    eprintln!("with this round: F {f:.1} s, T_B {t_b:.1} s");
}

/// The app-level finding on the 200-photo synthetic set that `synth_finding_costs` writes with
/// `PUW_SYNTH_SET=<folder>` (100 photos of one text, 60 of a ring, 30 of bars, 10 without a
/// watermark; 24 MP JPEG): time to the first group, total, rounds and group sizes. By default
/// the segmenter runs on the processor with the light profile, the proxy for a PC without a
/// graphics card (targets: first group 120 s, all 300 s); `PUW_FIND=shipped` runs it as the
/// app would on this machine (Mac targets: 40 s, 300 s). Aggregates only.
/// `PUW_MODELS_DIR=$PWD/models PUW_SYNTH_SET=<folder> cargo test -p puw-app --release --test
/// timings synth_set_finding -- --ignored --nocapture`.
#[test]
#[ignore = "timing run, needs models and the synthetic set"]
fn synth_set_finding() {
    let Some(models) = common::models_dir() else {
        eprintln!("skipped: PUW_MODELS_DIR not set");
        return;
    };
    let Some(set) = std::env::var_os("PUW_SYNTH_SET").map(PathBuf::from) else {
        eprintln!("skipped: PUW_SYNTH_SET not set");
        return;
    };
    let shipped = std::env::var("PUW_FIND").is_ok_and(|v| v == "shipped");
    let work = common::synth_dir()
        .parent()
        .and_then(Path::parent)
        .unwrap()
        .join("local")
        .join("timing");
    let data = work.join("data-synth-set");
    let _ = fs::remove_dir_all(&data);
    let c = core(&models, &work.join("coreml-cache"), &data, Detail::Best);
    if !shipped {
        c.set_settings(Settings {
            prefer_gpu: false,
            ..c.settings()
        })
        .unwrap();
    }
    let photos = photos_in(&set);
    let ids = add(&c, &photos);
    // Warm: the models are loaded before the clock starts (the first-ever load is not counted).
    c.ensure_models(
        &[ModelKind::Segmenter, ModelKind::Face],
        LoadPurpose::Finder,
        &|_| {},
    )
    .unwrap();
    let start = Instant::now();
    let first: Mutex<Option<f64>> = Mutex::new(None);
    let ev = |e: ProgressEvent| {
        if let ProgressEvent::Finding { groups, .. } = e
            && !groups.is_empty()
        {
            first.lock().unwrap().get_or_insert(secs(start));
        }
    };
    let r = c.find_groups(&ev).unwrap();
    let total = secs(start);
    let first = first.lock().unwrap().expect("a group was made");
    let b = c.board();
    let mut sizes: Vec<usize> = b.groups.iter().map(|g| g.photos.len()).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    eprintln!(
        "synth_set_finding ({}, load average {}): {} photos, first group {first:.1} s, total {total:.1} s, {r:?}; {} groups {sizes:?}, {} not grouped, {} \"?\"",
        if shipped {
            "as shipped"
        } else {
            "light, processor only"
        },
        load_avg(),
        ids.len(),
        b.groups.len(),
        b.not_grouped.len(),
        b.unsure
    );
    // Which watermark each group holds: the synthetic file names start with the watermark.
    let class = |id: u32| -> &str {
        let i = ids.iter().position(|&x| x == id).unwrap();
        let name = photos[i].file_name().unwrap().to_str().unwrap();
        name.split('-').next().unwrap()
    };
    let count = |list: &mut dyn Iterator<Item = u32>| -> String {
        let mut by: std::collections::BTreeMap<&str, usize> = Default::default();
        for id in list {
            *by.entry(class(id)).or_default() += 1;
        }
        by.iter()
            .map(|(k, v)| format!("{k} {v}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    for g in &b.groups {
        let unsure = g.photos.iter().filter(|p| p.unsure).count();
        eprintln!(
            "  group {}: {} ({} \"?\")",
            g.number,
            count(&mut g.photos.iter().map(|p| p.id)),
            unsure
        );
    }
    eprintln!(
        "  not grouped: {}",
        count(&mut b.not_grouped.iter().copied())
    );
}
