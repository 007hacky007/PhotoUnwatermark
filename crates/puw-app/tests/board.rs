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
