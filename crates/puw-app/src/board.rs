//! The groups board: groups, their members and spots, picks and undo, as plain data and the
//! rules that keep them consistent. Nothing here reads a file; `AppCore` calls it with the
//! photo list and does the locking (see `core/board.rs`).
//!
//! A group is one shape drawn in its frame (the reference photo's coordinates) plus a spot
//! (move, size, turn) for every member photo. A photo is in at most one group.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use puw_core::{Error, WatermarkTemplate};
use serde::{Deserialize, Serialize};

use crate::Result;
use crate::area::Area;
use crate::images::edit_size;
use crate::jobs::GroupCount;
use crate::photos::{PhotoId, PhotoList};
use crate::spot::Spot;

/// How many person actions undo can take back.
pub(crate) const UNDO_DEPTH: usize = 50;

/// A matching `Unsure` this close to the shared spot (as a share of the photo's long side) is a
/// yellow check.
const LIKELY_SHARE: f32 = 0.01;

/// What a spot is relative to: the native upright size of the photo (or saved watermark) a
/// group's shape was drawn in, plus that photo when there is one (its path stays when the photo
/// leaves the list).
#[derive(Debug, Clone)]
pub(crate) struct Frame {
    pub size: (u32, u32),
    pub photo: Option<(PhotoId, PathBuf)>,
}

/// The saved watermark a group was started from.
#[derive(Debug, Clone)]
pub(crate) struct SavedFrom {
    /// Not read: saving an edited group makes a new saved watermark and leaves this one.
    #[allow(dead_code)]
    pub id: String,
    pub name: String,
}

/// What matching learned from a group's shape: the template was built on photo `on`, and `spot`
/// is where the group's drawing sits on that photo (frame native pixels to its native pixels). A
/// match transform `T` gives the spot `spot.then(&from_transform(T))`. "Move drawing on all
/// photos" moves `spot` with the members, so photos found later land at the moved place; a move
/// on one photo leaves it. For a saved watermark used as it is, `on` is `None` and `spot` the
/// identity.
#[derive(Debug, Clone)]
pub(crate) struct Learned {
    pub on: Option<PhotoId>,
    pub spot: Spot,
    pub template: Arc<WatermarkTemplate>,
}

#[derive(Debug, Clone)]
pub(crate) struct Group {
    pub number: u32,
    pub frame: Frame,
    /// At the frame's edit size, as the editor sends it.
    pub shape: Arc<Area>,
    pub saved: Option<SavedFrom>,
    pub edited: bool,
    /// Dropped whenever the shape changes, and only then; "Move drawing on all photos" moves its
    /// spot.
    pub learned: Option<Learned>,
}

impl Group {
    pub fn edit_size(&self) -> (u32, u32) {
        edit_size(self.frame.size.0, self.frame.size.1)
    }

    /// The map from this group's shape (at the frame's edit size) to a photo's native pixels,
    /// given the photo's spot: the frame's edit pixels to its native pixels, then the spot.
    pub fn to_photo(&self, spot: &Spot) -> Spot {
        let ((fw, fh), (ew, eh)) = (self.frame.size, self.edit_size());
        Spot::scale(fw as f32 / ew.max(1) as f32, fh as f32 / eh.max(1) as f32).then(spot)
    }
}

/// A picked photo the cleaning works on: where to read it and where its group's shape lands.
#[derive(Debug, Clone)]
pub(crate) struct CleanItem {
    pub id: PhotoId,
    pub path: PathBuf,
    pub name: String,
    /// The photo's native upright size.
    pub size: (u32, u32),
    pub shape: Arc<Area>,
    /// From the shape's pixels (the frame's edit size) to the photo's native pixels.
    pub to_photo: Spot,
}

/// A photo in a group.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Member {
    pub group: u32,
    /// Frame native pixels to the photo's native pixels.
    pub spot: Spot,
    /// Where matching found it, or where it was dropped.
    pub start: Spot,
    /// "?": the person has to look before the photo is cleaned.
    pub unsure: bool,
    /// Yellow check: matching `Unsure` within 1 % of the shared spot. Never with `unsure`.
    pub likely: bool,
    pub score: f32,
}

/// How finding (or matching) joins a photo to a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum JoinAs {
    /// Found: no mark.
    Found,
    /// Unsure: a yellow check at the shared spot, "?" elsewhere.
    Unsure,
    /// "?" wherever it is: the pieces were placed apart, or a guess found nowhere else.
    Ask,
}

/// What one action of the person changed, to put back exactly that.
#[derive(Debug, Clone)]
pub(crate) struct UndoStep {
    photos: Vec<(PhotoId, Option<Member>)>,
    current: Option<u32>,
    created: Vec<u32>,
    /// "Move drawing on all photos": the group and the move (frame native pixels), which also
    /// moved its learned spot.
    moved_all: Option<(u32, Spot)>,
}

impl UndoStep {
    fn new(current: Option<u32>) -> UndoStep {
        UndoStep {
            photos: Vec::new(),
            current,
            created: Vec::new(),
            moved_all: None,
        }
    }

    /// The action changed something on the board: a group was made, or a photo's place, spot
    /// or mark is not what the step holds.
    fn changed_since(&self, members: &HashMap<PhotoId, Member>) -> bool {
        !self.created.is_empty()
            || self
                .photos
                .iter()
                .any(|(id, before)| members.get(id) != before.as_ref())
    }

    fn is_empty(&self) -> bool {
        self.photos.is_empty() && self.created.is_empty()
    }
}

#[derive(Debug)]
pub(crate) struct Board {
    pub groups: Vec<Group>,
    pub members: HashMap<PhotoId, Member>,
    pub current: Option<u32>,
    pub next_number: u32,
    /// Photos finding has looked at.
    pub looked: HashSet<PhotoId>,
    /// Photos the person placed or settled; finding never moves them.
    pub owned: HashSet<PhotoId>,
    pub unpicked: HashSet<PhotoId>,
    /// Where matching found a photo's watermark for a group, and with what score.
    pub found: HashMap<(PhotoId, u32), (Spot, f32)>,
    pub undo: Vec<UndoStep>,
    pub finding: bool,
    /// Groups the person emptied while finding runs: finding adds no more photos to them, until
    /// an undo puts photos back into one.
    pub closed: HashSet<u32>,
    pub revision: u64,
}

impl Default for Board {
    fn default() -> Board {
        Board {
            groups: Vec::new(),
            members: HashMap::new(),
            current: None,
            next_number: 1,
            looked: HashSet::new(),
            owned: HashSet::new(),
            unpicked: HashSet::new(),
            found: HashMap::new(),
            undo: Vec::new(),
            finding: false,
            closed: HashSet::new(),
            revision: 0,
        }
    }
}

// ---- What the interface gets ----

/// Where photos go in [`crate::AppCore::move_photos`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MoveTo {
    Group(u32),
    NotGrouped,
    NewGroup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardPhoto {
    pub id: PhotoId,
    pub unsure: bool,
    pub likely: bool,
    pub moved: bool,
    pub picked: bool,
    /// From the frame's edit image to this photo's edit image.
    pub spot: Spot,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardGroup {
    pub number: u32,
    pub saved_name: Option<String>,
    pub edited: bool,
    pub has_drawing: bool,
    pub can_save: bool,
    /// Yellow checks.
    pub likely: u32,
    /// The frame's edit size.
    pub frame: FrameSize,
    pub photos: Vec<BoardPhoto>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardState {
    pub groups: Vec<BoardGroup>,
    pub not_grouped: Vec<PhotoId>,
    /// New photos in no group while finding runs.
    pub still_looking: Vec<PhotoId>,
    pub unreadable: Vec<PhotoId>,
    pub current: Option<u32>,
    pub can_undo: bool,
    /// Members with "?".
    pub unsure: u32,
    /// Listed groups with photos and an empty shape.
    pub no_drawing: Vec<u32>,
    pub finding: bool,
    pub revision: u64,
}

// ---- Rules ----

fn no_group(n: u32) -> crate::AppError {
    Error::InvalidInput(format!("no group {n}")).into()
}

fn no_photo(id: PhotoId) -> crate::AppError {
    Error::InvalidInput(format!("no photo with id {id}")).into()
}

fn size_of(photos: &PhotoList, id: PhotoId) -> Result<(u32, u32)> {
    let e = photos.get(id).ok_or_else(|| no_photo(id))?;
    Ok((e.info.width, e.info.height))
}

/// A photo that is in the list and can be read: only such photos join groups.
fn readable_size(photos: &PhotoList, id: PhotoId) -> Result<(u32, u32)> {
    let e = photos.get(id).ok_or_else(|| no_photo(id))?;
    if e.info.problem.is_some() {
        return Err(Error::InvalidInput(format!("photo {id} cannot be read")).into());
    }
    Ok((e.info.width, e.info.height))
}

impl Board {
    pub fn bump(&mut self) {
        self.revision += 1;
    }

    pub fn group(&self, n: u32) -> Result<&Group> {
        self.groups
            .iter()
            .find(|g| g.number == n)
            .ok_or_else(|| no_group(n))
    }

    pub fn group_mut(&mut self, n: u32) -> Result<&mut Group> {
        self.groups
            .iter_mut()
            .find(|g| g.number == n)
            .ok_or_else(|| no_group(n))
    }

    /// The spot that carries group `n`'s shape onto a photo of `photo` pixels when nothing is
    /// known about it: the frame photo's spot (identity without one) for a photo of the frame's
    /// size, else that spot scaled to fit the photo about the shape's centre.
    pub fn dropped_spot(&self, n: u32, photo: (u32, u32)) -> Result<Spot> {
        let g = self.group(n)?;
        let base = g
            .frame
            .photo
            .as_ref()
            .and_then(|(id, _)| self.members.get(id))
            .filter(|m| m.group == n)
            .map_or(Spot::IDENTITY, |m| m.spot);
        let (rw, rh) = g.frame.size;
        if photo == g.frame.size {
            return Ok(base);
        }
        let (rw, rh) = (rw.max(1) as f32, rh.max(1) as f32);
        let (pw, ph) = (photo.0 as f32, photo.1 as f32);
        let centre = match g.shape.bounds() {
            Some([x, y, w, h]) => {
                let (ew, eh) = g.edit_size();
                (
                    (x as f32 + w as f32 / 2.0) * rw / ew.max(1) as f32,
                    (y as f32 + h as f32 / 2.0) * rh / eh.max(1) as f32,
                )
            }
            None => (rw / 2.0, rh / 2.0),
        };
        let (cx, cy) = base.apply(centre.0, centre.1);
        let s = (pw / rw).min(ph / rh);
        Ok(base
            .then(&Spot::shift(-cx, -cy))
            .then(&Spot::scale(s, s))
            .then(&Spot::shift(cx * pw / rw, cy * ph / rh)))
    }

    /// The step for an action that is about to change photos `ids`: what they are now.
    fn step_for(&self, ids: &[PhotoId]) -> UndoStep {
        let mut step = UndoStep::new(self.current);
        for &id in ids {
            if !step.photos.iter().any(|(i, _)| *i == id) {
                step.photos.push((id, self.members.get(&id).cloned()));
            }
        }
        step
    }

    /// The groups photos `ids` are in now.
    fn groups_of(&self, ids: impl IntoIterator<Item = PhotoId>) -> HashSet<u32> {
        ids.into_iter()
            .filter_map(|id| self.members.get(&id).map(|m| m.group))
            .collect()
    }

    /// While finding runs, every group of `before` that has no photo left is closed to it.
    fn close_emptied(&mut self, before: HashSet<u32>) {
        if !self.finding {
            return;
        }
        for n in before {
            if !self.members.values().any(|m| m.group == n) {
                self.closed.insert(n);
            }
        }
    }

    fn push_undo(&mut self, step: UndoStep) {
        self.undo.push(step);
        if self.undo.len() > UNDO_DEPTH {
            self.undo.remove(0);
        }
    }

    /// One undo step for the photos `ids` that "Look for this watermark" joined from Not
    /// grouped (with `current` the current group when it started). None joined: no step.
    pub fn push_joined(&mut self, ids: &[PhotoId], current: Option<u32>) {
        if ids.is_empty() {
            return;
        }
        let mut step = UndoStep::new(current);
        step.photos = ids.iter().map(|&id| (id, None)).collect();
        self.push_undo(step);
    }

    /// Takes back the last action of the person. False when there is none. A group that gets
    /// photos back is open to finding again.
    pub fn undo_move(&mut self) -> bool {
        let Some(step) = self.undo.pop() else {
            return false;
        };
        let emptied = self.groups_of(step.photos.iter().map(|p| p.0));
        if let Some((n, delta)) = step.moved_all
            && let Some(back) = delta.inverse()
            && let Ok(g) = self.group_mut(n)
            && let Some(l) = &mut g.learned
        {
            l.spot = back.then(&l.spot);
        }
        let ids: Vec<PhotoId> = step.photos.iter().map(|p| p.0).collect();
        for (id, before) in step.photos {
            match before {
                Some(m) => {
                    self.members.insert(id, m);
                }
                None => {
                    self.members.remove(&id);
                }
            }
            self.owned.insert(id);
        }
        self.current = step.current;
        for n in step.created {
            if !self.members.values().any(|m| m.group == n) {
                self.groups.retain(|g| g.number != n);
            }
        }
        for n in self.groups_of(ids) {
            self.closed.remove(&n);
        }
        self.close_emptied(emptied);
        self.bump();
        true
    }

    /// Moves photos by the person's hand. Returns the new group's number for `NewGroup`.
    pub fn move_photos(
        &mut self,
        photos: &PhotoList,
        ids: &[PhotoId],
        to: MoveTo,
    ) -> Result<Option<u32>> {
        let mut unique: Vec<PhotoId> = Vec::new();
        for &id in ids {
            if !unique.contains(&id) {
                unique.push(id);
            }
        }
        let ids = unique;
        let sizes = ids
            .iter()
            .map(|&id| match to {
                MoveTo::NotGrouped => size_of(photos, id),
                _ => readable_size(photos, id),
            })
            .collect::<Result<Vec<_>>>()?;
        match to {
            MoveTo::Group(n) => {
                self.group(n)?;
            }
            MoveTo::NewGroup if ids.is_empty() => {
                return Err(Error::InvalidInput("no photo to start a group".into()).into());
            }
            _ => {}
        }

        let mut step = self.step_for(&ids);
        let emptied = self.groups_of(ids.iter().copied());
        let target = match to {
            MoveTo::NotGrouped => None,
            MoveTo::Group(n) => Some(n),
            MoveTo::NewGroup => {
                let number = self.next_number;
                self.next_number += 1;
                let size = sizes[0];
                let (ew, eh) = edit_size(size.0, size.1);
                let path = photos
                    .get(ids[0])
                    .map(|e| e.path.clone())
                    .unwrap_or_default();
                self.groups.push(Group {
                    number,
                    frame: Frame {
                        size,
                        photo: Some((ids[0], path)),
                    },
                    shape: Arc::new(Area::empty(ew, eh)),
                    saved: None,
                    edited: false,
                    learned: None,
                });
                self.current = Some(number);
                step.created.push(number);
                Some(number)
            }
        };

        match target {
            None => {
                for &id in &ids {
                    self.members.remove(&id);
                }
            }
            Some(n) => {
                // The frame photo first: the others are dropped relative to its spot.
                let frame_photo = self.group(n)?.frame.photo.as_ref().map(|f| f.0);
                let mut order: Vec<usize> = (0..ids.len()).collect();
                order.sort_by_key(|&i| Some(ids[i]) != frame_photo);
                for i in order {
                    self.join_by_hand(n, ids[i], sizes[i], frame_photo == Some(ids[i]));
                }
            }
        }
        self.owned.extend(ids.iter().copied());
        self.close_emptied(emptied);
        // A move that changed nothing (no photo, a photo dropped where it is) is no undo step.
        if step.changed_since(&self.members) {
            self.push_undo(step);
        }
        self.bump();
        Ok(if matches!(to, MoveTo::NewGroup) {
            target
        } else {
            None
        })
    }

    fn join_by_hand(&mut self, n: u32, id: PhotoId, size: (u32, u32), is_frame_photo: bool) {
        if let Some(m) = self.members.get_mut(&id)
            && m.group == n
        {
            // Dropping onto its own group settles it.
            m.unsure = false;
            m.likely = false;
            return;
        }
        let member = if is_frame_photo {
            Member {
                group: n,
                spot: Spot::IDENTITY,
                start: Spot::IDENTITY,
                unsure: false,
                likely: false,
                score: 1.0,
            }
        } else if let Some(&(spot, score)) = self.found.get(&(id, n)) {
            Member {
                group: n,
                spot,
                start: spot,
                unsure: false,
                likely: false,
                score,
            }
        } else {
            let spot = self.dropped_spot(n, size).unwrap_or(Spot::IDENTITY);
            Member {
                group: n,
                spot,
                start: spot,
                unsure: true,
                likely: false,
                score: 1.0,
            }
        };
        self.members.insert(id, member);
    }

    /// Joins as matching (and finding) does: the photo is looked at and not owned. A matching
    /// `Unsure` within 1 % of the shared spot (the dropped spot for the photo's size) is a
    /// yellow check, elsewhere "?"; [`JoinAs::Ask`] is always "?".
    pub fn join_found(
        &mut self,
        photos: &PhotoList,
        id: PhotoId,
        n: u32,
        spot: Spot,
        score: f32,
        how: JoinAs,
    ) -> Result<()> {
        let size = readable_size(photos, id)?;
        let shared = self.dropped_spot(n, size)?;
        let frame = self.group(n)?.frame.size;
        let tol = LIKELY_SHARE * size.0.max(size.1) as f32;
        let likely = how == JoinAs::Unsure && spot.close_to(&shared, frame, tol);
        self.found.insert((id, n), (spot, score));
        self.looked.insert(id);
        self.members.insert(
            id,
            Member {
                group: n,
                spot,
                start: spot,
                unsure: how != JoinAs::Found && !likely,
                likely,
                score,
            },
        );
        self.bump();
        Ok(())
    }

    /// A new photo in no group that the person has not placed: finding may still sort it.
    pub fn still_new(&self, photos: &PhotoList, id: PhotoId) -> bool {
        photos.get(id).is_some_and(|e| e.info.problem.is_none())
            && !self.looked.contains(&id)
            && !self.members.contains_key(&id)
            && !self.owned.contains(&id)
    }

    /// Finding may add photos to group `n`: it exists and the person did not empty it.
    pub fn open_to_finding(&self, n: u32) -> bool {
        self.groups.iter().any(|g| g.number == n) && !self.closed.contains(&n)
    }

    /// Settles the "?" of group `n`'s frame photo `id` once a matching pass of the group ended:
    /// the frame of a drawing finding made from its own guess has a "?" from the start, and it
    /// stays unless another photo joined the group as Found or as a yellow check (photos the
    /// person placed do not count). A frame photo with no "?" is left as it is: a later pass
    /// never puts one back. So is a frame photo the person moved or settled. True when its mark
    /// changed.
    pub fn settle_frame(&mut self, n: u32, id: PhotoId) -> bool {
        if self.owned.contains(&id) {
            return false;
        }
        let confirmed = self
            .members
            .iter()
            .any(|(&i, m)| i != id && m.group == n && !m.unsure && !self.owned.contains(&i));
        let Some(m) = self.members.get_mut(&id).filter(|m| m.group == n) else {
            return false;
        };
        if !m.unsure || !confirmed {
            return false;
        }
        m.unsure = false;
        m.likely = false;
        self.bump();
        true
    }

    /// A new group made by finding (not an action of the person: no undo step), the current
    /// one when there is none. Returns its number.
    pub fn add_found_group(
        &mut self,
        frame: Frame,
        shape: Area,
        saved: Option<SavedFrom>,
        learned: Learned,
    ) -> u32 {
        let number = self.next_number;
        self.next_number += 1;
        self.groups.push(Group {
            number,
            frame,
            shape: Arc::new(shape),
            saved,
            edited: false,
            learned: Some(learned),
        });
        if self.current.is_none() {
            self.current = Some(number);
        }
        self.bump();
        number
    }

    /// The groups with photos and their counts, and the new photos in no group yet, for the
    /// finding's progress.
    pub fn finding_counts(&self, photos: &PhotoList) -> (Vec<GroupCount>, u32) {
        let mut counts: HashMap<u32, u32> = HashMap::new();
        let mut left = 0;
        for info in photos.infos() {
            if info.problem.is_some() {
                continue;
            }
            match self.members.get(&info.id) {
                Some(m) if self.groups.iter().any(|g| g.number == m.group) => {
                    *counts.entry(m.group).or_default() += 1;
                }
                _ => left += u32::from(self.is_looking_at(info.id)),
            }
        }
        let groups = self
            .groups
            .iter()
            .filter_map(|g| {
                counts.get(&g.number).map(|&photos| GroupCount {
                    number: g.number,
                    photos,
                })
            })
            .collect();
        (groups, left)
    }

    /// A readable photo in no group that finding has not looked at and the person did not
    /// place.
    fn is_looking_at(&self, id: PhotoId) -> bool {
        !self.looked.contains(&id) && !self.owned.contains(&id)
    }

    /// The person looked at the photo: its "?" or yellow check is settled. Only a "?" makes the
    /// photo the person's own.
    pub fn show_photo(&mut self, id: PhotoId) {
        if let Some(m) = self.members.get_mut(&id) {
            if m.unsure {
                self.owned.insert(id);
            }
            m.unsure = false;
            m.likely = false;
            self.bump();
        }
    }

    pub fn set_current(&mut self, group: Option<u32>) -> Result<()> {
        if let Some(n) = group {
            self.group(n)?;
        }
        self.current = group;
        self.bump();
        Ok(())
    }

    /// Replaces group `n`'s shape (binarised, at the frame's edit size).
    pub fn put_shape(&mut self, n: u32, w: u32, h: u32, bytes: &[u8]) -> Result<()> {
        let g = self.group_mut(n)?;
        if (w, h) != g.edit_size() {
            let (ew, eh) = g.edit_size();
            return Err(
                Error::InvalidInput(format!("shape of {w}x{h}, expected {ew}x{eh}")).into(),
            );
        }
        let area = Area::from_edit_bytes(bytes, w, h)?;
        if area != *g.shape {
            g.shape = Arc::new(area);
            g.learned = None;
            if g.saved.is_some() {
                g.edited = true;
            }
            self.bump();
        }
        Ok(())
    }

    /// Group `n`'s shape at the frame's edit size, 0 or 255 per pixel.
    pub fn shape_bytes(&self, n: u32) -> Result<Vec<u8>> {
        let g = self.group(n)?;
        let (ew, eh) = g.edit_size();
        Ok(g.shape.resized(ew, eh).into_raw())
    }

    fn member_of(&self, n: u32, id: PhotoId) -> Result<&Member> {
        self.members
            .get(&id)
            .filter(|m| m.group == n)
            .ok_or_else(|| Error::InvalidInput(format!("photo {id} is not in group {n}")).into())
    }

    /// Sets photo `id`'s spot from the editor's edit-pixel spot.
    pub fn set_spot(&mut self, photos: &PhotoList, n: u32, id: PhotoId, edit: Spot) -> Result<()> {
        let frame = self.group(n)?.frame.size;
        self.member_of(n, id)?;
        let native = Spot::from_edit(&edit, frame, size_of(photos, id)?);
        self.change_spots(&[id], |m| m.spot = native, None);
        Ok(())
    }

    /// Puts photo `id` back where it started.
    pub fn reset_spot(&mut self, n: u32, id: PhotoId) -> Result<()> {
        self.group(n)?;
        self.member_of(n, id)?;
        self.change_spots(&[id], |m| m.spot = m.start, None);
        Ok(())
    }

    /// Moves every photo of group `n` by `delta`, given in the frame's edit pixels, and the
    /// group's learned spot with them, so the photos matching finds later land at the moved
    /// place too.
    pub fn move_all(&mut self, n: u32, delta: Spot) -> Result<()> {
        let frame = self.group(n)?.frame.size;
        let native = Spot::from_edit(&delta, frame, frame);
        let ids: Vec<PhotoId> = self
            .members
            .iter()
            .filter(|(_, m)| m.group == n)
            .map(|(&id, _)| id)
            .collect();
        if !ids.is_empty() {
            self.change_spots(&ids, |m| m.spot = native.then(&m.spot), Some((n, native)));
        }
        Ok(())
    }

    /// Changes the spots of photos `ids` with `f` as one undo step (none when no spot changed).
    /// `all`: the move of "Move drawing on all photos", carried into the group's learned spot.
    fn change_spots(&mut self, ids: &[PhotoId], f: impl Fn(&mut Member), all: Option<(u32, Spot)>) {
        let mut step = self.step_for(ids);
        for id in ids {
            if let Some(m) = self.members.get_mut(id) {
                f(m);
            }
        }
        self.owned.extend(ids.iter().copied());
        if step.changed_since(&self.members) {
            if let Some((n, native)) = all
                && let Ok(g) = self.group_mut(n)
                && let Some(l) = &mut g.learned
            {
                l.spot = native.then(&l.spot);
            }
            // Also when nothing is learned yet: what is learned before the undo is learned at
            // the moved spots, and the undo takes the move out of it.
            step.moved_all = all;
            self.push_undo(step);
        }
        self.bump();
    }

    pub fn set_picked(&mut self, photos: &PhotoList, ids: &[PhotoId], picked: bool) {
        for &id in ids {
            if photos.get(id).is_none() {
                continue;
            }
            if picked {
                self.unpicked.remove(&id);
            } else {
                self.unpicked.insert(id);
            }
        }
        self.bump();
    }

    /// The picked members of every group, in list order, ready to clean. `NotReady` while a
    /// member has a "?" or a group with photos has no drawing.
    pub fn cleaning(&self, photos: &PhotoList) -> Result<Vec<CleanItem>> {
        let mut items = Vec::new();
        for info in photos.infos() {
            if info.problem.is_some() {
                continue;
            }
            let Some((m, g)) = self
                .members
                .get(&info.id)
                .and_then(|m| Some((m, self.groups.iter().find(|g| g.number == m.group)?)))
            else {
                continue;
            };
            if m.unsure || g.shape.is_empty() {
                return Err(crate::AppError::NotReady);
            }
            if self.unpicked.contains(&info.id) {
                continue;
            }
            let Some(entry) = photos.get(info.id) else {
                continue;
            };
            items.push(CleanItem {
                id: info.id,
                path: entry.path.clone(),
                name: info.name.clone(),
                size: (info.width, info.height),
                shape: g.shape.clone(),
                to_photo: g.to_photo(&m.spot),
            });
        }
        Ok(items)
    }

    /// The files of the readable photos that are picked in a group, in list order: the ones a
    /// cleaning run would write results for (a "?" or a missing drawing does not matter here).
    pub fn picked_paths(&self, photos: &PhotoList) -> Vec<PathBuf> {
        photos
            .infos()
            .into_iter()
            .filter(|i| i.problem.is_none() && !self.unpicked.contains(&i.id))
            .filter(|i| {
                self.members
                    .get(&i.id)
                    .is_some_and(|m| self.groups.iter().any(|g| g.number == m.group))
            })
            .filter_map(|i| photos.get(i.id).map(|e| e.path.clone()))
            .collect()
    }

    /// Takes photo `id` out of the board (it left the list). A frame photo's path stays in its
    /// group's frame.
    pub fn remove_photo(&mut self, id: PhotoId) {
        self.members.remove(&id);
        self.looked.remove(&id);
        self.owned.remove(&id);
        self.unpicked.remove(&id);
        self.found.retain(|(i, _), _| *i != id);
        for s in &mut self.undo {
            s.photos.retain(|(i, _)| *i != id);
        }
        // A step left with nothing to take back would make Undo do nothing once.
        self.undo.retain(|s| !s.is_empty());
        self.bump();
    }

    /// Everything gone; group numbers start at 1 again. The revision keeps counting.
    pub fn clear(&mut self) {
        let revision = self.revision + 1;
        *self = Board {
            revision,
            ..Board::default()
        };
    }

    /// What the interface shows, for the photos in `photos` (list order).
    pub fn state(&self, photos: &PhotoList) -> BoardState {
        let infos = photos.infos();
        let mut per_group: HashMap<u32, Vec<BoardPhoto>> = HashMap::new();
        let (mut not_grouped, mut still_looking, mut unreadable) = (vec![], vec![], vec![]);
        let mut unsure = 0;
        for info in &infos {
            if info.problem.is_some() {
                unreadable.push(info.id);
                continue;
            }
            let member = self
                .members
                .get(&info.id)
                .and_then(|m| Some((m, self.groups.iter().find(|g| g.number == m.group)?)));
            let Some((m, g)) = member else {
                if self.finding && self.is_looking_at(info.id) {
                    still_looking.push(info.id);
                } else {
                    not_grouped.push(info.id);
                }
                continue;
            };
            unsure += u32::from(m.unsure);
            per_group.entry(g.number).or_default().push(BoardPhoto {
                id: info.id,
                unsure: m.unsure,
                likely: m.likely,
                moved: !m.spot.close_to(&m.start, g.frame.size, 0.5),
                picked: !self.unpicked.contains(&info.id),
                spot: m.spot.to_edit(g.frame.size, (info.width, info.height)),
            });
        }
        let mut groups = Vec::new();
        let mut no_drawing = Vec::new();
        for g in &self.groups {
            let photos = per_group.remove(&g.number).unwrap_or_default();
            if photos.is_empty() && self.current != Some(g.number) {
                continue;
            }
            let has_drawing = !g.shape.is_empty();
            if !photos.is_empty() && !has_drawing {
                no_drawing.push(g.number);
            }
            let (ew, eh) = g.edit_size();
            groups.push(BoardGroup {
                number: g.number,
                saved_name: g.saved.as_ref().map(|s| s.name.clone()),
                edited: g.edited,
                has_drawing,
                can_save: has_drawing && !(g.saved.is_some() && !g.edited),
                likely: photos.iter().filter(|p| p.likely).count() as u32,
                frame: FrameSize {
                    width: ew,
                    height: eh,
                },
                photos,
            });
        }
        BoardState {
            groups,
            not_grouped,
            still_looking,
            unreadable,
            current: self.current,
            can_undo: !self.undo.is_empty(),
            unsure,
            no_drawing,
            finding: self.finding,
            revision: self.revision,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_state_is_camel_case() {
        let state = BoardState {
            groups: vec![BoardGroup {
                number: 1,
                saved_name: Some("x".into()),
                edited: false,
                has_drawing: true,
                can_save: false,
                likely: 0,
                frame: FrameSize {
                    width: 4,
                    height: 3,
                },
                photos: vec![BoardPhoto {
                    id: 7,
                    unsure: false,
                    likely: true,
                    moved: false,
                    picked: true,
                    spot: Spot::IDENTITY,
                }],
            }],
            not_grouped: vec![],
            still_looking: vec![],
            unreadable: vec![],
            current: Some(1),
            can_undo: false,
            unsure: 0,
            no_drawing: vec![],
            finding: false,
            revision: 3,
        };
        let v = serde_json::to_value(&state).unwrap();
        for key in [
            "notGrouped",
            "stillLooking",
            "canUndo",
            "noDrawing",
            "finding",
            "revision",
        ] {
            assert!(v.get(key).is_some(), "{key} in {v}");
        }
        let g = &v["groups"][0];
        for key in ["savedName", "hasDrawing", "canSave", "likely", "frame"] {
            assert!(g.get(key).is_some(), "{key} in {g}");
        }
        assert!(g["photos"][0].get("likely").is_some());
        assert_eq!(
            serde_json::from_str::<MoveTo>(r#"{"group":2}"#).unwrap(),
            MoveTo::Group(2)
        );
        assert_eq!(
            serde_json::from_str::<MoveTo>(r#""notGrouped""#).unwrap(),
            MoveTo::NotGrouped
        );
        assert_eq!(
            serde_json::from_str::<MoveTo>(r#""newGroup""#).unwrap(),
            MoveTo::NewGroup
        );
    }

    #[test]
    fn undo_reopens_a_group_closed_to_finding() {
        let mut b = Board {
            finding: true,
            ..Board::default()
        };
        b.groups.push(Group {
            number: 1,
            frame: Frame {
                size: (40, 30),
                photo: None,
            },
            shape: Arc::new(Area::empty(40, 30)),
            saved: None,
            edited: false,
            learned: None,
        });
        let member = Member {
            group: 1,
            spot: Spot::IDENTITY,
            start: Spot::IDENTITY,
            unsure: false,
            likely: false,
            score: 1.0,
        };
        b.members.insert(7, member);
        // The person drags the group's only photo out while finding runs (as move_photos does).
        let step = b.step_for(&[7]);
        let before = b.groups_of([7]);
        b.members.remove(&7);
        b.close_emptied(before);
        b.push_undo(step);
        assert!(!b.open_to_finding(1));
        assert!(b.undo_move());
        assert!(b.open_to_finding(1));
        assert_eq!(b.members.get(&7).map(|m| m.group), Some(1));
    }
}
