//! The groups board as `AppCore` calls: plain reads and edits, no models and no photo reads.

use image::imageops;

use super::*;
use crate::board::{BoardState, JoinAs, MoveTo};
use crate::images::{jpeg, overlay};
use crate::spot::Spot;

/// JPEG quality of the board's photo pictures.
const GRID_QUALITY: u8 = 85;

/// Long side, at most, of [`AppCore::shape_picture`].
pub const SHAPE_PICTURE_LONG_SIDE: u32 = 96;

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

    /// Photo `id` for the board (JPEG, long side [`GRID_LONG_SIDE`]) with its group's shape
    /// tinted where the photo's spot puts it; a photo in no group is plain. The plain picture
    /// is kept in memory, the shape is drawn on every call as it may have changed. It reads
    /// one photo at most and is not a job.
    pub fn board_image(&self, id: PhotoId) -> Result<Vec<u8>> {
        let (path, drawn) = {
            let s = self.session();
            let path = s.photos.get(id).ok_or_else(|| no_photo(id))?.path.clone();
            let drawn = s
                .board
                .members
                .get(&id)
                .and_then(|m| Some((m, s.board.groups.iter().find(|g| g.number == m.group)?)))
                .filter(|(_, g)| !g.shape.is_empty())
                .and_then(|(m, g)| {
                    let e = s.photos.get(id)?;
                    Some((
                        g.shape.clone(),
                        g.to_photo(&m.spot),
                        (e.info.width, e.info.height),
                    ))
                });
            (path, drawn)
        };
        let thumb = self.noting_problem(id, self.images.grid(id, &path))?;
        Ok(match drawn {
            Some((shape, to_photo, (pw, ph))) => {
                let (tw, th) = thumb.dimensions();
                let to_thumb = to_photo.then(&Spot::scale(
                    tw as f32 / pw.max(1) as f32,
                    th as f32 / ph.max(1) as f32,
                ));
                let area = shape.warp(&to_thumb, tw, th).to_full();
                jpeg(&overlay(&thumb, &area), GRID_QUALITY)
            }
            None => jpeg(&thumb, GRID_QUALITY),
        })
    }

    /// The shape of group `group` as a small picture: PNG of the shape's bounds, tinted as
    /// [`crate::images::overlay`] tints (red, 45 %) on transparent, long side at most
    /// [`SHAPE_PICTURE_LONG_SIDE`]. [`AppError::NothingToRemove`] when the shape is empty.
    pub fn shape_picture(&self, group: u32) -> Result<Vec<u8>> {
        let (shape, (ew, eh)) = {
            let s = self.session();
            let g = s.board.group(group)?;
            (g.shape.clone(), g.edit_size())
        };
        let [x, y, w, h] = shape.bounds().ok_or(AppError::NothingToRemove)?;
        let full = shape.resized(ew, eh);
        let crop = imageops::crop_imm(&full, x, y, w, h).to_image();
        let long = w.max(h);
        let small = if long > SHAPE_PICTURE_LONG_SIDE {
            let scale = |v: u32| {
                (u64::from(v) * u64::from(SHAPE_PICTURE_LONG_SIDE) / u64::from(long)).max(1) as u32
            };
            imageops::resize(&crop, scale(w), scale(h), imageops::FilterType::Triangle)
        } else {
            crop
        };
        // The tint of `overlay` over nothing: its colour, 45 % opaque where the shape is.
        let rgba = image::RgbaImage::from_fn(small.width(), small.height(), |px, py| {
            let v = u32::from(small.get_pixel(px, py).0[0]);
            image::Rgba([
                0xFF,
                0x3B,
                0x30,
                ((v * 45 * 255 + 127 * 100) / (255 * 100)) as u8,
            ])
        });
        let mut png = Vec::new();
        rgba.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| Error::Image(e.to_string()))?;
        Ok(png)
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

    /// The bounds `[x, y, w, h]` of the area `clean` would use on photo `id` (native pixels),
    /// `None` for a photo in no group or an area with nothing on the photo.
    #[doc(hidden)]
    pub fn clean_bounds_for_tests(&self, id: PhotoId) -> Option<[u32; 4]> {
        let s = self.session();
        let m = s.board.members.get(&id)?;
        let g = s.board.group(m.group).ok()?;
        let e = s.photos.get(id)?;
        g.shape
            .warp(&g.to_photo(&m.spot), e.info.width, e.info.height)
            .bounds()
    }

    /// The photos the person placed or settled.
    #[doc(hidden)]
    pub fn owned_for_tests(&self) -> Vec<PhotoId> {
        let mut v: Vec<PhotoId> = self.session().board.owned.iter().copied().collect();
        v.sort_unstable();
        v
    }
}
