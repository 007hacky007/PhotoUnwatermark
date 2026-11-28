//! Saved watermarks: keeping the confirmed watermark for later sets, and the list of saved
//! ones. The locking rules of [`AppCore`] (see `core.rs`) apply here too.

use std::io::Cursor;

use image::{ImageFormat, RgbImage, imageops};
use puw_core::mask::{self, Mask};
use puw_core::template::main_bbox;
use puw_core::{Library, SavedWatermark, WatermarkTemplate, build_template, load, saved_placement};
use serde::Serialize;
use time::Date;

use super::{AppCore, not_found};
use crate::images::{edit_size, overlay, shrink};
use crate::{AppError, Result};

/// Long side, at most, of a saved watermark's picture.
const SAVED_THUMB_LONG_SIDE: u32 = 256;
/// Room around the watermark in that picture, as a share of the watermark's width and height
/// on each side.
const SAVED_THUMB_MARGIN: f32 = 0.1;

/// A saved watermark as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedInfo {
    pub id: String,
    pub name: String,
    /// When it was saved (RFC 3339, UTC).
    pub created: String,
    /// The size of the watermark's edit image: what [`AppCore::saved_shape`] is drawn at.
    pub width: u32,
    pub height: u32,
}

/// The name a saved watermark gets unless the person types another: "Watermark from
/// YYYY-MM-DD".
pub fn default_watermark_name(today: Date) -> String {
    format!(
        "Watermark from {:04}-{:02}-{:02}",
        today.year(),
        u8::from(today.month()),
        today.day()
    )
}

/// The picture of a saved watermark: `rgb` (the photo it was learned on) around the watermark,
/// with `area` (the drawing at the photo's size) tinted, at most 256 px long, as PNG. The
/// photo and the area are dropped as soon as the crop is cut.
fn watermark_picture(rgb: RgbImage, area: Mask, template: &WatermarkTemplate) -> Result<Vec<u8>> {
    let (w, h) = rgb.dimensions();
    // The picture shows the watermark itself, without a stray dot far from it.
    // (left, top, width, height) in photo pixels.
    let (rx, ry, rw, rh) = match main_bbox(template) {
        Some([x, y, bw, bh]) => {
            let px = |v: f32, n: u32| ((v * n as f32).round().max(0.0) as u32).min(n - 1);
            let (x0, y0) = (px(x, w), px(y, h));
            let (x1, y1) = (px(x + bw, w).max(x0 + 1), px(y + bh, h).max(y0 + 1));
            (x0, y0, x1 - x0, y1 - y0)
        }
        None => {
            let r = mask::bbox(&area).ok_or(AppError::NothingToRemove)?;
            (r.left() as u32, r.top() as u32, r.width(), r.height())
        }
    };
    let margin = |v: u32| (v as f32 * SAVED_THUMB_MARGIN).round() as u32;
    let (mx, my) = (margin(rw), margin(rh));
    let x0 = rx.saturating_sub(mx);
    let y0 = ry.saturating_sub(my);
    let x1 = (rx + rw + mx).min(w);
    let y1 = (ry + rh + my).min(h);
    let crop = imageops::crop_imm(&rgb, x0, y0, x1 - x0, y1 - y0).to_image();
    let crop_area = imageops::crop_imm(&area, x0, y0, x1 - x0, y1 - y0).to_image();
    drop((rgb, area));
    let thumb = shrink(&overlay(&crop, &crop_area), SAVED_THUMB_LONG_SIDE);
    let mut png = Vec::new();
    thumb
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|e| puw_core::Error::Image(e.to_string()))?;
    Ok(png)
}

impl AppCore {
    /// Saves board group `group`'s drawing under `name` (trimmed; an empty name is refused)
    /// and returns the new id: a template of the drawing where it sits now on the photo the
    /// group's drawing was learned on (learned now when the group has none yet), so a drawing
    /// moved with "Move drawing on all photos" is saved at the moved place, with a picture of
    /// that photo around the watermark, tinted. An edited saved group is saved as a new one and
    /// the old one stays.
    ///
    /// It reads photos and the library, so it is a job ([`AppError::FindingRuns`] while finding
    /// runs). Fails with [`AppError::NothingToRemove`] for an unknown group, one with an empty
    /// shape (or no photo to learn it on), or a saved group that was not edited (it is already
    /// saved).
    pub fn save_group(&self, group: u32, name: &str) -> Result<String> {
        let job = self.jobs.start()?;
        let askable = {
            let s = self.session();
            s.board
                .group(group)
                .is_ok_and(|g| !g.shape.is_empty() && !(g.saved.is_some() && !g.edited))
        };
        if !askable {
            return Err(AppError::NothingToRemove);
        }
        if self.learned_of(&job, group)?.is_none() {
            return Err(AppError::NothingToRemove);
        }
        // What the group has now: the shape may have been changed while the template was made,
        // and then there is nothing learned from it (the person saves again).
        let (shape, to_photo, path) = {
            let s = self.session();
            let g = s.board.group(group)?;
            let learned = g.learned.clone().ok_or(AppError::NothingToRemove)?;
            let on = learned.on.ok_or(AppError::NothingToRemove)?;
            let path = match (s.photos.get(on), &g.frame.photo) {
                (Some(e), _) => e.path.clone(),
                (None, Some((id, path))) if *id == on => path.clone(),
                _ => return Err(not_found("the photo the watermark was learned on is gone")),
            };
            (g.shape.clone(), g.to_photo(&learned.spot), path)
        };
        job.check()?;
        let rgb = load(&path)?.rgb;
        let (w, h) = rgb.dimensions();
        let area = shape.warp(&to_photo, w, h).to_full();
        // Built as matching learns it, at the learned spot: the same template unless the drawing
        // was moved on all photos since, then the one at the moved place.
        let template = build_template(&rgb, &area);
        if template.pieces.is_empty() {
            return Err(AppError::NothingToRemove);
        }
        let png = watermark_picture(rgb, area, &template)?;
        let saved = SavedWatermark::new(name, template, png);
        Library::open(&self.dirs.watermarks)?.save(&saved)?;
        Ok(saved.id)
    }

    /// The saved watermarks, newest first.
    pub fn list_saved(&self) -> Result<Vec<SavedInfo>> {
        Ok(Library::open(&self.dirs.watermarks)?
            .list()?
            .into_iter()
            .map(|w| {
                let (width, height) = edit_size(w.template.ref_w, w.template.ref_h);
                SavedInfo {
                    id: w.id,
                    name: w.name,
                    created: w.created,
                    width,
                    height,
                }
            })
            .collect())
    }

    /// Renames saved watermark `id` (trimmed; an empty name is refused).
    pub fn rename_saved(&self, id: &str, name: &str) -> Result<()> {
        Ok(Library::open(&self.dirs.watermarks)?.rename(id, name)?)
    }

    pub fn delete_saved(&self, id: &str) -> Result<()> {
        Ok(Library::open(&self.dirs.watermarks)?.delete(id)?)
    }

    /// Saved watermark `id`'s drawing at its edit size (`width` x `height` of its
    /// [`SavedInfo`]), one byte per pixel, 0 or 255. It reads the library, so it is a job.
    pub fn saved_shape(&self, id: &str) -> Result<Vec<u8>> {
        let _job = self.jobs.start()?;
        let saved = Library::open(&self.dirs.watermarks)?
            .list()?
            .into_iter()
            .find(|w| w.id == id)
            .ok_or_else(|| not_found("no such saved watermark"))?;
        let t = &saved.template;
        let placed =
            saved_placement(t).ok_or_else(|| not_found("this saved watermark is empty"))?;
        let (ew, eh) = edit_size(t.ref_w, t.ref_h);
        Ok(mask::binarize(&mask::resize_any(&placed, ew, eh)).into_raw())
    }

    /// The picture of saved watermark `id` (PNG).
    pub fn saved_thumbnail(&self, id: &str) -> Result<Vec<u8>> {
        Library::open(&self.dirs.watermarks)?
            .list()?
            .into_iter()
            .find(|w| w.id == id)
            .map(|w| w.thumbnail_png)
            .ok_or_else(|| not_found("no such saved watermark"))
    }
}
