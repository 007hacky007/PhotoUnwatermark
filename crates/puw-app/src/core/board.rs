//! The groups board as `AppCore` calls: plain reads and edits, no models and no photo reads.

use super::*;
use crate::board::{BoardState, JoinAs, MoveTo};
use crate::spot::Spot;

impl AppCore {
    /// What the board shows now.
    pub fn board(&self) -> BoardState {
        let s = self.session();
        s.board.state(&s.photos)
    }

    /// Makes group `group` the current one (it is listed even with no photos), or none.
    pub fn set_current(&self, group: Option<u32>) -> Result<()> {
        self.session().board.set_current(group)
    }

    /// The person looked at photo `id` (in the editor): its "?" or yellow check is settled.
    pub fn show_photo(&self, id: PhotoId) -> Result<()> {
        let mut s = self.session();
        s.photos.get(id).ok_or_else(|| no_photo(id))?;
        s.board.show_photo(id);
        Ok(())
    }

    /// Moves photos by hand; returns the new group's number for `NewGroup`.
    pub fn move_photos(&self, ids: &[PhotoId], to: MoveTo) -> Result<Option<u32>> {
        let mut s = self.session();
        let s = &mut *s;
        s.board.move_photos(&s.photos, ids, to)
    }

    /// Takes back the last action of the person; false when there is none.
    pub fn undo_move(&self) -> Result<bool> {
        Ok(self.session().board.undo_move())
    }

    /// Group `group`'s shape at the frame's edit size, one byte per pixel (0 or 255).
    pub fn group_shape(&self, group: u32) -> Result<Vec<u8>> {
        self.session().board.shape_bytes(group)
    }

    /// Replaces group `group`'s shape with the one the editor shows (edit size, non-zero = set).
    /// No photo, spot or "?" changes.
    pub fn put_shape(&self, group: u32, w: u32, h: u32, bytes: Vec<u8>) -> Result<()> {
        self.session().board.put_shape(group, w, h, &bytes)
    }

    /// Sets photo `id`'s spot in group `group` from the editor (edit pixels).
    pub fn set_spot(&self, group: u32, id: PhotoId, edit: Spot) -> Result<()> {
        let mut s = self.session();
        let s = &mut *s;
        s.board.set_spot(&s.photos, group, id, edit)
    }

    /// Moves every photo of group `group` by `delta`, in the frame's edit pixels.
    pub fn move_all(&self, group: u32, delta: Spot) -> Result<()> {
        self.session().board.move_all(group, delta)
    }

    /// Puts photo `id` back where it started.
    pub fn reset_spot(&self, group: u32, id: PhotoId) -> Result<()> {
        self.session().board.reset_spot(group, id)
    }

    /// Picks or unpicks photos for cleaning; the choice follows the photo.
    pub fn set_picked(&self, ids: &[PhotoId], picked: bool) -> Result<()> {
        let mut s = self.session();
        let s = &mut *s;
        s.board.set_picked(&s.photos, ids, picked);
        Ok(())
    }

    /// No groups, nothing looked at, no picks, no undo; group numbers start at 1 again.
    pub fn clear_board(&self) -> Result<()> {
        let _job = self.jobs.start()?;
        self.session().board.clear();
        Ok(())
    }

    /// Joins photo `id` to `group` as matching would (`unsure`: a matching `Unsure`).
    #[doc(hidden)]
    pub fn place_for_tests(&self, id: PhotoId, group: u32, spot: Spot, unsure: bool) {
        let mut s = self.session();
        let s = &mut *s;
        let how = if unsure {
            JoinAs::Unsure
        } else {
            JoinAs::Found
        };
        s.board
            .join_found(&s.photos, id, group, spot, 1.0, how)
            .expect("place_for_tests");
    }

    /// The photos the person placed or settled.
    #[doc(hidden)]
    pub fn owned_for_tests(&self) -> Vec<PhotoId> {
        let mut v: Vec<PhotoId> = self.session().board.owned.iter().copied().collect();
        v.sort_unstable();
        v
    }
}
