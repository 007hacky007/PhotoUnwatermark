//! Finding the groups: the background job that sorts the new photos into watermark groups on
//! the board while the person already works on it ([`AppCore::find_groups`]), and "Look for
//! this watermark" in the Not grouped photos ([`AppCore::look_for_more`]).
//!
//! Both lock the session only through [`AppCore::held`]: to copy a pass's inputs, to store one
//! result (a few map updates and a revision bump) and to take the numbers of a progress event.
//! No photo is read, no model runs and nothing is matched or encoded while it is held, so the
//! plain board calls wait at most for one such store. A result is stored only when the photo
//! is still new, in no group and not the person's own ([`Board::still_new`]), and only into a
//! group the person did not empty; the person's work always wins. Finding pushes no undo step,
//! writes a group's shape only when it makes the group, and keeps the template a pass started
//! with to its end.
//!
//! [`Board::still_new`]: crate::board::Board::still_new

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use puw_core::mask;
use puw_core::{
    Backend, DeviceReport, Engine, Error, FindProfile, Guess, Library, LoadedPhoto, MatchBasis,
    MatchImage, MatchResult, MatchStatus, ModelKind, PositionPrior, SavedWatermark, SetLayers,
    Transform, WatermarkTemplate, build_template, guess_photo, load, match_in, pick_representative,
    saved_placement,
};
use serde::Serialize;

use super::{AppCore, SUGGEST_PHOTOS, lock, spread};
use crate::area::Area;
use crate::board::{Frame, JoinAs, Learned, SavedFrom};
use crate::images::edit_size;
use crate::jobs::{Events, Job, LoadPurpose, ProgressEvent, on_half_the_cores};
use crate::photos::{PhotoId, Problem};
use crate::session::{Session, Unmatched};
use crate::spot::Spot;
use crate::{AppError, Result};

/// Most rounds of one finding: a round is one new sample of first guesses (the queued guesses
/// of earlier rounds are free).
pub const ROUND_CAP: u32 = 6;

/// First guesses that failed, with none of the finding working, after which the finding fails:
/// the models are broken, not one photo.
const BROKEN_AFTER: u32 = 3;

/// How a finding went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindReport {
    /// Stopped by the person; the groups and photos found so far stay.
    pub stopped: bool,
    /// [`ROUND_CAP`] stopped the search with photos left.
    pub capped: bool,
    pub rounds: u32,
    pub new_groups: u32,
}

/// The first guess on a sampled photo, in place of the finder's models (for tests).
pub type GuessFn<'a> =
    &'a (dyn Fn(PhotoId, &LoadedPhoto, &SetLayers) -> puw_core::Result<Guess> + Sync);

/// The profile a finding takes on this machine: [`FindProfile::light`] when the segmenter runs
/// on the processor, else [`FindProfile::full`].
pub(crate) fn profile_for(report: &DeviceReport) -> FindProfile {
    match report.segmenter {
        Some(Backend::Cpu { .. }) => FindProfile::light(),
        _ => FindProfile::full(),
    }
}

/// The photos of a round's sample, at most `cap`: the photos of `remaining` (id and upright
/// size, list order) not in `skip` (guessed already). Sizes go by how many photos they have,
/// the largest first (ties by first appearance); each size's picks are spread evenly over its
/// photos as [`puw_core::representative_sample`] spreads them, and the picks go round-robin
/// over the sizes until `cap`.
pub(crate) fn round_sample(
    remaining: &[(PhotoId, (u32, u32))],
    skip: &HashSet<PhotoId>,
    cap: usize,
) -> Vec<PhotoId> {
    let mut sizes: Vec<((u32, u32), Vec<PhotoId>)> = Vec::new();
    for &(id, size) in remaining.iter().filter(|(id, _)| !skip.contains(id)) {
        match sizes.iter_mut().find(|(s, _)| *s == size) {
            Some((_, ids)) => ids.push(id),
            None => sizes.push((size, vec![id])),
        }
    }
    // Stable: equal counts keep the order of first appearance.
    sizes.sort_by_key(|(_, ids)| std::cmp::Reverse(ids.len()));
    let mut picks = vec![0usize; sizes.len()];
    let mut total = 0;
    while total < cap {
        let before = total;
        for (k, (_, ids)) in sizes.iter().enumerate() {
            if total < cap && picks[k] < ids.len() {
                picks[k] += 1;
                total += 1;
            }
        }
        if total == before {
            break;
        }
    }
    let spread_picks: Vec<Vec<PhotoId>> = sizes
        .iter()
        .zip(&picks)
        .map(|((_, ids), &k)| spread(ids.len(), k).into_iter().map(|i| ids[i]).collect())
        .collect();
    let mut out = Vec::with_capacity(total);
    for turn in 0..picks.iter().copied().max().unwrap_or(0) {
        for p in &spread_picks {
            if let Some(&id) = p.get(turn) {
                out.push(id);
            }
        }
    }
    out
}

/// What a match says about joining the group: `None` for not found.
fn join_as(r: &MatchResult) -> Option<JoinAs> {
    match (r.status, r.basis) {
        (MatchStatus::NotFound, _) => None,
        (_, MatchBasis::PiecesApart) => Some(JoinAs::Ask),
        (MatchStatus::Found, _) => Some(JoinAs::Found),
        (MatchStatus::Unsure, _) => Some(JoinAs::Unsure),
    }
}

/// The spot of a photo matched with `learned`'s template at `r`: matching keeps turn 0.
fn spot_of(learned: &Learned, r: &MatchResult) -> Spot {
    learned.spot.then(&Spot::from_transform(
        r.transform.unwrap_or(Transform::IDENTITY),
    ))
}

/// `Ok` for a stop: the work done so far stays.
fn stop_is_fine(r: Result<()>) -> Result<bool> {
    match r {
        Ok(()) => Ok(false),
        Err(AppError::Core(Error::Cancelled)) => Ok(true),
        Err(e) => Err(e),
    }
}

/// Where a round's first guesses come from.
trait FirstGuess: Sync {
    /// Gets ready for a round (loads the models the first time) and returns its profile.
    fn ready(&self) -> Result<FindProfile>;
    fn guess(&self, id: PhotoId, photo: &LoadedPhoto, layers: &SetLayers) -> Result<Guess>;
}

/// The finder's models, loaded when the first round needs them.
struct Models<'a> {
    core: &'a AppCore,
    job: &'a Job<'a>,
    ev: Events<'a>,
    loaded: Mutex<Option<(Arc<Engine>, FindProfile)>>,
}

impl FirstGuess for Models<'_> {
    fn ready(&self) -> Result<FindProfile> {
        let mut loaded = lock(&self.loaded);
        if let Some((_, p)) = loaded.as_ref() {
            return Ok(p.clone());
        }
        let engine = self.core.ensure_models_in(
            self.job,
            &[ModelKind::Segmenter, ModelKind::Face],
            LoadPurpose::Finder,
            self.ev,
        )?;
        let profile = lock(&self.core.find_profile)
            .clone()
            .unwrap_or_else(|| profile_for(&engine.report()));
        *loaded = Some((engine, profile.clone()));
        Ok(profile)
    }

    fn guess(&self, _: PhotoId, photo: &LoadedPhoto, layers: &SetLayers) -> Result<Guess> {
        let (engine, profile) = lock(&self.loaded)
            .clone()
            .expect("the models are ready before a guess");
        Ok(guess_photo(&engine, photo, layers, &profile.guess)?)
    }
}

/// A guess given by the caller, with the profile set for tests (else the full one).
struct Given<'a> {
    guess: GuessFn<'a>,
    profile: FindProfile,
}

impl FirstGuess for Given<'_> {
    fn ready(&self) -> Result<FindProfile> {
        Ok(self.profile.clone())
    }

    fn guess(&self, id: PhotoId, photo: &LoadedPhoto, layers: &SetLayers) -> Result<Guess> {
        Ok((self.guess)(id, photo, layers)?)
    }
}

/// A round's drawing: a sampled photo's own first guess, the template learned from it and the
/// layers of its round.
struct Drawing {
    id: PhotoId,
    path: PathBuf,
    size: (u32, u32),
    /// At the photo's edit size.
    shape: Area,
    template: Arc<WatermarkTemplate>,
    layers: Arc<SetLayers>,
}

/// The group a pass puts the photos it finds into.
enum JoinTo<'a> {
    Group(u32),
    /// A saved watermark's group, made when its first photo is found.
    Saved {
        made: &'a Mutex<Option<u32>>,
        new: &'a Mutex<Option<(Frame, Area, SavedFrom, Learned)>>,
    },
}

/// How the first guesses of a finding went: a failed guess skips its photo, unless no guess
/// works at all.
#[derive(Default)]
struct Guesses {
    done: HashSet<PhotoId>,
    worked: u32,
    failed: u32,
    first_error: Option<AppError>,
}

impl Guesses {
    /// The error to end the finding with once [`BROKEN_AFTER`] guesses failed and none worked.
    fn broken(&mut self) -> Option<AppError> {
        if self.worked == 0 && self.failed >= BROKEN_AFTER {
            self.first_error.take()
        } else {
            None
        }
    }
}

/// What the progress events need between passes.
#[derive(Default)]
struct Progress {
    fraction: f32,
    /// Photos matched and photos joined in the current pass.
    matched: u32,
    joined: u32,
}

/// One finding.
struct Run<'a> {
    core: &'a AppCore,
    job: &'a Job<'a>,
    ev: Events<'a>,
    /// The new photos when it started.
    new: HashSet<PhotoId>,
    /// Held while an event is made and sent, so events go out one at a time.
    progress: Mutex<Progress>,
}

impl Run<'_> {
    /// The new photos still to sort (list order).
    fn remaining(&self) -> Vec<Unmatched> {
        self.core.held(|s| {
            s.photos
                .infos()
                .into_iter()
                .zip(s.photos.paths())
                .filter(|(i, _)| self.new.contains(&i.id) && s.board.still_new(&s.photos, i.id))
                .map(|(i, p)| (i.id, p, (i.width, i.height)))
                .collect()
        })
    }

    /// Sends a `Finding` event with the board as it is now. `end` sends 1.0.
    fn emit(&self, end: bool) {
        let mut p = lock(&self.progress);
        let (groups, left, revision, grouped) = self.core.held(|s| {
            let (groups, left) = s.board.finding_counts(&s.photos);
            let grouped = self
                .new
                .iter()
                .filter(|id| s.board.members.contains_key(id))
                .count();
            (groups, left, s.board.revision, grouped)
        });
        let rest = p.matched.saturating_sub(p.joined) as f32;
        let estimate = (grouped as f32 + 0.5 * rest) / self.new.len().max(1) as f32;
        p.fraction = if end {
            1.0
        } else {
            p.fraction.max(estimate.min(0.99))
        };
        (self.ev)(ProgressEvent::Finding {
            fraction: p.fraction,
            groups,
            left,
            revision,
        });
    }

    fn start_pass(&self) {
        let mut p = lock(&self.progress);
        p.matched = 0;
        p.joined = 0;
    }

    fn matched(&self, joined: bool) {
        {
            let mut p = lock(&self.progress);
            p.matched += 1;
            p.joined += u32::from(joined);
        }
        self.emit(false);
    }

    /// Matches `learned` over `todo` on the matching pool and stores each photo found into
    /// `into` as soon as it is found. Results already known (`known`) are not matched again.
    /// Returns how many photos joined.
    fn pass(
        &self,
        into: &JoinTo,
        learned: &Learned,
        prior: Option<&PositionPrior>,
        todo: &[Unmatched],
        known: &HashMap<PhotoId, MatchResult>,
    ) -> Result<u32> {
        self.start_pass();
        let joined = std::sync::atomic::AtomicU32::new(0);
        let one = |(id, path, _): &Unmatched| -> Result<()> {
            self.job.check()?;
            let r = match known.get(id) {
                Some(r) => r.clone(),
                None => match self.core.prepared(*id, path) {
                    Ok(img) => match_in(&learned.template, prior, &img, self.job.flag()),
                    Err(e) => {
                        self.core.note_unreadable(*id, &e);
                        self.matched(false);
                        return Ok(());
                    }
                },
            };
            // A search cut short says nothing about the photo.
            self.job.check()?;
            let stored = join_as(&r).is_some_and(|how| {
                let spot = spot_of(learned, &r);
                self.core
                    .held(|s| store_join(s, into, *id, spot, r.confidence, how))
            });
            if stored {
                joined.fetch_add(1, Ordering::Relaxed);
            }
            self.matched(stored);
            Ok(())
        };
        on_half_the_cores(todo, one, |_| {})?;
        Ok(joined.into_inner())
    }

    /// Once group `n`'s matching pass ended: its frame photo keeps its "?" unless another photo
    /// joined it as Found or a yellow check ([`crate::board::Board::settle_frame`]). Groups with
    /// no frame photo (saved watermarks) and frame photos the person placed are left alone.
    fn settle_frame(&self, n: u32) {
        let changed = self.core.held(|s| {
            let frame = s.board.group(n).ok().and_then(|g| g.frame.photo.clone());
            frame.is_some_and(|(id, _)| s.board.settle_frame(n, id))
        });
        if changed {
            self.emit(false);
        }
    }

    /// Learns group `n`'s drawing when it has none yet (see [`AppCore::learned_of`]).
    fn learned(&self, n: u32) -> Result<Option<Learned>> {
        self.core.learned_of(self.job, n)
    }

    /// Step 2: the groups that have a drawing take the new photos they are found on.
    fn existing_groups(&self) -> Result<()> {
        let numbers: Vec<u32> = self.core.held(|s| {
            s.board
                .groups
                .iter()
                .filter(|g| !g.shape.is_empty())
                .map(|g| g.number)
                .collect()
        });
        if numbers.is_empty() || self.remaining().is_empty() {
            return Ok(());
        }
        let paths: Vec<PathBuf> = self.core.held(|s| {
            s.photos
                .infos()
                .into_iter()
                .zip(s.photos.paths())
                .filter(|(i, _)| i.problem.is_none())
                .map(|(_, p)| p)
                .collect()
        });
        let layers = self.core.read_layers(self.job, self.ev, &paths)?;
        for n in numbers {
            self.job.check()?;
            let todo = self.remaining();
            if todo.is_empty() {
                break;
            }
            let Some(learned) = self.learned(n)? else {
                continue;
            };
            let prior = PositionPrior::new(&learned.template, &layers);
            self.pass(
                &JoinTo::Group(n),
                &learned,
                prior.as_ref(),
                &todo,
                &HashMap::new(),
            )?;
            // A group finding made before (stopped during its pass) is settled as in a round; a
            // group the person made has their frame photo, which is left alone.
            self.settle_frame(n);
        }
        Ok(())
    }

    /// Step 3: each saved watermark found on a spread of the new photos takes the new photos
    /// it is found on, into one group named after it. Returns how many groups were made.
    fn saved_watermarks(&self) -> Result<u32> {
        let saved = Library::open(&self.core.dirs.watermarks)?.list()?;
        let mut made_groups = 0;
        for w in saved {
            self.job.check()?;
            let todo = self.remaining();
            if todo.is_empty() {
                break;
            }
            let sample: Vec<Unmatched> = spread(todo.len(), SUGGEST_PHOTOS)
                .into_iter()
                .map(|i| todo[i].clone())
                .collect();
            let known = Mutex::new(HashMap::new());
            on_half_the_cores(
                &sample,
                |(id, path, _)| {
                    self.job.check()?;
                    match self.core.prepared(*id, path) {
                        Ok(img) => {
                            let r = match_in(&w.template, None, &img, self.job.flag());
                            self.job.check()?;
                            lock(&known).insert(*id, r);
                        }
                        Err(e) => self.core.note_unreadable(*id, &e),
                    }
                    Ok(())
                },
                |_| {},
            )?;
            let known = known.into_inner().unwrap_or_else(|e| e.into_inner());
            if known.values().all(|r| r.status == MatchStatus::NotFound) {
                continue;
            }
            let Some(group) = saved_group(&w) else {
                continue;
            };
            let learned = group.3.clone();
            let made = Mutex::new(None);
            let new = Mutex::new(Some(group));
            let into = JoinTo::Saved {
                made: &made,
                new: &new,
            };
            let todo = self.remaining();
            let r = self.pass(&into, &learned, None, &todo, &known);
            made_groups += u32::from(lock(&made).is_some());
            r?;
        }
        Ok(made_groups)
    }

    /// The first guesses of a round on `sample`: the drawings of the photos whose guess found
    /// something, the best first. Each photo is read once; its prepared copy for matching is
    /// made from the same pixels. A guess that fails skips its photo (it stays new, so another
    /// drawing may still find it), with the problem noted when the error says one about the
    /// file; a stop ends the round.
    fn guess_round(
        &self,
        guesser: &dyn FirstGuess,
        sample: &[Unmatched],
        layers: &Arc<SetLayers>,
        guessed: &mut Guesses,
    ) -> Result<Vec<Drawing>> {
        let mut drawings: Vec<Drawing> = Vec::new();
        let mut guesses: Vec<Guess> = Vec::new();
        for (id, path, size) in sample {
            self.job.check()?;
            let photo = match load(path) {
                Ok(p) => p,
                Err(e) => {
                    guessed.done.insert(*id);
                    self.core.note_unreadable(*id, &e.into());
                    continue;
                }
            };
            let g = match guesser.guess(*id, &photo, layers) {
                Ok(g) => g,
                Err(AppError::Core(Error::Cancelled)) => return Err(Error::Cancelled.into()),
                Err(e) => {
                    self.job.check()?;
                    guessed.done.insert(*id);
                    guessed.failed += 1;
                    if let Some(problem) = Problem::of(&e) {
                        self.core.held(|s| s.photos.set_problem(*id, problem));
                    }
                    guessed.first_error.get_or_insert(e);
                    continue;
                }
            };
            self.job.check()?;
            guessed.done.insert(*id);
            guessed.worked += 1;
            self.core.keep_prepared(*id, &photo);
            if mask::is_empty(&g.mask) {
                continue;
            }
            let template = build_template(&photo.rgb, &g.mask);
            if template.pieces.is_empty() {
                continue;
            }
            let (ew, eh) = edit_size(size.0, size.1);
            let shape = Area::from_mask(&mask::binarize(&mask::resize_any(&g.mask, ew, eh)));
            drawings.push(Drawing {
                id: *id,
                path: path.clone(),
                size: *size,
                shape,
                template: Arc::new(template),
                layers: layers.clone(),
            });
            guesses.push(g);
        }
        if !drawings.is_empty() {
            let best = drawings.remove(pick_representative(&guesses));
            drawings.insert(0, best);
        }
        Ok(drawings)
    }

    /// A drawing makes a group with its photo as the frame (sending an event at once), then
    /// takes the photos it is found on. The frame photo is a "?" from the start; it is settled
    /// when the pass ends ([`Run::settle_frame`]). `None` when the person took the photo
    /// meanwhile.
    fn group_from(&self, d: &Drawing) -> Result<Option<u32>> {
        let learned = Learned {
            on: Some(d.id),
            spot: Spot::IDENTITY,
            template: d.template.clone(),
        };
        let frame = Frame {
            size: d.size,
            photo: Some((d.id, d.path.clone())),
        };
        let shape = d.shape.clone();
        let made = self.core.held(|s| {
            if !s.board.still_new(&s.photos, d.id) {
                return None;
            }
            let n = s.board.add_found_group(frame, shape, None, learned.clone());
            let joined = s
                .board
                .join_found(&s.photos, d.id, n, Spot::IDENTITY, 1.0, JoinAs::Ask);
            joined.ok().map(|_| n)
        });
        let Some(n) = made else {
            return Ok(None);
        };
        self.emit(false);
        let todo: Vec<Unmatched> = self
            .remaining()
            .into_iter()
            .filter(|t| t.0 != d.id)
            .collect();
        let prior = PositionPrior::new(&d.template, &d.layers);
        self.pass(
            &JoinTo::Group(n),
            &learned,
            prior.as_ref(),
            &todo,
            &HashMap::new(),
        )?;
        self.settle_frame(n);
        Ok(Some(n))
    }

    /// Step 4: rounds of first guesses over what is left.
    fn rounds(&self, guesser: &dyn FirstGuess, report: &mut FindReport) -> Result<()> {
        let mut guessed = Guesses::default();
        let mut queue: VecDeque<Drawing> = VecDeque::new();
        loop {
            let todo = self.remaining();
            if todo.is_empty() {
                return Ok(());
            }
            let queued =
                std::iter::from_fn(|| queue.pop_front()).find(|d| todo.iter().any(|t| t.0 == d.id));
            let drawing = match queued {
                Some(d) => d,
                None => {
                    // Every photo left was guessed already: no round can find more.
                    if todo.iter().all(|t| guessed.done.contains(&t.0)) {
                        return Ok(());
                    }
                    if report.rounds == ROUND_CAP {
                        report.capped = true;
                        return Ok(());
                    }
                    let profile = guesser.ready()?;
                    let paths: Vec<PathBuf> = todo.iter().map(|t| t.1.clone()).collect();
                    let layers = self.core.read_layers(self.job, self.ev, &paths)?;
                    report.rounds += 1;
                    let sizes: Vec<(PhotoId, (u32, u32))> =
                        todo.iter().map(|t| (t.0, t.2)).collect();
                    let picks = round_sample(&sizes, &guessed.done, profile.sample);
                    let sample: Vec<Unmatched> = picks
                        .iter()
                        .filter_map(|id| todo.iter().find(|t| t.0 == *id).cloned())
                        .collect();
                    let worked = guessed.worked;
                    let mut drawings = self
                        .guess_round(guesser, &sample, &layers, &mut guessed)?
                        .into_iter();
                    if let Some(e) = guessed.broken() {
                        return Err(e);
                    }
                    // A round in which no guess found anything ends the search; one whose
                    // guesses all failed says nothing, and the next round samples other photos.
                    let Some(best) = drawings.next() else {
                        if guessed.worked == worked {
                            continue;
                        }
                        return Ok(());
                    };
                    queue.extend(drawings);
                    best
                }
            };
            if self.group_from(&drawing)?.is_some() {
                report.new_groups += 1;
            }
        }
    }

    /// Steps 2 to 4, counting into `report` as they go.
    fn steps(&self, guesser: &dyn FirstGuess, report: &mut FindReport) -> Result<()> {
        self.existing_groups()?;
        report.new_groups += self.saved_watermarks()?;
        self.rounds(guesser, report)
    }
}

/// The group a saved watermark makes: its frame (the template's reference size, no photo), its
/// shape (the saved placement at the frame's edit size), where it came from and the template.
fn saved_group(w: &SavedWatermark) -> Option<(Frame, Area, SavedFrom, Learned)> {
    let t = &w.template;
    let placed = saved_placement(t)?;
    let (ew, eh) = edit_size(t.ref_w, t.ref_h);
    let shape = Area::from_mask(&mask::binarize(&mask::resize_any(&placed, ew, eh)));
    Some((
        Frame {
            size: (t.ref_w, t.ref_h),
            photo: None,
        },
        shape,
        SavedFrom {
            id: w.id.clone(),
            name: w.name.clone(),
        },
        Learned {
            on: None,
            spot: Spot::IDENTITY,
            template: Arc::new(t.clone()),
        },
    ))
}

/// Stores one photo found by a pass, when it is still new, in no group and not the person's,
/// and the group is open to finding (a saved watermark's group is made with its first photo).
fn store_join(
    s: &mut Session,
    into: &JoinTo,
    id: PhotoId,
    spot: Spot,
    score: f32,
    how: JoinAs,
) -> bool {
    if !s.board.still_new(&s.photos, id) {
        return false;
    }
    let n = match into {
        JoinTo::Group(n) => *n,
        JoinTo::Saved { made, new } => {
            let mut made = lock(made);
            match *made {
                Some(n) => n,
                None => {
                    let Some((frame, shape, saved, learned)) = lock(new).take() else {
                        return false;
                    };
                    let n = s.board.add_found_group(frame, shape, Some(saved), learned);
                    *made = Some(n);
                    n
                }
            }
        }
    };
    s.board.open_to_finding(n)
        && s.board
            .join_found(&s.photos, id, n, spot, score, how)
            .is_ok()
}

/// Sets `finding` back to false on every way out of a finding.
struct FindingFlag<'a>(&'a AppCore);

impl Drop for FindingFlag<'_> {
    fn drop(&mut self) {
        self.0.held(|s| {
            if s.board.finding {
                s.board.finding = false;
                s.board.bump();
            }
        });
    }
}

impl AppCore {
    /// The background job: sorts the new photos (readable, not looked at yet) into watermark
    /// groups on the board while the person works on it. In this order: the groups that have
    /// a drawing take the new photos they are found on; each saved watermark found on a spread
    /// of them takes those it is found on, into one group named after it; then rounds of first
    /// guesses on samples of what is left make the other groups, each from the best guess of
    /// its round (the other guesses that found something are tried next, before a new
    /// sample), until no guess of a round finds anything, no photo is left, or [`ROUND_CAP`]
    /// rounds were made. The finder models are loaded ([`ProgressEvent::LoadingModels`]) only
    /// when a round needs a first guess, with [`FindProfile::light`] when the segmenter runs
    /// on the processor.
    ///
    /// Reports [`ProgressEvent::Finding`]: 0.0 first, never going back, one event per new group
    /// (sent before the group's matching starts) and per photo matched, 1.0 last. While it
    /// runs every other job fails with [`AppError::FindingRuns`]; the board calls work
    /// alongside it (see the module notes). Stopped, it returns with `stopped` set and keeps
    /// what was found; the photos it did not sort stay new. Every new photo is looked at once
    /// it ends otherwise.
    pub fn find_groups(&self, ev: Events) -> Result<FindReport> {
        let job = self.jobs.start_background()?;
        let models = Models {
            core: self,
            job: &job,
            ev,
            loaded: Mutex::new(None),
        };
        self.find_in(&job, ev, &models)
    }

    /// [`AppCore::find_groups`] with `guess` instead of the finder's models (no model is
    /// loaded), with the profile of [`AppCore::set_find_profile`], else the full one.
    #[doc(hidden)]
    pub fn find_groups_with(&self, ev: Events, guess: GuessFn) -> Result<FindReport> {
        let job = self.jobs.start_background()?;
        let given = Given {
            guess,
            profile: lock(&self.find_profile)
                .clone()
                .unwrap_or_else(FindProfile::full),
        };
        self.find_in(&job, ev, &given)
    }

    /// The profile finding takes instead of the one for this machine (`None`: the machine's).
    #[doc(hidden)]
    pub fn set_find_profile(&self, p: Option<FindProfile>) {
        *lock(&self.find_profile) = p;
    }

    fn find_in(&self, job: &Job, ev: Events, guesser: &dyn FirstGuess) -> Result<FindReport> {
        let mut report = FindReport {
            stopped: false,
            capped: false,
            rounds: 0,
            new_groups: 0,
        };
        let new: Vec<PhotoId> = self.held(|s| {
            s.photos
                .infos()
                .iter()
                .map(|i| i.id)
                .filter(|&id| s.board.still_new(&s.photos, id))
                .collect()
        });
        if new.is_empty() {
            return Ok(report);
        }
        self.held(|s| {
            s.board.finding = true;
            s.board.closed.clear();
            s.board.bump();
        });
        let _flag = FindingFlag(self);
        let run = Run {
            core: self,
            job,
            ev,
            new: new.iter().copied().collect(),
            progress: Mutex::new(Progress::default()),
        };
        run.emit(false);
        report.stopped = stop_is_fine(run.steps(guesser, &mut report))?;
        self.held(|s| {
            if !report.stopped {
                // Every new photo was reached: the ones left are Not grouped.
                s.board.looked.extend(new.iter().copied());
            }
            s.board.finding = false;
            s.board.bump();
        });
        run.emit(true);
        Ok(report)
    }

    /// Looks for group `group`'s watermark in the readable Not grouped photos (a job): reads
    /// the layers of the group's photos and those, matches the group's drawing over them
    /// ([`ProgressEvent::Matching`]) and joins each photo it is found on, as matching joins,
    /// if the photo is still in Not grouped and the person did not place it meanwhile. One undo
    /// step takes back every photo it joined that the person did not move or settle while it
    /// ran. Returns how many joined; a stop keeps those.
    /// Fails with [`AppError::NothingToRemove`] when the group has no drawing.
    pub fn look_for_more(&self, group: u32, ev: Events) -> Result<u32> {
        let job = self.jobs.start()?;
        self.held(|s| {
            let g = s.board.group(group)?;
            if g.shape.is_empty() {
                return Err(AppError::NothingToRemove);
            }
            Ok(())
        })?;
        let learned = self
            .learned_of(&job, group)?
            .ok_or(AppError::NothingToRemove)?;
        let (todo, read, current) = self.held(|s| {
            let mut todo: Vec<Unmatched> = Vec::new();
            let mut read: Vec<(PhotoId, PathBuf)> = Vec::new();
            for (i, p) in s.photos.infos().into_iter().zip(s.photos.paths()) {
                if i.problem.is_some() {
                    continue;
                }
                match s.board.members.get(&i.id) {
                    None => {
                        read.push((i.id, p.clone()));
                        todo.push((i.id, p, (i.width, i.height)));
                    }
                    Some(m) if m.group == group => read.push((i.id, p)),
                    Some(_) => {}
                }
            }
            (todo, read, s.board.current)
        });
        let paths: Vec<PathBuf> = read.into_iter().map(|r| r.1).collect();
        let layers = self.read_layers(&job, ev, &paths)?;
        let prior = PositionPrior::new(&learned.template, &layers);
        // The photos asked about are matched whoever placed them: from now on only a move of
        // the person's makes one theirs again, and that move wins.
        let was_owned: Vec<PhotoId> = self.held(|s| {
            let ids: Vec<PhotoId> = todo
                .iter()
                .map(|t| t.0)
                .filter(|id| s.board.owned.contains(id))
                .collect();
            for id in &ids {
                s.board.owned.remove(id);
            }
            ids
        });
        let total = todo.len() as u32;
        let joined = Mutex::new(Vec::new());
        ev(ProgressEvent::Matching { done: 0, total });
        let r = on_half_the_cores(
            &todo,
            |(id, path, _)| {
                job.check()?;
                let img = match self.prepared(*id, path) {
                    Ok(img) => img,
                    Err(e) => {
                        self.note_unreadable(*id, &e);
                        return Ok(());
                    }
                };
                let r = match_in(&learned.template, prior.as_ref(), &img, job.flag());
                job.check()?;
                if let Some(how) = join_as(&r) {
                    let spot = spot_of(&learned, &r);
                    let stored = self.held(|s| {
                        let free = !s.board.members.contains_key(id)
                            && !s.board.owned.contains(id)
                            && s.board.group(group).is_ok();
                        free && s
                            .board
                            .join_found(&s.photos, *id, group, spot, r.confidence, how)
                            .is_ok()
                    });
                    if stored {
                        lock(&joined).push(*id);
                    }
                }
                Ok(())
            },
            |done| ev(ProgressEvent::Matching { done, total }),
        );
        let joined = joined.into_inner().unwrap_or_else(|e| e.into_inner());
        self.held(|s| {
            // A photo the person moved or settled during the pass has its own undo step, made
            // before this one: undoing this one leaves it where the person put it.
            let untouched: Vec<PhotoId> = joined
                .iter()
                .copied()
                .filter(|id| !s.board.owned.contains(id))
                .collect();
            s.board.owned.extend(was_owned);
            s.board.push_joined(&untouched, current);
        });
        stop_is_fine(r)?;
        Ok(joined.len() as u32)
    }

    /// Group `n`'s learned drawing: the one it has, else one learned now and kept while the
    /// shape stays the one it was learned from: the frame photo with the shape at its spot, or
    /// for a group whose frame photo is not in it, its best-scoring photo. `None` when the
    /// group has no drawing or no photo to learn it on.
    pub(super) fn learned_of(&self, job: &Job, n: u32) -> Result<Option<Learned>> {
        enum Have {
            Nothing,
            Learned(Learned),
            /// The photo to learn on (id, spot, file, size), the shape and the frame's size.
            Learn(LearnOn, Arc<Area>, (u32, u32)),
        }
        type LearnOn = (PhotoId, Spot, (PathBuf, (u32, u32)));
        let have = self.held(|s| -> Result<Have> {
            let g = s.board.group(n)?;
            if g.shape.is_empty() {
                return Ok(Have::Nothing);
            }
            if let Some(l) = &g.learned {
                return Ok(Have::Learned(l.clone()));
            }
            let readable = |id: PhotoId| {
                s.photos
                    .get(id)
                    .filter(|e| e.info.problem.is_none())
                    .map(|e| (e.path.clone(), (e.info.width, e.info.height)))
            };
            let frame_photo = g.frame.photo.as_ref().map(|f| f.0);
            let member = |id: PhotoId| s.board.members.get(&id).filter(|m| m.group == n);
            let on = frame_photo
                .and_then(|id| Some((id, member(id)?.spot, readable(id)?)))
                .or_else(|| {
                    s.board
                        .members
                        .iter()
                        .filter(|(_, m)| m.group == n)
                        .filter_map(|(&id, m)| Some((id, m.spot, m.score, readable(id)?)))
                        .max_by(|a, b| a.2.total_cmp(&b.2).then(b.0.cmp(&a.0)))
                        .map(|(id, spot, _, r)| (id, spot, r))
                });
            Ok(match on {
                Some(on) => Have::Learn(on, g.shape.clone(), g.frame.size),
                None => Have::Nothing,
            })
        })?;
        let ((id, spot, (path, (pw, ph))), shape, (fw, fh)) = match have {
            Have::Nothing => return Ok(None),
            Have::Learned(learned) => return Ok(Some(learned)),
            Have::Learn(on, shape, frame) => (on, shape, frame),
        };
        job.check()?;
        let photo = match load(&path) {
            Ok(p) => p,
            Err(e) => {
                self.note_unreadable(id, &e.into());
                return Ok(None);
            }
        };
        let (ew, eh) = edit_size(fw, fh);
        let to_photo = Spot::scale(fw as f32 / ew as f32, fh as f32 / eh as f32).then(&spot);
        let area = shape.warp(&to_photo, pw, ph).to_full();
        let template = build_template(&photo.rgb, &area);
        if template.pieces.is_empty() {
            return Ok(None);
        }
        let learned = Learned {
            on: Some(id),
            spot,
            template: Arc::new(template),
        };
        self.held(|s| {
            if let Ok(g) = s.board.group_mut(n)
                && g.learned.is_none()
                && Arc::ptr_eq(&g.shape, &shape)
            {
                g.learned = Some(learned.clone());
            }
        });
        Ok(Some(learned))
    }

    /// Photo `id` prepared for matching, from the cache or read now (without the cache lock).
    fn prepared(&self, id: PhotoId, path: &std::path::Path) -> Result<Arc<MatchImage>> {
        if let Some(img) = lock(&self.match_cache).get(id) {
            return Ok(img);
        }
        let img = puw_core::prepare(path)?;
        Ok(lock(&self.match_cache).insert(id, img))
    }

    /// Keeps photo `id`, read already, prepared for matching unless it is.
    fn keep_prepared(&self, id: PhotoId, photo: &LoadedPhoto) {
        if lock(&self.match_cache).get(id).is_none() {
            let img = MatchImage::new(&photo.rgb);
            lock(&self.match_cache).insert(id, img);
        }
    }

    /// Notes the problem of photo `id`, which could not be read: it joins nothing.
    fn note_unreadable(&self, id: PhotoId, e: &AppError) {
        let problem = Problem::of(e).unwrap_or(Problem::Damaged);
        self.held(|s| s.photos.set_problem(id, problem));
    }

    /// How many photos were prepared for matching so far, for tests.
    #[doc(hidden)]
    pub fn photos_prepared(&self) -> usize {
        lock(&self.match_cache).prepared()
    }

    /// Sets the memory budget of the prepared photos, for tests.
    #[doc(hidden)]
    pub fn set_match_cache_budget(&self, bytes: usize) {
        lock(&self.match_cache).set_budget(bytes);
    }

    /// The longest the finding (or "Look for this watermark") held the session lock, for tests.
    #[doc(hidden)]
    pub fn longest_session_hold(&self) -> Duration {
        Duration::from_nanos(self.longest_hold.load(Ordering::Relaxed))
    }

    /// Runs `f` with the session locked and notes how long it was held.
    pub(crate) fn held<T>(&self, f: impl FnOnce(&mut Session) -> T) -> T {
        let mut s = self.session();
        let start = std::time::Instant::now();
        let out = f(&mut s);
        let took = start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        drop(s);
        self.longest_hold.fetch_max(took, Ordering::Relaxed);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[(PhotoId, (u32, u32))]) -> Vec<PhotoId> {
        v.iter().map(|p| p.0).collect()
    }

    #[test]
    fn round_sample_one_size() {
        let photos: Vec<_> = (0..10).map(|i| (i, (40, 30))).collect();
        let want: Vec<PhotoId> = puw_core::representative_sample(10)
            .into_iter()
            .map(|i| i as PhotoId)
            .collect();
        assert_eq!(round_sample(&photos, &HashSet::new(), 3), want);
    }

    #[test]
    fn round_sample_largest_size_first() {
        let (a, b) = ((60, 40), (40, 60));
        // B first in the list, but A has more photos.
        let mut photos = vec![(100, b), (101, b)];
        photos.extend((0..6).map(|i| (i, a)));
        let picks = round_sample(&photos, &HashSet::new(), 3);
        let size = |id: PhotoId| photos.iter().find(|p| p.0 == id).unwrap().1;
        assert_eq!(
            picks.iter().map(|&id| size(id)).collect::<Vec<_>>(),
            [a, b, a]
        );
        // A's two picks spread over its six photos, B's one over its two.
        assert_eq!(picks, vec![1, 101, 4]);
        // Ties go by first appearance: B first, each size's one pick the later of its two.
        let tie = vec![(1, b), (2, a), (3, b), (4, a)];
        assert_eq!(round_sample(&tie, &HashSet::new(), 2), vec![3, 4]);
        assert_eq!(
            ids(&tie).len(),
            round_sample(&tie, &HashSet::new(), 9).len()
        );
    }

    #[test]
    fn round_sample_skips_guessed() {
        let photos: Vec<_> = (0..6).map(|i| (i, (40, 30))).collect();
        let skip: HashSet<PhotoId> = [1, 4].into();
        let picks = round_sample(&photos, &skip, 3);
        assert_eq!(picks.len(), 3);
        assert!(picks.iter().all(|id| !skip.contains(id)), "{picks:?}");
        let all: HashSet<PhotoId> = (0..6).collect();
        assert!(round_sample(&photos, &all, 3).is_empty());
    }

    #[test]
    fn round_sample_cap_one() {
        let (a, b) = ((60, 40), (40, 60));
        let photos = vec![(1, b), (2, a), (3, a), (4, a), (5, b)];
        // The middle photo of the largest size.
        assert_eq!(round_sample(&photos, &HashSet::new(), 1), vec![3]);
    }

    #[test]
    fn profile_follows_the_device() {
        let report = |segmenter| DeviceReport {
            segmenter,
            lama: None,
            face: None,
        };
        let cpu = report(Some(Backend::Cpu {
            reason: puw_core::CpuReason::NotRequested,
        }));
        assert_eq!(profile_for(&cpu).sample, FindProfile::light().sample);
        assert_eq!(
            profile_for(&cpu).guess.long_sides,
            FindProfile::light().guess.long_sides
        );
        for name in ["Core ML", "DirectML"] {
            let gpu = report(Some(Backend::Gpu {
                name: name.into(),
                share: None,
            }));
            assert_eq!(profile_for(&gpu).sample, FindProfile::full().sample);
            assert_eq!(
                profile_for(&gpu).guess.long_sides,
                FindProfile::full().guess.long_sides
            );
        }
    }
}
