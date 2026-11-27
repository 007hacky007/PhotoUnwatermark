//! The finding runs in the background while the person works on the board: `find_groups_with`
//! runs on a thread (with each photo's truth as its first guess, no model) and the test acts
//! from its own thread or from the event callback.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Mutex, atomic::AtomicU32};
use std::time::{Duration, Instant};

use common::{
    Calls, add_clean, add_synth, assert_board_counts, assert_counts, board_photo, fixture,
    group_of, group_sets, mixed_set, noop, rect_area, synth_truth, truth_guess,
};
use puw_app::{AppError, BoardState, MoveTo, ProgressEvent, Spot, user_message};
use puw_core::{LoadedPhoto, MatchImage, SetLayers};

/// A first guess that stops on the call for which `hold(id)` is true (once): it says so on the
/// returned receiver and waits until the returned sender sends.
struct Gate {
    held: mpsc::Sender<u32>,
    go: Mutex<mpsc::Receiver<()>>,
    done: AtomicBool,
}

fn gate() -> (Gate, mpsc::Receiver<u32>, mpsc::Sender<()>) {
    let (held, on_hold) = mpsc::channel();
    let (release, go) = mpsc::channel();
    let g = Gate {
        held,
        go: Mutex::new(go),
        done: AtomicBool::new(false),
    };
    (g, on_hold, release)
}

impl Gate {
    fn wait_if(&self, id: u32, hold: bool) {
        if hold && !self.done.swap(true, Ordering::Relaxed) {
            self.held.send(id).unwrap();
            self.go.lock().unwrap().recv().unwrap();
        }
    }
}

fn finding_event(e: &ProgressEvent) -> Option<(f32, usize, u32, u64)> {
    match e {
        ProgressEvent::Finding {
            fraction,
            groups,
            left,
            revision,
        } => Some((*fraction, groups.len(), *left, *revision)),
        _ => None,
    }
}

#[test]
fn first_group_event_arrives_before_the_end() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    let core = &f.core;
    let seen: Mutex<Option<(u32, BoardState)>> = Mutex::new(None);
    let ev = |e: ProgressEvent| {
        if let Some((_, groups, left, _)) = finding_event(&e)
            && groups > 0
        {
            let mut s = seen.lock().unwrap();
            if s.is_none() {
                *s = Some((left, core.board()));
            }
        }
    };
    let calls = Calls::default();
    let returned = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            core.find_groups_with(&ev, &truth_guess(&calls)).unwrap();
            returned.store(true, Ordering::Relaxed);
        });
    });
    assert!(returned.load(Ordering::Relaxed));
    let (left, b) = seen.lock().unwrap().take().expect("an event with a group");
    assert!(left > 0, "{left}");
    assert!(b.finding);
    assert_eq!(b.groups.len(), 1);
    let frame = calls.lock().unwrap()[0];
    assert_eq!(group_of(&b, frame), Some(b.groups[0].number), "{b:?}");
}

#[test]
fn board_calls_run_alongside_finding() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let core = &f.core;
    let (g, on_hold, release) = gate();
    let calls = Calls::default();
    let truth = truth_guess(&calls);
    // Held at the second round's first guess, once both groups are made.
    let guess = |id: u32, photo: &LoadedPhoto, layers: &SetLayers| {
        g.wait_if(id, m.plain.contains(&id));
        truth(id, photo, layers)
    };
    std::thread::scope(|s| {
        let finding = s.spawn(|| core.find_groups_with(&noop, &guess));
        on_hold.recv_timeout(Duration::from_secs(60)).unwrap();
        let b = core.board();
        assert!(b.finding);
        let gf = group_of(&b, m.fixed[0]).unwrap();
        let gl = group_of(&b, m.logos[0]).unwrap();
        core.move_photos(&m.logos[..1], MoveTo::Group(gf)).unwrap();
        core.put_shape(gl, 1024, 683, rect_area(1024, 683, 50, 50, 200, 120))
            .unwrap();
        core.set_spot(gf, m.fixed[1], Spot::shift(2.0, 1.0))
            .unwrap();
        core.show_photo(m.fixed[2]).unwrap();
        core.set_picked(&m.fixed[3..4], false).unwrap();
        core.set_current(Some(gl)).unwrap();
        assert!(core.board().finding);
        release.send(()).unwrap();
        assert!(!finding.join().unwrap().unwrap().stopped);
    });
    let b = core.board();
    assert_eq!(
        group_of(&b, m.logos[0]),
        Some(group_of(&b, m.fixed[0]).unwrap())
    );
    assert!(!board_photo(&b, m.fixed[3]).unwrap().picked);
    assert_counts(core);
}

#[test]
fn board_calls_do_not_wait_for_a_matching_pass() {
    let f = fixture(None);
    let names: Vec<String> = (0..12).map(|k| format!("{k:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    // In this order the first sample holds `fixed/07` and `random/09`: a pass over the rest.
    add_synth(&f.core, "fixed", &refs[..8]);
    add_synth(&f.core, "random", &refs);
    let styles: Vec<String> = std::fs::read_dir(common::synth("styles").join("marked"))
        .unwrap()
        .map(|e| {
            e.unwrap()
                .path()
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let mut styles = styles;
    styles.sort();
    let styles: Vec<&str> = styles.iter().map(String::as_str).collect();
    add_synth(&f.core, "styles", &styles);
    add_synth(&f.core, "negative", &refs[..6]);
    add_clean(&f.core, "random", &refs[..9]);
    assert_eq!(f.core.photos().len(), 40);
    let core = &f.core;
    // One photo's match: the fixed drawing searched for on a photo without it.
    let one_match = {
        let img = image::open(common::synth("fixed").join("marked").join("00.png"))
            .unwrap()
            .to_rgb8();
        let t = puw_core::build_template(&img, &synth_truth("fixed", "00"));
        let other = image::open(common::synth("random").join("clean").join("05.png"))
            .unwrap()
            .to_rgb8();
        let prepared = MatchImage::new(&other);
        (0..3)
            .map(|_| {
                let t0 = Instant::now();
                puw_core::match_in(&t, None, &prepared, &AtomicBool::new(false));
                t0.elapsed()
            })
            .min()
            .unwrap()
    };
    // Each event takes a little while, so the pass lasts long enough to be watched.
    let ev = |e: ProgressEvent| {
        if finding_event(&e).is_some() {
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    let calls = Calls::default();
    let over = AtomicBool::new(false);
    let mut lefts = Vec::new();
    let mut slowest = Duration::ZERO;
    std::thread::scope(|s| {
        let finding = s.spawn(|| {
            let r = core.find_groups_with(&ev, &truth_guess(&calls));
            over.store(true, Ordering::Relaxed);
            r
        });
        while !over.load(Ordering::Relaxed) {
            let t = Instant::now();
            let b = core.board();
            slowest = slowest.max(t.elapsed());
            if b.finding {
                lefts.push(b.still_looking.len());
            }
        }
        finding.join().unwrap().unwrap();
    });
    assert!(slowest < Duration::from_millis(500), "{slowest:?}");
    let hold = core.longest_session_hold();
    assert!(hold < one_match, "held {hold:?}, one match {one_match:?}");
    let (first, last) = (lefts[0], *lefts.last().unwrap());
    assert!(
        lefts.iter().any(|&l| l < first && l > last),
        "{first} .. {last}: {} calls",
        lefts.len()
    );
    eprintln!(
        "board() slowest {slowest:?} over {} calls; longest store {hold:?}, one match {one_match:?}",
        lefts.len()
    );
}

#[test]
fn a_drop_during_finding_wins() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let core = &f.core;
    let calls = Calls::default();
    let done: Mutex<Option<(u32, u32, u32)>> = Mutex::new(None);
    let ev = |e: ProgressEvent| {
        if finding_event(&e).is_none() || done.lock().unwrap().is_some() {
            return;
        }
        let b = core.board();
        let Some(frame) = calls.lock().unwrap().first().copied() else {
            return;
        };
        let Some(g1) = group_of(&b, frame) else {
            return;
        };
        let group = b.groups.iter().find(|g| g.number == g1).unwrap();
        let mut others: Vec<_> = group.photos.iter().filter(|p| p.id != frame).collect();
        others.sort_by_key(|p| !p.unsure);
        let Some(out) = others.first().map(|p| p.id) else {
            return;
        };
        let Some(&logo) = m.logos.iter().find(|id| b.still_looking.contains(id)) else {
            return;
        };
        core.move_photos(&[logo], MoveTo::Group(g1)).unwrap();
        core.move_photos(&[out], MoveTo::NotGrouped).unwrap();
        *done.lock().unwrap() = Some((g1, logo, out));
    };
    core.find_groups_with(&ev, &truth_guess(&calls)).unwrap();
    let (g1, logo, out) = done.lock().unwrap().expect("acted during the run");
    let b = core.board();
    assert_eq!(group_of(&b, logo), Some(g1), "{:?}", group_sets(&b));
    assert!(b.not_grouped.contains(&out), "{:?}", group_sets(&b));
    // The other logos still make their own group.
    let other_logos: Vec<u32> = m.logos.iter().copied().filter(|&id| id != logo).collect();
    let gl = group_of(&b, other_logos[0]).unwrap();
    assert!(other_logos.iter().all(|&id| group_of(&b, id) == Some(gl)));
    assert_counts(core);
}

#[test]
fn settling_during_finding_wins() {
    let f = fixture(None);
    let names: Vec<String> = (0..12).map(|k| format!("{k:02}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    add_synth(&f.core, "fixed", &refs[..8]);
    add_synth(&f.core, "random", &refs);
    let core = &f.core;
    let settled: Mutex<Option<(u32, u32, Spot)>> = Mutex::new(None);
    let ev = |e: ProgressEvent| {
        if finding_event(&e).is_none() || settled.lock().unwrap().is_some() {
            return;
        }
        let b = core.board();
        let found = b.groups.iter().find_map(|g| {
            g.photos
                .iter()
                .find(|p| p.unsure)
                .map(|p| (g.number, p.id, p.spot))
        });
        if let Some((g, id, spot)) = found {
            core.show_photo(id).unwrap();
            *settled.lock().unwrap() = Some((g, id, spot));
        }
    };
    core.find_groups_with(&ev, &truth_guess(&Calls::default()))
        .unwrap();
    let (g, id, spot) = settled.lock().unwrap().expect("a \"?\" during the run");
    let b = core.board();
    assert_eq!(group_of(&b, id), Some(g));
    let p = board_photo(&b, id).unwrap();
    assert_eq!(p.spot, spot);
    assert!(!p.unsure && !p.likely, "{p:?}");
    assert!(core.owned_for_tests().contains(&id));
    assert_counts(core);
}

#[test]
fn finding_never_changes_a_shape() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    mixed_set(&f.core, dir.path());
    let core = &f.core;
    let painted: Mutex<Option<(u32, Vec<u8>)>> = Mutex::new(None);
    let ev = |e: ProgressEvent| {
        let Some((_, groups, _, _)) = finding_event(&e) else {
            return;
        };
        if groups == 0 || painted.lock().unwrap().is_some() {
            return;
        }
        let b = core.board();
        let g = &b.groups[0];
        let (w, h) = (g.frame.width, g.frame.height);
        let bytes = rect_area(w, h, 30, 40, 300, 90);
        core.put_shape(g.number, w, h, bytes.clone()).unwrap();
        *painted.lock().unwrap() = Some((g.number, bytes));
    };
    core.find_groups_with(&ev, &truth_guess(&Calls::default()))
        .unwrap();
    let (n, bytes) = painted
        .lock()
        .unwrap()
        .take()
        .expect("painted during the run");
    assert_eq!(core.group_shape(n).unwrap(), bytes);
    // The pass kept the template it started with: the fixed photos still joined.
    assert_eq!(core.board().groups[0].photos.len(), 8);
    assert_counts(core);
}

#[test]
fn undo_never_undoes_finding() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let core = &f.core;
    let dropped: Mutex<Option<(u32, u32)>> = Mutex::new(None);
    let ev = |e: ProgressEvent| {
        let Some((_, groups, _, _)) = finding_event(&e) else {
            return;
        };
        if groups == 0 || dropped.lock().unwrap().is_some() {
            return;
        }
        let b = core.board();
        let g1 = b.groups[0].number;
        let Some(&logo) = m.logos.iter().find(|id| b.still_looking.contains(id)) else {
            return;
        };
        core.move_photos(&[logo], MoveTo::Group(g1)).unwrap();
        *dropped.lock().unwrap() = Some((g1, logo));
    };
    core.find_groups_with(&ev, &truth_guess(&Calls::default()))
        .unwrap();
    let (g1, logo) = dropped.lock().unwrap().expect("dropped during the run");
    let before = core.board();
    let in_g1 = before.groups[0].photos.len();
    assert!(
        in_g1 >= 9,
        "finding joined photos after the drop: {:?}",
        group_sets(&before)
    );
    assert!(core.undo_move().unwrap());
    let after = core.board();
    assert!(after.not_grouped.contains(&logo));
    assert_eq!(after.groups[0].number, g1);
    assert_eq!(after.groups[0].photos.len(), in_g1 - 1);
    assert_eq!(
        group_sets(&after)[1..],
        group_sets(&before)[1..],
        "the other groups stay"
    );
    assert!(!core.undo_move().unwrap(), "nothing else to undo");
    assert_counts(core);
}

#[test]
fn other_jobs_wait_while_finding() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let core = &f.core;
    let (g, on_hold, release) = gate();
    let calls = Calls::default();
    let truth = truth_guess(&calls);
    let guess = |id: u32, photo: &LoadedPhoto, layers: &SetLayers| {
        g.wait_if(id, true);
        truth(id, photo, layers)
    };
    let id = m.fixed[0];
    let refused = |r: Result<(), AppError>| match r {
        Err(e @ AppError::FindingRuns) => {
            assert_eq!(user_message(&e), "Waiting for the search to finish.");
        }
        other => panic!("not refused: {other:?}"),
    };
    std::thread::scope(|s| {
        let finding = s.spawn(|| core.find_groups_with(&noop, &guess));
        on_hold.recv_timeout(Duration::from_secs(60)).unwrap();
        refused(core.look_for_more(1, &noop).map(|_| ()));
        refused(core.preview(id, &noop));
        refused(core.add_paths(&[]).map(|_| ()));
        refused(core.remove_photo(id));
        refused(core.clear_board());
        assert!(core.board().finding);
        release.send(()).unwrap();
        finding.join().unwrap().unwrap();
    });
    let not_refused = |r: Result<(), AppError>| {
        assert!(!matches!(r, Err(AppError::FindingRuns)), "{r:?}");
    };
    not_refused(core.look_for_more(1, &noop).map(|_| ()));
    not_refused(core.preview(id, &noop));
    not_refused(core.add_paths(&[]).map(|_| ()));
    not_refused(core.remove_photo(id));
    not_refused(core.clear_board());
}

#[test]
fn still_looking_until_the_end() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let core = &f.core;
    let n = core.photos().len();
    let events = AtomicU32::new(0);
    let ev = |e: ProgressEvent| {
        let Some((_, _, left, revision)) = finding_event(&e) else {
            return;
        };
        events.fetch_add(1, Ordering::Relaxed);
        let b = core.board();
        assert!(revision <= b.revision);
        assert_board_counts(&b, n);
        if b.finding {
            // Every photo is new: those in no group are still looked at, none is Not grouped.
            assert!(b.not_grouped.is_empty(), "{b:?}");
            // The board is the event's or newer, and nothing goes back to still looking.
            assert!(b.still_looking.len() as u32 <= left, "{left}: {b:?}");
        } else {
            assert!(b.still_looking.is_empty());
        }
    };
    core.find_groups_with(&ev, &truth_guess(&Calls::default()))
        .unwrap();
    assert!(events.load(Ordering::Relaxed) > 2);
    let b = core.board();
    assert!(b.still_looking.is_empty());
    let mut ng = b.not_grouped.clone();
    ng.sort_unstable();
    assert_eq!(ng, m.plain);
    assert_counts(core);
}

#[test]
fn an_emptied_group_gets_no_more_photos() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let core = &f.core;
    let emptied: Mutex<Option<(u32, Vec<u32>)>> = Mutex::new(None);
    let ev = |e: ProgressEvent| {
        let Some((_, groups, _, _)) = finding_event(&e) else {
            return;
        };
        if groups == 0 || emptied.lock().unwrap().is_some() {
            return;
        }
        // The first group, while its pass has not stored much yet: every photo dragged out.
        let b = core.board();
        let g = &b.groups[0];
        let ids: Vec<u32> = g.photos.iter().map(|p| p.id).collect();
        core.move_photos(&ids, MoveTo::NotGrouped).unwrap();
        *emptied.lock().unwrap() = Some((g.number, ids));
    };
    core.find_groups_with(&ev, &truth_guess(&Calls::default()))
        .unwrap();
    let (g, ids) = emptied
        .lock()
        .unwrap()
        .take()
        .expect("emptied during the run");
    let b = core.board();
    assert!(
        b.groups
            .iter()
            .all(|x| x.number != g || x.photos.is_empty()),
        "{:?}",
        group_sets(&b)
    );
    for id in ids {
        assert!(b.not_grouped.contains(&id));
    }
    // Its watermark's other photos were not put back into it; they are left alone or sorted
    // by a later drawing.
    assert!(m.fixed.iter().all(|&id| group_of(&b, id) != Some(g)));
    assert_counts(core);
}

#[test]
fn clean_save_group_and_saved_shape_wait_while_finding() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let m = mixed_set(&f.core, dir.path());
    let core = &f.core;
    // The run after the finding must not write next to the synthetic photos.
    let out = tempfile::tempdir().unwrap();
    core.set_output_override(Some(out.path().to_path_buf()));
    let (g, on_hold, release) = gate();
    let calls = Calls::default();
    let truth = truth_guess(&calls);
    let guess = |id: u32, photo: &LoadedPhoto, layers: &SetLayers| {
        g.wait_if(id, true);
        truth(id, photo, layers)
    };
    let refused = |r: Result<(), AppError>| {
        assert!(matches!(r, Err(AppError::FindingRuns)), "{r:?}");
    };
    std::thread::scope(|s| {
        let finding = s.spawn(|| core.find_groups_with(&noop, &guess));
        on_hold.recv_timeout(Duration::from_secs(60)).unwrap();
        refused(core.clean(&noop).map(|_| ()));
        refused(core.save_group(1, "x").map(|_| ()));
        refused(core.saved_shape("x").map(|_| ()));
        // The pictures are plain calls: they answer.
        assert!(core.board_image(m.fixed[0]).is_ok());
        assert!(!matches!(core.shape_picture(1), Err(AppError::FindingRuns)));
        release.send(()).unwrap();
        finding.join().unwrap().unwrap();
    });
    assert!(!matches!(core.clean(&noop), Err(AppError::FindingRuns)));
    assert!(!matches!(
        core.save_group(1, "x"),
        Err(AppError::FindingRuns)
    ));
    assert!(!matches!(core.saved_shape("x"), Err(AppError::FindingRuns)));
}
