//! The groups board in the session: groups, members, spots, undo and picks. No model is needed.

mod common;

use std::collections::HashSet;
use std::path::PathBuf;

use common::{add_synth, fixture, rect_area};
use puw_app::images::jpeg;
use puw_app::{AppCore, BoardPhoto, BoardState, MoveTo, Spot};

/// Group photos, `not_grouped`, `still_looking` and `unreadable` are all the photos, each once.
fn assert_counts(core: &AppCore) {
    let b = core.board();
    let mut seen: Vec<u32> = b
        .groups
        .iter()
        .flat_map(|g| g.photos.iter().map(|p| p.id))
        .chain(b.not_grouped.iter().copied())
        .chain(b.still_looking.iter().copied())
        .chain(b.unreadable.iter().copied())
        .collect();
    assert_eq!(seen.len(), core.photos().len(), "{b:?}");
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), core.photos().len(), "an id twice: {b:?}");
}

fn photo(core: &AppCore, id: u32) -> Option<(u32, BoardPhoto)> {
    core.board().groups.iter().find_map(|g| {
        g.photos
            .iter()
            .find(|p| p.id == id)
            .map(|p| (g.number, p.clone()))
    })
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

/// Fixed photos 00..07 (1536 x 1024).
fn fixed(core: &AppCore) -> Vec<u32> {
    add_synth(
        core,
        "fixed",
        &["00", "01", "02", "03", "04", "05", "06", "07"],
    )
}

fn new_group(core: &AppCore, ids: &[u32]) -> u32 {
    core.move_photos(ids, MoveTo::NewGroup).unwrap().unwrap()
}

fn rect_shape(core: &AppCore, group: u32) {
    let (w, h) = (1536, 1024);
    core.put_shape(group, w, h, rect_area(w, h, 600, 400, 800, 460))
        .unwrap();
}

fn snapshot(b: &BoardState) -> String {
    format!(
        "{:?}",
        (&b.groups, &b.not_grouped, &b.unsure, &b.no_drawing)
    )
}

#[test]
fn new_group_from_a_drop() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    assert_eq!(f.core.board().not_grouped, ids);
    let n = f.core.move_photos(&ids[..2], MoveTo::NewGroup).unwrap();
    assert_eq!(n, Some(1));
    assert_counts(&f.core);
    let b = f.core.board();
    assert_eq!(b.current, Some(1));
    assert_eq!(b.no_drawing, vec![1]);
    let (g, p0) = photo(&f.core, ids[0]).unwrap();
    assert_eq!(g, 1);
    assert!(!p0.unsure && near(&p0.spot, &Spot::IDENTITY, 1e-6));
    let (_, p1) = photo(&f.core, ids[1]).unwrap();
    assert!(p1.unsure && !p1.likely);
    assert_eq!(b.unsure, 1);
    assert!(b.can_undo);
}

#[test]
fn numbers_are_never_reused() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    assert_eq!(new_group(&f.core, &ids[..1]), 1);
    f.core.move_photos(&ids[..1], MoveTo::NotGrouped).unwrap();
    f.core.set_current(None).unwrap();
    assert_counts(&f.core);
    assert!(f.core.board().groups.is_empty());
    assert_eq!(new_group(&f.core, &ids[..1]), 2);
    assert_eq!(f.core.board().groups[0].number, 2);
}

#[test]
fn empty_current_group_stays_listed() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..1]);
    f.core.move_photos(&ids[..1], MoveTo::NotGrouped).unwrap();
    f.core.set_current(Some(1)).unwrap();
    let b = f.core.board();
    assert_eq!(b.groups.len(), 1);
    assert!(b.groups[0].photos.is_empty());
    assert!(b.no_drawing.is_empty());
    f.core.set_current(None).unwrap();
    assert!(f.core.board().groups.is_empty());
    assert!(f.core.set_current(Some(9)).is_err());
}

#[test]
fn drop_onto_its_own_group_settles_it() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..2]);
    f.core.set_spot(1, ids[1], Spot::shift(5.0, 0.0)).unwrap();
    f.core.move_photos(&ids[1..2], MoveTo::Group(1)).unwrap();
    let (_, p) = photo(&f.core, ids[1]).unwrap();
    assert!(!p.unsure);
    assert!(near(&p.spot, &Spot::shift(5.0, 0.0), 1e-3));
    assert_eq!(f.core.board().unsure, 0);
}

/// A move that changes nothing pushes no undo step, so Undo never does nothing once.
#[test]
fn moves_that_change_nothing_are_no_undo_step() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    f.core.move_photos(&[], MoveTo::NotGrouped).unwrap();
    f.core.move_photos(&ids[5..6], MoveTo::NotGrouped).unwrap();
    assert!(!f.core.board().can_undo);
    new_group(&f.core, &ids[..2]);
    assert!(f.core.undo_move().unwrap());
    assert!(!f.core.board().can_undo);
    new_group(&f.core, &ids[..2]);
    let steps = || std::iter::from_fn(|| f.core.undo_move().unwrap().then_some(())).count();
    let g = f.core.board().groups[0].number;
    // Dropped where matching did not find it: a "?" until it is looked at.
    f.core.show_photo(ids[1]).unwrap();
    // Dropped onto its own row with no "?", a move by nothing, a spot set to where it is.
    f.core.move_photos(&ids[1..2], MoveTo::Group(g)).unwrap();
    f.core.move_all(g, Spot::IDENTITY).unwrap();
    f.core.set_spot(g, ids[1], Spot::IDENTITY).unwrap();
    f.core.reset_spot(g, ids[1]).unwrap();
    assert_eq!(steps(), 1, "only the new group");
    // A "?" settled by a drop onto its own row is a step: Undo brings the "?" back.
    let g = new_group(&f.core, &ids[..1]);
    f.core
        .place_for_tests(ids[2], g, Spot::shift(30.0, 0.0), true);
    assert!(photo(&f.core, ids[2]).unwrap().1.unsure);
    f.core.move_photos(&ids[2..3], MoveTo::Group(g)).unwrap();
    assert!(!photo(&f.core, ids[2]).unwrap().1.unsure);
    assert!(f.core.undo_move().unwrap());
    assert!(photo(&f.core, ids[2]).unwrap().1.unsure);
    // A step whose only photo left the list goes with it.
    f.core.move_photos(&ids[6..7], MoveTo::Group(g)).unwrap();
    assert!(f.core.undo_move().unwrap());
    f.core.move_photos(&ids[6..7], MoveTo::Group(g)).unwrap();
    f.core.remove_photo(ids[6]).unwrap();
    assert_eq!(steps(), 1, "only the new group");
    assert!(!f.core.board().can_undo);
    assert_counts(&f.core);
}

#[test]
fn drop_back_uses_the_found_spot() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..1]);
    f.core
        .place_for_tests(ids[1], 1, Spot::shift(30.0, 0.0), true);
    assert!(photo(&f.core, ids[1]).unwrap().1.unsure);
    f.core.move_photos(&ids[1..2], MoveTo::NotGrouped).unwrap();
    assert_counts(&f.core);
    assert!(photo(&f.core, ids[1]).is_none());
    f.core.move_photos(&ids[1..2], MoveTo::Group(1)).unwrap();
    let (_, p) = photo(&f.core, ids[1]).unwrap();
    assert!(!p.unsure && !p.likely);
    assert!(near(&p.spot, &Spot::shift(30.0, 0.0), 1e-3));
}

#[test]
fn drop_scales_the_reference_spot() {
    let f = fixture(None);
    let r = add_synth(&f.core, "random", &["00", "01"]);
    let same = add_synth(&f.core, "fixed", &["00"]);
    let n = new_group(&f.core, &r[..1]);
    f.core
        .put_shape(n, 1536, 1024, rect_area(1536, 1024, 300, 200, 500, 260))
        .unwrap();
    f.core.move_photos(&r[1..], MoveTo::Group(n)).unwrap();
    f.core.move_photos(&same, MoveTo::Group(n)).unwrap();
    assert_counts(&f.core);
    // The photo of another size: the shape's centre (400, 230) lands at the same relative place.
    let (_, p) = photo(&f.core, r[1]).unwrap();
    assert!(p.unsure);
    assert!((p.spot.a - 2.0 / 3.0).abs() < 1e-3 && (p.spot.e - 2.0 / 3.0).abs() < 1e-3);
    let (x, y) = p.spot.apply(400.0, 230.0);
    assert!((x - 400.0 * 1024.0 / 1536.0).abs() < 1.0, "{x}");
    assert!((y - 230.0 * 1536.0 / 1024.0).abs() < 1.0, "{y}");
    // The photo of the frame's size gets the frame photo's spot exactly.
    let (_, q) = photo(&f.core, same[0]).unwrap();
    assert_eq!(q.spot, Spot::IDENTITY);
}

#[test]
fn painting_never_resorts() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..3]);
    f.core
        .place_for_tests(ids[3], 1, Spot::shift(200.0, 0.0), true);
    let before = f.core.board();
    rect_shape(&f.core, 1);
    let after = f.core.board();
    assert!(after.revision > before.revision);
    assert_eq!(after.groups[0].photos, before.groups[0].photos);
    assert_eq!(after.not_grouped, before.not_grouped);
    assert_eq!(after.unsure, before.unsure);
    assert_eq!(before.no_drawing, vec![1]);
    assert!(after.no_drawing.is_empty());
    assert_eq!((after.unsure, after.not_grouped.len()), (3, 4));
}

#[test]
fn shape_reads_back_as_sent() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    let n = new_group(&f.core, &ids[..1]);
    let mut sent = rect_area(1536, 1024, 10, 10, 90, 40);
    sent[0] = 7;
    f.core.put_shape(n, 1536, 1024, sent.clone()).unwrap();
    let back = f.core.group_shape(n).unwrap();
    sent[0] = 255;
    assert_eq!(back, sent);
    assert!(f.core.put_shape(n, 100, 100, vec![0; 10_000]).is_err());
    assert!(f.core.put_shape(n, 1536, 1024, vec![0; 5]).is_err());
    assert!(f.core.group_shape(9).is_err());
}

#[test]
fn move_on_this_photo_and_put_back() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..2]);
    assert!(!photo(&f.core, ids[1]).unwrap().1.moved);
    f.core.set_spot(1, ids[1], Spot::shift(40.0, 5.0)).unwrap();
    let (_, p) = photo(&f.core, ids[1]).unwrap();
    assert!(p.moved && near(&p.spot, &Spot::shift(40.0, 5.0), 1e-3));
    f.core.reset_spot(1, ids[1]).unwrap();
    let (_, p) = photo(&f.core, ids[1]).unwrap();
    assert!(!p.moved && near(&p.spot, &Spot::IDENTITY, 1e-6));
    assert!(f.core.set_spot(1, ids[5], Spot::IDENTITY).is_err());
}

#[test]
fn move_on_all_photos_is_relative() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..2]);
    f.core.set_spot(1, ids[1], Spot::scale(2.0, 2.0)).unwrap();
    f.core.move_all(1, Spot::shift(10.0, 0.0)).unwrap();
    let (_, a) = photo(&f.core, ids[0]).unwrap();
    let (_, b) = photo(&f.core, ids[1]).unwrap();
    assert!(near(&a.spot, &Spot::shift(10.0, 0.0), 1e-3), "{:?}", a.spot);
    let want = Spot::shift(10.0, 0.0).then(&Spot::scale(2.0, 2.0));
    assert!(near(&b.spot, &want, 1e-3), "{:?}", b.spot);
}

#[test]
fn undo_restores_moves() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    assert!(!f.core.board().can_undo);
    let first = snapshot(&f.core.board());
    new_group(&f.core, &ids[..2]);
    let after_drop = snapshot(&f.core.board());
    f.core.set_spot(1, ids[1], Spot::shift(9.0, 0.0)).unwrap();
    let after_set = snapshot(&f.core.board());
    f.core.move_all(1, Spot::shift(3.0, 0.0)).unwrap();
    assert!(f.core.undo_move().unwrap());
    assert_eq!(snapshot(&f.core.board()), after_set);
    assert!(f.core.undo_move().unwrap());
    assert_eq!(snapshot(&f.core.board()), after_drop);
    assert!(f.core.undo_move().unwrap());
    assert_eq!(snapshot(&f.core.board()), first);
    assert_eq!(f.core.board().current, None);
    assert!(f.core.board().groups.is_empty());
    assert!(!f.core.board().can_undo);
    assert!(!f.core.undo_move().unwrap());
    assert_counts(&f.core);
    // Numbers are still never reused.
    assert_eq!(new_group(&f.core, &ids[..1]), 2);
}

#[test]
fn undo_touches_only_the_persons_photos() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..1]);
    f.core.move_photos(&ids[1..2], MoveTo::Group(1)).unwrap();
    f.core
        .place_for_tests(ids[2], 1, Spot::shift(2.0, 0.0), false);
    assert!(f.core.undo_move().unwrap());
    assert!(photo(&f.core, ids[1]).is_none());
    assert!(photo(&f.core, ids[2]).is_some());
    assert!(photo(&f.core, ids[0]).is_some());
    assert_counts(&f.core);
}

#[test]
fn person_changes_own_the_photo() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    assert!(f.core.owned_for_tests().is_empty());
    new_group(&f.core, &ids[..2]);
    assert_eq!(f.core.owned_for_tests(), vec![ids[0], ids[1]]);
    f.core
        .place_for_tests(ids[2], 1, Spot::shift(300.0, 0.0), true);
    f.core
        .place_for_tests(ids[3], 1, Spot::shift(300.0, 0.0), true);
    f.core.place_for_tests(ids[4], 1, Spot::IDENTITY, true);
    assert_eq!(f.core.owned_for_tests(), vec![ids[0], ids[1]]);
    f.core.show_photo(ids[2]).unwrap();
    f.core.show_photo(ids[4]).unwrap();
    assert_eq!(f.core.owned_for_tests(), vec![ids[0], ids[1], ids[2]]);
    f.core.set_spot(1, ids[3], Spot::shift(1.0, 0.0)).unwrap();
    assert!(f.core.owned_for_tests().contains(&ids[3]));
    f.core.move_photos(&ids[5..6], MoveTo::Group(1)).unwrap();
    f.core.move_photos(&ids[5..6], MoveTo::NotGrouped).unwrap();
    f.core.undo_move().unwrap();
    f.core.undo_move().unwrap();
    assert!(f.core.owned_for_tests().contains(&ids[5]));
    f.core.place_for_tests(ids[6], 1, Spot::IDENTITY, false);
    assert!(!f.core.owned_for_tests().contains(&ids[6]));
}

#[test]
fn picks_follow_the_photo() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..3]);
    assert!(photo(&f.core, ids[1]).unwrap().1.picked);
    f.core.set_picked(&ids[1..2], false).unwrap();
    assert!(!photo(&f.core, ids[1]).unwrap().1.picked);
    let n = new_group(&f.core, &ids[3..4]);
    f.core.move_photos(&ids[1..2], MoveTo::Group(n)).unwrap();
    let (g, p) = photo(&f.core, ids[1]).unwrap();
    assert_eq!(g, n);
    assert!(!p.picked);
    f.core.set_picked(&ids[1..2], true).unwrap();
    assert!(photo(&f.core, ids[1]).unwrap().1.picked);
}

#[test]
fn blockers_list_unsure_and_no_drawing() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..2]);
    f.core.place_for_tests(ids[2], 1, Spot::IDENTITY, true);
    let b = f.core.board();
    assert_eq!(b.unsure, 1);
    assert_eq!(b.no_drawing, vec![1]);
    // An empty current group is not a blocker.
    let m = new_group(&f.core, &ids[3..4]);
    f.core.move_photos(&ids[3..4], MoveTo::NotGrouped).unwrap();
    let b = f.core.board();
    assert_eq!(b.groups.len(), 2);
    assert_eq!(b.no_drawing, vec![1]);
    f.core
        .put_shape(m, 1536, 1024, vec![0; 1536 * 1024])
        .unwrap();
    rect_shape(&f.core, 1);
    assert!(f.core.board().no_drawing.is_empty());
    assert!(f.core.board().groups[0].can_save);
}

#[test]
fn matching_unsure_is_a_yellow_check() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    let r = add_synth(&f.core, "random", &["01"]);
    new_group(&f.core, &ids[..1]);
    f.core.place_for_tests(ids[1], 1, Spot::IDENTITY, true);
    let (_, p) = photo(&f.core, ids[1]).unwrap();
    assert!(p.likely && !p.unsure);
    assert_eq!(f.core.board().unsure, 0);
    f.core
        .place_for_tests(ids[2], 1, Spot::shift(200.0, 0.0), true);
    let (_, p) = photo(&f.core, ids[2]).unwrap();
    assert!(p.unsure && !p.likely);
    assert_eq!(f.core.board().unsure, 1);
    // Just inside and just outside 1 % of the long side (15.36 px).
    f.core
        .place_for_tests(ids[3], 1, Spot::shift(15.0, 0.0), true);
    f.core
        .place_for_tests(ids[4], 1, Spot::shift(16.0, 0.0), true);
    assert!(photo(&f.core, ids[3]).unwrap().1.likely);
    assert!(photo(&f.core, ids[4]).unwrap().1.unsure);
    // Another size: the shared spot is the dropped spot for that size (scale 2/3 here).
    let dropped = {
        f.core.move_photos(&r, MoveTo::Group(1)).unwrap();
        photo(&f.core, r[0]).unwrap().1.spot
    };
    f.core.move_photos(&r, MoveTo::NotGrouped).unwrap();
    f.core.place_for_tests(r[0], 1, dropped, true);
    assert!(photo(&f.core, r[0]).unwrap().1.likely);
    f.core
        .place_for_tests(r[0], 1, Spot::shift(-300.0, 0.0).then(&dropped), true);
    assert!(photo(&f.core, r[0]).unwrap().1.unsure);
    // A hand drop where matching found nothing is a "?".
    f.core.move_photos(&ids[5..6], MoveTo::Group(1)).unwrap();
    assert!(photo(&f.core, ids[5]).unwrap().1.unsure);
    // Group counts.
    assert_eq!(f.core.board().groups[0].likely, 2);
    // Showing a yellow check clears it and does not own the photo.
    f.core.show_photo(ids[1]).unwrap();
    let (_, p) = photo(&f.core, ids[1]).unwrap();
    assert!(!p.likely && !p.unsure);
    assert!(!f.core.owned_for_tests().contains(&ids[1]));
    assert_eq!(f.core.board().groups[0].likely, 1);
    assert_counts(&f.core);
}

#[test]
fn adding_photos_keeps_the_board() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..3]);
    f.core.set_picked(&ids[1..2], false).unwrap();
    f.core.set_spot(1, ids[2], Spot::shift(4.0, 0.0)).unwrap();
    let before = f.core.board();
    let more = add_synth(&f.core, "random", &["00", "01"]);
    assert_counts(&f.core);
    let after = f.core.board();
    assert_eq!(after.groups, before.groups);
    assert_eq!(after.current, before.current);
    assert!(after.revision > before.revision);
    let mut want = before.not_grouped.clone();
    want.extend(more);
    assert_eq!(after.not_grouped, want);
}

#[test]
fn removing_a_photo_leaves_its_group() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..3]);
    f.core
        .place_for_tests(ids[3], 1, Spot::shift(20.0, 0.0), false);
    f.core.set_picked(&ids[1..2], false).unwrap();
    f.core.set_spot(1, ids[2], Spot::shift(4.0, 0.0)).unwrap();
    let before = f.core.board();
    f.core.remove_photo(ids[1]).unwrap();
    assert_counts(&f.core);
    let after = f.core.board();
    let (b, a) = (&before.groups[0], &after.groups[0]);
    assert_eq!(a.frame, b.frame);
    let kept: Vec<_> = b
        .photos
        .iter()
        .filter(|p| p.id != ids[1])
        .cloned()
        .collect();
    assert_eq!(a.photos, kept);
    // Not in the found spots or the picks any more: a photo is not remembered once it is gone.
    let undo_all = std::iter::from_fn(|| f.core.undo_move().unwrap().then_some(())).count();
    assert!(undo_all > 0);
    assert!(photo(&f.core, ids[1]).is_none());
    // The frame photo can be removed too: the others stay.
    f.core.remove_photo(ids[0]).unwrap();
    assert_counts(&f.core);
    let ids_left: HashSet<u32> = f.core.photos().iter().map(|p| p.id).collect();
    assert!(!ids_left.contains(&ids[0]));
}

#[test]
fn unreadable_photos_are_listed_apart() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let img = image::RgbImage::from_fn(300, 200, |x, y| image::Rgb([x as u8, y as u8, 90]));
    let bytes = jpeg(&img, 85);
    let p: PathBuf = dir.path().join("broken.jpg");
    std::fs::write(&p, &bytes[..bytes.len() * 2 / 3]).unwrap();
    let ids = fixed(&f.core);
    let added = f.core.add_paths(&[p]).unwrap();
    let bad = added.added[0].id;
    assert!(f.core.edit_image(bad).is_err());
    assert_counts(&f.core);
    let b = f.core.board();
    assert_eq!(b.unreadable, vec![bad]);
    assert!(!b.not_grouped.contains(&bad));
    assert!(f.core.move_photos(&[bad], MoveTo::NewGroup).is_err());
    new_group(&f.core, &ids[..1]);
    assert_counts(&f.core);
}

#[test]
fn clearing_the_board_starts_over() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    new_group(&f.core, &ids[..2]);
    f.core.set_picked(&ids[1..2], false).unwrap();
    f.core.clear_board().unwrap();
    let b = f.core.board();
    assert!(b.groups.is_empty() && !b.can_undo && b.current.is_none());
    assert_eq!(new_group(&f.core, &ids[1..2]), 1);
    assert!(photo(&f.core, ids[1]).unwrap().1.picked);
    f.core.clear_photos().unwrap();
    assert!(f.core.board().groups.is_empty());
}

#[test]
fn finding_flag_shows_new_photos_as_still_looking() {
    // The flag is set by the finding task; here only the plain case.
    let f = fixture(None);
    let ids = fixed(&f.core);
    let b = f.core.board();
    assert!(b.still_looking.is_empty() && !b.finding);
    assert_eq!(b.not_grouped, ids);
}

// ---- Cleaning, saving and the board's pictures (Task 6) ----

use std::sync::atomic::AtomicBool;

use common::synth_truth;
use puw_app::AppError;
use puw_core::{Library, MatchStatus};

/// `group`'s shape: the ground truth of fixed photo `name`.
fn truth_shape(core: &AppCore, group: u32, name: &str) {
    let t = synth_truth("fixed", name);
    core.put_shape(group, t.width(), t.height(), t.into_raw())
        .unwrap();
}

fn mean_diff(a: &image::RgbImage, b: &image::RgbImage, x0: u32, y0: u32, x1: u32, y1: u32) -> f64 {
    let (mut sum, mut n) = (0u64, 0u64);
    for y in y0..y1 {
        for x in x0..x1 {
            let (p, q) = (a.get_pixel(x, y).0, b.get_pixel(x, y).0);
            sum += (0..3).map(|c| u64::from(p[c].abs_diff(q[c]))).sum::<u64>();
            n += 3;
        }
    }
    sum as f64 / n as f64
}

#[test]
fn clean_waits_for_unsure_and_drawings() {
    let f = fixture(None);
    let out = tempfile::tempdir().unwrap();
    f.core.set_output_override(Some(out.path().to_path_buf()));
    let ids = fixed(&f.core);
    // No models here: a run that gets as far as the remover has passed every check.
    let ready =
        |r: puw_app::Result<puw_app::RemoveReport>| matches!(r, Err(AppError::MissingModels(_)));
    // Nothing on the board.
    assert!(matches!(
        f.core.clean(&|_| {}),
        Err(AppError::NothingToRemove)
    ));
    let n = new_group(&f.core, &ids[..2]);
    // A "?" and no drawing.
    assert!(matches!(f.core.clean(&|_| {}), Err(AppError::NotReady)));
    rect_shape(&f.core, n);
    assert!(matches!(f.core.clean(&|_| {}), Err(AppError::NotReady)));
    // The person looked at it.
    f.core.show_photo(ids[1]).unwrap();
    assert!(ready(f.core.clean(&|_| {})));
    // A drawing taken away blocks again.
    f.core
        .put_shape(n, 1536, 1024, vec![0; 1536 * 1024])
        .unwrap();
    assert!(matches!(f.core.clean(&|_| {}), Err(AppError::NotReady)));
    rect_shape(&f.core, n);
    // A yellow check never blocks, and is cleaned: with the frame photo unpicked it is the
    // only photo left to clean, and with it unpicked too there is nothing.
    f.core.place_for_tests(ids[2], n, Spot::IDENTITY, true);
    assert!(photo(&f.core, ids[2]).unwrap().1.likely);
    f.core.set_picked(&[ids[0], ids[1]], false).unwrap();
    assert!(ready(f.core.clean(&|_| {})));
    f.core.set_picked(&[ids[2]], false).unwrap();
    assert!(matches!(
        f.core.clean(&|_| {}),
        Err(AppError::NothingToRemove)
    ));
}

#[test]
fn save_group_rules() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    assert!(matches!(
        f.core.save_group(9, "x"),
        Err(AppError::NothingToRemove)
    ));
    let n = new_group(&f.core, &ids[..2]);
    // Empty shape.
    assert!(matches!(
        f.core.save_group(n, "x"),
        Err(AppError::NothingToRemove)
    ));
    truth_shape(&f.core, n, "00");
    assert!(f.core.save_group(n, " ").is_err());
    assert!(f.core.list_saved().unwrap().is_empty());
    let saved = f.core.save_group(n, "Studio").unwrap();
    let list = f.core.list_saved().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].id.as_str(), list[0].name.as_str()),
        (saved.as_str(), "Studio")
    );
    assert_eq!((list[0].width, list[0].height), (1536, 1024));
    let png = f.core.saved_thumbnail(&saved).unwrap();
    let thumb = image::load_from_memory(&png).unwrap().to_rgb8();
    assert!(thumb.width().max(thumb.height()) <= 256);
    let reddish = thumb
        .pixels()
        .filter(|p| i32::from(p.0[0]) - i32::from(p.0[1]) > 40)
        .count();
    assert!(reddish > 100, "{reddish} tinted pixels");

    // The saved template finds the watermark on another photo of the set.
    let template = Library::open(&f.dirs.watermarks).unwrap().list().unwrap()[0]
        .template
        .clone();
    let other = image::open(common::synth("fixed").join("marked").join("03.png"))
        .unwrap()
        .to_rgb8();
    let r = puw_core::find_until(&template, &other, &AtomicBool::new(false));
    assert_eq!(r.status, MatchStatus::Found, "{r:?}");
    // The board did not change.
    assert_counts(&f.core);
}

/// "Move drawing on all photos" moves what Save stores: the saved drawing sits at the moved place.
#[test]
fn save_group_stores_a_moved_drawing() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    let n = new_group(&f.core, &ids[..2]);
    truth_shape(&f.core, n, "00");
    let at = |id: &str| {
        let w = Library::open(&f.dirs.watermarks)
            .unwrap()
            .list()
            .unwrap()
            .into_iter()
            .find(|w| w.id == id)
            .unwrap();
        let placed = puw_core::saved_placement(&w.template).unwrap();
        let r = puw_core::mask::bbox(&placed).unwrap();
        (r.left(), r.top(), r.width(), r.height())
    };
    let before = f.core.save_group(n, "Before").unwrap();
    // The fixed photos are below the edit size: edit pixels are native pixels.
    f.core.move_all(n, Spot::shift(40.0, 20.0)).unwrap();
    let after = f.core.save_group(n, "After").unwrap();
    let (b, a) = (at(&before), at(&after));
    assert!(
        (a.0 - b.0 - 40).abs() <= 1 && (a.1 - b.1 - 20).abs() <= 1,
        "{b:?} then {a:?}"
    );
    assert_eq!((a.2, a.3), (b.2, b.3));
    // Undo puts the drawing, and what Save stores, back.
    assert!(f.core.undo_move().unwrap());
    let again = f.core.save_group(n, "Again").unwrap();
    assert_eq!(at(&again), b);
    // Moved before anything was learned: learned at the moved place, and undone the same way.
    truth_shape(&f.core, n, "01");
    truth_shape(&f.core, n, "00");
    f.core.move_all(n, Spot::shift(40.0, 20.0)).unwrap();
    let moved = f.core.save_group(n, "Moved").unwrap();
    assert_eq!(at(&moved), a);
    assert!(f.core.undo_move().unwrap());
    let back = f.core.save_group(n, "Back").unwrap();
    assert_eq!(at(&back), b);
}

#[test]
fn an_edited_saved_group_saves_as_a_new_one() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let logos = common::logo_photos(dir.path(), 4);
    let img = image::open(&logos[0].0).unwrap().to_rgb8();
    let t = puw_core::build_template(&img, &logos[0].1);
    let old = puw_core::SavedWatermark::new("Studio logo", t, Vec::new());
    Library::open(&f.dirs.watermarks)
        .unwrap()
        .save(&old)
        .unwrap();
    let paths: Vec<PathBuf> = logos.iter().map(|l| l.0.clone()).collect();
    let ids: Vec<u32> = f
        .core
        .add_paths(&paths)
        .unwrap()
        .added
        .iter()
        .map(|p| p.id)
        .collect();
    let calls = common::Calls::default();
    f.core
        .find_groups_with(&common::noop, &common::truth_guess(&calls))
        .unwrap();
    let b = f.core.board();
    let g = &b.groups[0];
    assert_eq!(g.saved_name.as_deref(), Some("Studio logo"), "{b:?}");
    assert!(!g.edited && !g.can_save);
    assert_eq!(g.photos.len(), ids.len());
    // Not edited: already saved.
    assert!(matches!(
        f.core.save_group(g.number, "Again"),
        Err(AppError::NothingToRemove)
    ));
    // Edited: the left part of the shape is taken away.
    let n = g.number;
    let (w, h) = (g.frame.width, g.frame.height);
    let mut shape = f.core.group_shape(n).unwrap();
    let x_min = (0..w)
        .find(|&x| (0..h).any(|y| shape[(y * w + x) as usize] != 0))
        .unwrap();
    for y in 0..h {
        for x in x_min..x_min + 12 {
            shape[(y * w + x) as usize] = 0;
        }
    }
    f.core.put_shape(n, w, h, shape).unwrap();
    assert!(f.core.board().groups[0].edited && f.core.board().groups[0].can_save);
    let new = f.core.save_group(n, "Studio logo, no bar").unwrap();
    let list = f.core.list_saved().unwrap();
    assert_eq!(list.len(), 2);
    assert_ne!(new, old.id);
    assert!(
        list.iter()
            .any(|s| s.id == old.id && s.name == "Studio logo")
    );
    assert!(list.iter().any(|s| s.id == new));
}

#[test]
fn board_image_shows_the_drawing() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    let n = new_group(&f.core, &ids[..2]);
    truth_shape(&f.core, n, "00");
    let drawn = image::load_from_memory(&f.core.board_image(ids[1]).unwrap())
        .unwrap()
        .to_rgb8();
    let plain = image::load_from_memory(&f.core.board_image(ids[5]).unwrap())
        .unwrap()
        .to_rgb8();
    // The plain picture of photo 1: its thumbnail, as the board encodes it.
    let grid = image::load_from_memory(&jpeg(
        &puw_app::images::thumbnail(
            &common::synth("fixed").join("marked").join("01.png"),
            puw_app::images::GRID_LONG_SIDE,
        )
        .unwrap(),
        85,
    ))
    .unwrap()
    .to_rgb8();
    assert_eq!(drawn.dimensions(), plain.dimensions());
    assert_eq!(drawn.width().max(drawn.height()), 480);
    // The shape's bounds on the grid picture.
    let bounds = {
        let t = synth_truth("fixed", "00");
        let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
        for (x, y, p) in t.enumerate_pixels() {
            if p.0[0] != 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
        let s = 480.0 / 1536.0;
        let f = |v: u32| (v as f64 * s) as u32;
        (f(x0), f(y0), f(x1), f(y1))
    };
    let (x0, y0, x1, y1) = bounds;
    // The photos are not the same, so compare with the plain grid picture of the same photo:
    // inside the shape's box the tint changes the picture, outside it nothing does.
    let plain_same = {
        // Photo 1 without a group: move it out for a moment.
        f.core.move_photos(&ids[1..2], MoveTo::NotGrouped).unwrap();
        let p = image::load_from_memory(&f.core.board_image(ids[1]).unwrap())
            .unwrap()
            .to_rgb8();
        f.core.move_photos(&ids[1..2], MoveTo::Group(n)).unwrap();
        p
    };
    assert_eq!(plain_same, grid, "a photo in no group is its plain picture");
    let inside = mean_diff(&drawn, &plain_same, x0, y0, x1, y1);
    assert!(inside > 20.0, "inside the shape: {inside}");
    let (w, h) = drawn.dimensions();
    let outside = [
        (0, 0, w, y0.saturating_sub(8)),
        (0, y1 + 8, w, h),
        (0, 0, x0.saturating_sub(8), h),
        (x1 + 8, 0, w, h),
    ]
    .iter()
    .map(|&(a, b, c, d)| mean_diff(&drawn, &plain_same, a, b, c.max(a), d.max(b)))
    .fold(0.0, f64::max);
    assert!(outside <= 3.0, "outside the shape: {outside}");
    // The group's picture moves with the photo's spot.
    f.core.set_spot(n, ids[1], Spot::shift(0.0, 300.0)).unwrap();
    let moved = image::load_from_memory(&f.core.board_image(ids[1]).unwrap())
        .unwrap()
        .to_rgb8();
    assert!(mean_diff(&moved, &plain_same, x0, y0, x1, y1) < 3.0);
    assert!(f.core.board_image(999).is_err());
}

#[test]
fn shape_picture_is_small_png() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    let n = new_group(&f.core, &ids[..1]);
    assert!(matches!(
        f.core.shape_picture(n),
        Err(AppError::NothingToRemove)
    ));
    assert!(f.core.shape_picture(9).is_err());
    truth_shape(&f.core, n, "00");
    let png = f.core.shape_picture(n).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    let (w, h) = img.dimensions();
    assert!(w.max(h) <= 96 && w.max(h) >= 90, "{w}x{h}");
    // The shape's bounds (393 x 78 in the truth): the proportions are kept.
    assert!((w as f64 / h as f64 - 393.0 / 78.0).abs() < 0.6, "{w}x{h}");
    let tinted = img.pixels().filter(|p| p.0[3] > 0).count();
    let clear = img.pixels().filter(|p| p.0[3] == 0).count();
    assert!(tinted > 50 && clear > 50, "{tinted} tinted, {clear} clear");
    assert!(
        img.pixels()
            .filter(|p| p.0[3] > 0)
            .all(|p| p.0[0] == 255 && p.0[3] <= 115)
    );
    // A small rectangle is not enlarged.
    rect_shape(&f.core, n);
    let small = image::load_from_memory(&f.core.shape_picture(n).unwrap())
        .unwrap()
        .to_rgba8();
    assert_eq!(small.dimensions(), (96, 96 * 60 / 200));
}

#[test]
fn saved_shape_is_the_saved_drawing() {
    let f = fixture(None);
    let ids = fixed(&f.core);
    let n = new_group(&f.core, &ids[..2]);
    truth_shape(&f.core, n, "00");
    let id = f.core.save_group(n, "Studio").unwrap();
    let info = f.core.list_saved().unwrap().remove(0);
    let bytes = f.core.saved_shape(&id).unwrap();
    assert_eq!(bytes.len(), (info.width * info.height) as usize);
    let template = Library::open(&f.dirs.watermarks).unwrap().list().unwrap()[0]
        .template
        .clone();
    let placed = puw_core::saved_placement(&template).unwrap();
    let want = puw_core::mask::binarize(&puw_core::mask::resize_any(
        &placed,
        info.width,
        info.height,
    ));
    assert_eq!(bytes, want.into_raw());
    assert!(bytes.iter().all(|&v| v == 0 || v == 255) && bytes.contains(&255));
    // It is the drawing that was saved: it covers the truth of the photo it was drawn on.
    let truth = synth_truth("fixed", "00");
    assert!(common::iou(&truth, &bytes) > 0.9);
    assert!(f.core.saved_shape("nope").is_err());
}

/// The cleaning area for a frame and photos larger than the edit size: the shape's bounds
/// scaled from edit to native pixels, and moved by the spot.
#[test]
fn clean_area_at_native_size_beyond_the_edit_size() {
    let f = fixture(None);
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Vec::new();
    for k in 0..2 {
        let p = dir.path().join(format!("big{k}.png"));
        image::RgbImage::from_fn(6000, 4000, |x, y| {
            image::Rgb([(x / 24) as u8, (y / 16) as u8, 90])
        })
        .save(&p)
        .unwrap();
        paths.push(p);
    }
    let ids: Vec<u32> = f
        .core
        .add_paths(&paths)
        .unwrap()
        .added
        .iter()
        .map(|p| p.id)
        .collect();
    let n = new_group(&f.core, &ids);
    let (ew, eh) = {
        let g = &f.core.board().groups[0];
        (g.frame.width, g.frame.height)
    };
    assert_eq!((ew, eh), (4096, 2731));
    // A shape at (1000, 800) of 600 x 200 edit pixels.
    f.core
        .put_shape(n, ew, eh, rect_area(ew, eh, 1000, 800, 1600, 1000))
        .unwrap();
    let scale = 6000.0 / 4096.0;
    let near_px = |got: [u32; 4], want: [f64; 4]| {
        for (g, w) in got.iter().zip(want) {
            assert!((f64::from(*g) - w).abs() <= 2.0, "{got:?} against {want:?}");
        }
    };
    let want = [1000.0 * scale, 800.0 * scale, 600.0 * scale, 200.0 * scale];
    near_px(f.core.clean_bounds_for_tests(ids[0]).unwrap(), want);
    // The second photo got the frame photo's spot (the identity).
    near_px(f.core.clean_bounds_for_tests(ids[1]).unwrap(), want);
    // A shift of (100, 50) edit pixels moves the area by that much, in native pixels.
    f.core
        .set_spot(n, ids[1], Spot::shift(100.0, 50.0))
        .unwrap();
    near_px(
        f.core.clean_bounds_for_tests(ids[1]).unwrap(),
        [1100.0 * scale, 850.0 * scale, 600.0 * scale, 200.0 * scale],
    );
    // The frame photo is unchanged.
    near_px(f.core.clean_bounds_for_tests(ids[0]).unwrap(), want);
    // "Move drawing on all photos" by (-40, 30) edit pixels: that much in native pixels on
    // every photo, on top of its own spot, and it reads back in edit pixels.
    f.core.move_all(n, Spot::shift(-40.0, 30.0)).unwrap();
    near_px(
        f.core.clean_bounds_for_tests(ids[0]).unwrap(),
        [960.0 * scale, 830.0 * scale, 600.0 * scale, 200.0 * scale],
    );
    near_px(
        f.core.clean_bounds_for_tests(ids[1]).unwrap(),
        [1060.0 * scale, 880.0 * scale, 600.0 * scale, 200.0 * scale],
    );
    let (_, p) = photo(&f.core, ids[0]).unwrap();
    assert!(
        near(&p.spot, &Spot::shift(-40.0, 30.0), 0.05),
        "{:?}",
        p.spot
    );
    let (_, p) = photo(&f.core, ids[1]).unwrap();
    assert!(
        near(&p.spot, &Spot::shift(60.0, 80.0), 0.05),
        "{:?}",
        p.spot
    );
    // A resize about the shape's middle (1300, 900) keeps that point and doubles the box.
    let grow = Spot::shift(-1300.0, -900.0)
        .then(&Spot::scale(2.0, 2.0))
        .then(&Spot::shift(1300.0, 900.0));
    f.core.move_all(n, grow).unwrap();
    near_px(
        f.core.clean_bounds_for_tests(ids[0]).unwrap(),
        [660.0 * scale, 730.0 * scale, 1200.0 * scale, 400.0 * scale],
    );
}
