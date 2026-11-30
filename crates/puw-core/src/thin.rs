//! Thin-line marks (outline lettering) in a batch layer.
//!
//! The segmenter paints a mark as filled shapes. For a mark drawn with thin lines, such as
//! outline lettering, that fills the letters' insides and the scene around the lines, and
//! repainting them loses the photo's own detail there. The batch layer has the mark's lines
//! themselves, so where its lines are thin lines rather than the edges of a filled shape, the
//! first guess keeps only a narrow band around them (see [`scene_beside`]).
//!
//! A layer line is told apart by the photos' brightness across it: across a thin line it rises
//! and falls back (both sides alike), across the edge of a filled shape it steps from one level
//! to another. See `docs/notes/thresholds.md`, "Thin lines".

use crate::batch::{self, MagImage, PackedLumas};
use crate::mask::{self, Mask};
use image::{Luma, imageops};
use std::sync::atomic::{AtomicBool, Ordering};

/// Gaps in the layer's lines up to about twice this (fraction of the long side) are bridged
/// before its parts are judged.
const BRIDGE_FRAC: f32 = 0.002;
/// Half the length of the brightness profile across a line, as a fraction of the long side.
const PROFILE_FRAC: f32 = 0.004;
/// A layer pixel is on a thin line when, in the median over the photos, the difference between
/// the profile's two ends is below this share of its largest swing from their mean: about 0 for a
/// thin line, 2 for a step.
const LINE_RATIO: f32 = 1.0;
/// A thin line is also narrow: in the median profile across it (each photo's profile less the
/// straight line between its ends), at most this many samples (1 px apart) lie at least half
/// its peak from 0, as a fraction of the long side (at least 3). A solid stroke wider than this
/// is a filled shape, however narrow its edges.
const LINE_WIDTH_FRAC: f32 = 0.001;
/// Share of a bridged part's layer pixels that must be on thin lines for the part to count as
/// thin lines.
const LINE_SHARE: f64 = 0.6;
/// Scene beside a thin line, as a fraction of the long side: the segmenter's fill and the
/// guess's growth around the lines.
const BESIDE_FRAC: f32 = 0.006;
/// Letter insides: holes of the lines closed by this (fraction of the long side) and no farther
/// than [`INSIDE_FRAC`] from a line.
const FILL_FRAC: f32 = 0.005;
const INSIDE_FRAC: f32 = 0.015;
/// Band kept around the lines, as a fraction of the long side (at least 1 px).
const BAND_FRAC: f32 = 0.001;
/// Photos the lines are judged on, at most: evenly spaced through the layer's sample.
pub(crate) const LINE_PHOTOS: usize = 8;
/// Fewest photos the lines are judged on, whatever [`WINDOW_BUDGET`] holds.
const MIN_LINE_PHOTOS: usize = 3;
/// Memory for the judged photos' crops (2 bytes per pixel): fewer photos are judged when their
/// crops would need more. 36 MP photos with strong lines all over: 3 photos, 217 MB.
const WINDOW_BUDGET: u64 = 256_000_000;
/// Layer pixels judged per bridged part, at most (evenly spaced through the part).
const JUDGED_CAP: u64 = 4000;

fn px(long: u32, frac: f32) -> u32 {
    ((long as f32 * frac).round() as u32).max(1)
}

/// `k` evenly spaced indexes into `0..n` (the middle of each of `k` equal parts), or all of
/// them when `n <= k`. Ascending and distinct.
fn spread(n: usize, k: usize) -> Vec<usize> {
    if n <= k {
        (0..n).collect()
    } else {
        (0..k).map(|i| (2 * i + 1) * n / (2 * k)).collect()
    }
}

/// The judged photos' lumas around the layer's lines, cut out of the full photos so that these
/// can go before the layer is worked out (see [`window`]).
pub(crate) struct Window {
    lumas: PackedLumas,
    /// Where the crop sits in the photos.
    x0: u32,
    y0: u32,
    /// The photos' size.
    w: u32,
    h: u32,
}

/// The crop of up to [`LINE_PHOTOS`] photos of `lumas` (evenly spaced, as many as
/// [`WINDOW_BUDGET`] holds, at least [`MIN_LINE_PHOTOS`]) around every pixel that the layer
/// from `mag` (the median of `lumas`) can hold (see [`batch::strong_box`]), with room for the
/// profiles across them. `None` without strong pixels or without the memory.
pub(crate) fn window(lumas: &PackedLumas, mag: &MagImage, high: f32) -> Option<Window> {
    let (w, h) = lumas.dimensions();
    if mag.dimensions() != (w, h) || lumas.len() == 0 {
        return None;
    }
    let [x0, y0, x1, y1] = batch::strong_box(mag, high)?;
    // The layer is the lines grown by 3; a profile reaches `reach` beyond a layer pixel, and
    // the normal 2 more.
    let pad = 3 + px(w.max(h), PROFILE_FRAC).max(2) + 3;
    let (x0, y0) = (x0.saturating_sub(pad), y0.saturating_sub(pad));
    let (x1, y1) = ((x1 + pad).min(w - 1), (y1 + pad).min(h - 1));
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let per_photo = 2 * u64::from(cw) * u64::from(ch);
    let fit = (WINDOW_BUDGET / per_photo.max(1)) as usize;
    let k = fit.clamp(MIN_LINE_PHOTOS, LINE_PHOTOS);
    let photos = spread(lumas.len(), k);
    let lumas = lumas.crop(&photos, x0, y0, cw, ch).ok()?;
    Some(Window {
        lumas,
        x0,
        y0,
        w,
        h,
    })
}

/// The thin lines of `layer` (the photos' size) and the scene beside them (see [`line_parts`]
/// and [`scene_beside`]), both at the photos' size, judged on `win`. `None` when no part of the
/// layer is thin lines, and when `stop` is set. The work runs on a crop around the layer.
pub(crate) fn thin_lines(layer: &Mask, win: &Window, stop: &AtomicBool) -> Option<(Mask, Mask)> {
    let (w, h) = layer.dimensions();
    if (w, h) != (win.w, win.h) || w < 3 || h < 3 {
        return None;
    }
    let long = w.max(h);
    let b = mask::bbox(layer)?;
    // Room for everything scene_beside reaches, and an open border for its holes.
    let pad = px(long, INSIDE_FRAC)
        + px(long, FILL_FRAC)
        + px(long, BESIDE_FRAC)
        + px(long, BRIDGE_FRAC)
        + 2;
    let x0 = (b.left().max(0) as u32).saturating_sub(pad);
    let y0 = (b.top().max(0) as u32).saturating_sub(pad);
    let x1 = (b.right().max(0) as u32 + pad).min(w - 1);
    let y1 = (b.bottom().max(0) as u32 + pad).min(h - 1);
    let crop = imageops::crop_imm(layer, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    let lines = line_parts(&crop, (x0, y0), win, long, stop)?;
    let beside = scene_beside(&lines, &crop, long);
    let paste = |part: &Mask| {
        let mut full = Mask::new(w, h);
        imageops::replace(&mut full, part, i64::from(x0), i64::from(y0));
        full
    };
    Some((paste(&lines), paste(&beside)))
}

/// The parts of `layer` (a crop at `origin` of photos with long side `long`; bridged, see
/// [`BRIDGE_FRAC`]) that are thin lines, judged on `win` (which holds every layer pixel with
/// room for its profile). `None` when no part is, and when `stop` is set (it is looked at
/// before each part).
fn line_parts(
    layer: &Mask,
    origin: (u32, u32),
    win: &Window,
    long: u32,
    stop: &AtomicBool,
) -> Option<Mask> {
    let (w, h) = layer.dimensions();
    let lumas = &win.lumas;
    let (ww, wh) = lumas.dimensions();
    if lumas.len() == 0 || ww < 3 || wh < 3 {
        return None;
    }
    let bridged = mask::close(layer, px(long, BRIDGE_FRAC));
    let reach = px(long, PROFILE_FRAC).max(2) as i32;
    let width = px(long, LINE_WIDTH_FRAC).max(3) as usize;
    let mut out = Mask::new(w, h);
    let photos: Vec<usize> = (0..lumas.len().min(LINE_PHOTOS)).collect();
    let mut work = Profiles::new(photos, reach, width);
    // The layer's own (unbridged) pieces, so that a solid piece bridged into a part of thin
    // lines is judged on its own (see the end).
    let raw = mask::components(layer);
    let wu = w as usize;
    let mut label = vec![0u32; wu * h as usize];
    for (k, c) in raw.iter().enumerate() {
        let (ox, oy) = (c.bbox.left() as usize, c.bbox.top() as usize);
        for (x, y, p) in c.mask.enumerate_pixels() {
            if p.0[0] != 0 {
                label[(oy + y as usize) * wu + ox + x as usize] = k as u32 + 1;
            }
        }
    }
    let (mut raw_all, mut raw_thin) = (vec![0u64; raw.len()], vec![0u64; raw.len()]);
    let mut any = false;
    for c in mask::components(&bridged) {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        let (ox, oy) = (c.bbox.left() as u32, c.bbox.top() as u32);
        let on_layer =
            |x: u32, y: u32, p: &Luma<u8>| p.0[0] != 0 && layer.get_pixel(ox + x, oy + y).0[0] != 0;
        let count = c
            .mask
            .enumerate_pixels()
            .filter(|(x, y, p)| on_layer(*x, *y, p))
            .count() as u64;
        let step = count.div_ceil(JUDGED_CAP).max(1);
        let (mut all, mut thin) = (0u64, 0u64);
        for (i, (x, y, _)) in c
            .mask
            .enumerate_pixels()
            .filter(|(x, y, p)| on_layer(*x, *y, p))
            .enumerate()
        {
            if !(i as u64).is_multiple_of(step) {
                continue;
            }
            // Photo coordinates, then the window's.
            let (px_, py_) = (origin.0 + ox + x, origin.1 + oy + y);
            let (Some(wx), Some(wy)) = (px_.checked_sub(win.x0), py_.checked_sub(win.y0)) else {
                continue;
            };
            if wx >= ww || wy >= wh {
                continue;
            }
            let t = work.on_thin_line(lumas, wx as usize, wy as usize) as u64;
            all += 1;
            thin += t;
            let l = label[(oy + y) as usize * wu + (ox + x) as usize] as usize;
            if l > 0 {
                raw_all[l - 1] += 1;
                raw_thin[l - 1] += t;
            }
        }
        if all > 0 && thin as f64 >= LINE_SHARE * all as f64 {
            any = true;
            for (x, y, p) in c.mask.enumerate_pixels() {
                if p.0[0] != 0 {
                    out.put_pixel(ox + x, oy + y, Luma([255]));
                }
            }
        }
    }
    // A judged piece that is not thin lines on its own (a solid logo or dot next to outline
    // lettering) is no line, whatever part it was bridged into.
    for (k, c) in raw.iter().enumerate() {
        if raw_all[k] > 0 && (raw_thin[k] as f64) < LINE_SHARE * raw_all[k] as f64 {
            let (ox, oy) = (c.bbox.left() as u32, c.bbox.top() as u32);
            for (x, y, p) in c.mask.enumerate_pixels() {
                if p.0[0] != 0 {
                    out.put_pixel(ox + x, oy + y, Luma([0]));
                }
            }
        }
    }
    (any && !mask::is_empty(&out)).then_some(out)
}

/// What the first guess leaves out beside the thin lines `lines` (from [`line_parts`]): the
/// scene within [`BESIDE_FRAC`] of them and the letter insides they enclose (see
/// [`FILL_FRAC`]), except a band of [`BAND_FRAC`] around the lines themselves. The rest of
/// `layer` (same size), the parts that are not thin lines, stays with what it encloses and
/// [`BESIDE_FRAC`] around it: a solid part of the mark next to outline lettering is kept.
/// Fractions are of `long`, the photos' long side.
fn scene_beside(lines: &Mask, layer: &Mask, long: u32) -> Mask {
    let (w, h) = lines.dimensions();
    let mut other = layer.clone();
    if other.dimensions() == (w, h) {
        for (o, l) in other.iter_mut().zip(lines.as_raw()) {
            if *l != 0 {
                *o = 0;
            }
        }
    } else {
        other = Mask::new(w, h);
    }
    let solid = mask::dilate(
        &mask::fill_holes(&mask::close(&other, px(long, BRIDGE_FRAC))),
        px(long, BESIDE_FRAC),
    );
    drop(other);
    let mut zone = mask::dilate(lines, px(long, BESIDE_FRAC));
    let holes = mask::fill_holes(&mask::close(lines, px(long, FILL_FRAC)));
    let near = mask::dilate(lines, px(long, INSIDE_FRAC));
    let band = mask::dilate(lines, px(long, BAND_FRAC));
    for ((((z, f), n), b), s) in zone
        .iter_mut()
        .zip(holes.as_raw())
        .zip(near.as_raw())
        .zip(band.as_raw())
        .zip(solid.as_raw())
    {
        let beside = *z != 0 || (*f != 0 && *n != 0);
        *z = if beside && *b == 0 && *s == 0 { 255 } else { 0 };
    }
    zone
}

/// Scratch buffers for [`Profiles::on_thin_line`].
struct Profiles {
    /// The photos looked at (indexes into the lumas).
    photos: Vec<usize>,
    reach: i32,
    /// See [`LINE_WIDTH_FRAC`].
    width: usize,
    profile: Vec<f32>,
    ratios: Vec<f32>,
    /// Per photo, the profile less the straight line between its ends (photo-major).
    flat: Vec<f32>,
    column: Vec<f32>,
}

impl Profiles {
    fn new(photos: Vec<usize>, reach: i32, width: usize) -> Self {
        Profiles {
            ratios: Vec::with_capacity(photos.len()),
            photos,
            reach,
            width,
            profile: Vec::with_capacity(2 * reach as usize + 1),
            flat: Vec::new(),
            column: Vec::new(),
        }
    }

    /// True when layer pixel `(x, y)` lies on a thin line: across the line's direction (from
    /// the photos' gradients around it), the median over the photos of
    /// `|end difference| / largest swing` is below [`LINE_RATIO`] and the median profile is no
    /// wider than [`LINE_WIDTH_FRAC`].
    fn on_thin_line(&mut self, lumas: &PackedLumas, x: usize, y: usize) -> bool {
        let Some((nx, ny)) = normal(lumas, &self.photos, x, y) else {
            return false;
        };
        let (w, h) = lumas.dimensions();
        let (wf, hf) = ((w - 1) as f32, (h - 1) as f32);
        self.ratios.clear();
        self.flat.clear();
        for &k in &self.photos {
            self.profile.clear();
            for t in -self.reach..=self.reach {
                let sx = (x as f32 + nx * t as f32).clamp(0.0, wf);
                let sy = (y as f32 + ny * t as f32).clamp(0.0, hf);
                self.profile.push(bilinear(lumas, k, sx, sy));
            }
            let n = self.profile.len();
            let a = (self.profile[0] + self.profile[1]) / 2.0;
            let b = (self.profile[n - 1] + self.profile[n - 2]) / 2.0;
            let mid = (a + b) / 2.0;
            let swing = self
                .profile
                .iter()
                .map(|v| (v - mid).abs())
                .fold(0.0f32, f32::max);
            self.ratios.push((b - a).abs() / swing.max(1.0));
            let last = (n - 1) as f32;
            self.flat.extend(
                self.profile
                    .iter()
                    .enumerate()
                    .map(|(i, &v)| v - (a + (b - a) * i as f32 / last)),
            );
        }
        if median(&mut self.ratios) >= LINE_RATIO {
            return false;
        }
        // Width of the median profile (over the photos, less the straight line between its ends,
        // so the scene mostly cancels): samples at least half its peak from 0.
        let n = 2 * self.reach as usize + 1;
        let m = self.photos.len();
        self.profile.clear();
        for t in 0..n {
            self.column.clear();
            self.column.extend((0..m).map(|k| self.flat[k * n + t]));
            self.profile.push(median(&mut self.column));
        }
        let peak = self.profile.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
        let wide = self
            .profile
            .iter()
            .filter(|v| v.abs() >= peak / 2.0)
            .count();
        wide <= self.width
    }
}

/// Median of `v` (reordered); 0 when empty.
fn median(v: &mut [f32]) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    let m = v.len();
    if m % 2 == 1 {
        v[m / 2]
    } else {
        (v[m / 2 - 1] + v[m / 2]) / 2.0
    }
}

/// Unit normal of the structure at `(x, y)`: the main direction of the photos' Sobel gradients
/// (structure tensor summed over `photos` and the 3x3 neighbourhood).
/// `None` where the photos are flat.
fn normal(lumas: &PackedLumas, photos: &[usize], x: usize, y: usize) -> Option<(f32, f32)> {
    let (w, h) = lumas.dimensions();
    let (wi, hi) = (w as i64, h as i64);
    let at = |k: usize, x: i64, y: i64| {
        lumas.luma(k, x.clamp(0, wi - 1) as usize, y.clamp(0, hi - 1) as usize)
    };
    let (mut jxx, mut jxy, mut jyy) = (0f64, 0f64, 0f64);
    for &k in photos {
        for dy in [-1i64, 0, 1] {
            for dx in [-1i64, 0, 1] {
                let (cx, cy) = (x as i64 + dx, y as i64 + dy);
                let l = |ox: i64, oy: i64| at(k, cx + ox, cy + oy);
                let gx =
                    (l(1, -1) + 2.0 * l(1, 0) + l(1, 1)) - (l(-1, -1) + 2.0 * l(-1, 0) + l(-1, 1));
                let gy =
                    (l(-1, 1) + 2.0 * l(0, 1) + l(1, 1)) - (l(-1, -1) + 2.0 * l(0, -1) + l(1, -1));
                let (gx, gy) = (f64::from(gx), f64::from(gy));
                jxx += gx * gx;
                jxy += gx * gy;
                jyy += gy * gy;
            }
        }
    }
    if jxx + jyy <= f64::EPSILON {
        return None;
    }
    let theta = 0.5 * (2.0 * jxy).atan2(jxx - jyy);
    Some((theta.cos() as f32, theta.sin() as f32))
}

fn bilinear(lumas: &PackedLumas, k: usize, x: f32, y: f32) -> f32 {
    let (w, h) = lumas.dimensions();
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w as usize - 1), (y0 + 1).min(h as usize - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let top = lumas.luma(k, x0, y0) * (1.0 - fx) + lumas.luma(k, x1, y0) * fx;
    let bottom = lumas.luma(k, x0, y1) * (1.0 - fx) + lumas.luma(k, x1, y1) * fx;
    top * (1.0 - fy) + bottom * fy
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    /// `n` photos of 300 x 200 with different smooth backgrounds; `draw` marks each.
    fn lumas_of(n: usize, draw: impl Fn(&mut RgbImage)) -> PackedLumas {
        lumas_sized(n, 300, 200, draw)
    }

    /// `n` photos of `w` x `h` with different smooth backgrounds; `draw` marks each.
    fn lumas_sized(n: usize, w: u32, h: u32, draw: impl Fn(&mut RgbImage)) -> PackedLumas {
        let mut lumas = PackedLumas::new(w, h);
        lumas.reserve_photos(n).unwrap();
        for k in 0..n {
            let mut img = RgbImage::from_fn(w, h, |x, y| {
                let k = (k % 6) as u32;
                let v = 40 + 25 * k + (x + 2 * y) * (k + 1) * 175 / (40 * (w + 2 * h) / 3);
                Rgb([v as u8, v as u8, v as u8])
            });
            draw(&mut img);
            lumas.push(&img).unwrap();
        }
        lumas
    }

    fn rect_outline(img: &mut RgbImage, width: u32) {
        for y in 60..140 {
            for x in 100..200 {
                let edge =
                    x < 100 + width || x >= 200 - width || y < 60 + width || y >= 140 - width;
                if edge {
                    img.put_pixel(x, y, Rgb([250, 250, 250]));
                }
            }
        }
    }

    fn rect_filled(img: &mut RgbImage) {
        rect_filled_at(img, 100, 60, 200, 140);
    }

    fn rect_filled_at(img: &mut RgbImage, x0: u32, y0: u32, x1: u32, y1: u32) {
        for y in y0..y1 {
            for x in x0..x1 {
                let p = img.get_pixel(x, y).0[0] as f32;
                let v = (p * 0.7 + 255.0 * 0.3) as u8;
                img.put_pixel(x, y, Rgb([v, v, v]));
            }
        }
    }

    /// The rectangle's outline, 1 px wide: the line itself, or the edge of the filled shape.
    fn outline_layer() -> Mask {
        let mut m = Mask::new(300, 200);
        for y in 60..140 {
            for x in 100..200 {
                if x == 100 || x == 199 || y == 60 || y == 139 {
                    m.put_pixel(x, y, Luma([255]));
                }
            }
        }
        m
    }

    fn never() -> AtomicBool {
        AtomicBool::new(false)
    }

    /// [`line_parts`] on whole photos.
    fn judge(layer: &Mask, lumas: PackedLumas, stop: &AtomicBool) -> Option<Mask> {
        let (w, h) = lumas.dimensions();
        let win = Window {
            lumas,
            x0: 0,
            y0: 0,
            w,
            h,
        };
        line_parts(layer, (0, 0), &win, w.max(h), stop)
    }

    #[test]
    fn thin_outline_is_a_line_and_a_filled_shape_is_not() {
        let thin = || lumas_of(5, |img| rect_outline(img, 1));
        assert!(judge(&outline_layer(), thin(), &never()).is_some());
        let filled = lumas_of(5, rect_filled);
        assert!(judge(&outline_layer(), filled, &never()).is_none());
        let stop = AtomicBool::new(true);
        assert!(judge(&outline_layer(), thin(), &stop).is_none(), "stopped");
    }

    /// A vertical stroke of `width` px at x 1500, rows 500..1500, in 2400 x 1600 photos (long
    /// side 2400: profile half length 10 px, a line at most 3 px wide), and its layer: the
    /// stroke's two edges, or the line itself when it is 1 px wide.
    fn stroke(width: u32) -> (PackedLumas, Mask) {
        let lumas = lumas_sized(4, 2400, 1600, |img| {
            for y in 500..1500 {
                for x in 1500..1500 + width {
                    let p = img.get_pixel(x, y).0[0] as f32;
                    let v = (p * 0.6 + 255.0 * 0.4) as u8;
                    img.put_pixel(x, y, Rgb([v, v, v]));
                }
            }
        });
        let mut layer = Mask::new(2400, 1600);
        for y in 500..1500 {
            layer.put_pixel(1500, y, Luma([255]));
            layer.put_pixel(1500 + width - 1, y, Luma([255]));
        }
        (lumas, layer)
    }

    #[test]
    fn a_narrow_solid_stroke_is_not_a_line() {
        let (lumas, layer) = stroke(1);
        assert!(judge(&layer, lumas, &never()).is_some(), "1 px line");
        // 8 px: narrower than the profile, wider than a line.
        let (lumas, layer) = stroke(8);
        assert!(judge(&layer, lumas, &never()).is_none(), "8 px stroke");
    }

    #[test]
    fn lines_are_judged_on_the_first_photos_only() {
        assert_eq!(spread(5, LINE_PHOTOS), vec![0, 1, 2, 3, 4]);
        assert_eq!(spread(24, LINE_PHOTOS), vec![1, 4, 7, 10, 13, 16, 19, 22]);
        // 12 photos: the first 8 have the thin outline, the last 4 a filled rectangle.
        let mut lumas = PackedLumas::new(300, 200);
        lumas.reserve_photos(12).unwrap();
        let both = [
            lumas_of(8, |img| rect_outline(img, 1)),
            lumas_of(4, rect_filled),
        ];
        for src in &both {
            for k in 0..src.len() {
                let img = RgbImage::from_fn(300, 200, |x, y| {
                    let v = src.luma(k, x as usize, y as usize).round() as u8;
                    Rgb([v, v, v])
                });
                lumas.push(&img).unwrap();
            }
        }
        assert!(judge(&outline_layer(), lumas, &never()).is_some());
    }

    #[test]
    fn scene_beside_leaves_out_the_inside_but_not_the_band() {
        let mut lines = Mask::new(300, 200);
        for x in 100..200 {
            lines.put_pixel(x, 60, Luma([255]));
            lines.put_pixel(x, 139, Luma([255]));
        }
        for y in 60..140 {
            lines.put_pixel(100, y, Luma([255]));
            lines.put_pixel(199, y, Luma([255]));
        }
        let beside = scene_beside(&lines, &lines, 300);
        // Long side 300: band 1 px, beside 2 px, inside up to 5 px from a line.
        assert_eq!(beside.get_pixel(150, 60).0[0], 0, "the line itself");
        assert_eq!(beside.get_pixel(150, 61).0[0], 0, "the band");
        assert_eq!(beside.get_pixel(150, 62).0[0], 255, "scene beside, inside");
        assert_eq!(beside.get_pixel(150, 58).0[0], 255, "scene beside, outside");
        assert_eq!(beside.get_pixel(150, 64).0[0], 255, "inside, near a line");
        assert_eq!(
            beside.get_pixel(150, 100).0[0],
            0,
            "inside, far from every line"
        );
        assert_eq!(beside.get_pixel(150, 50).0[0], 0, "outside, far");
    }

    #[test]
    fn a_solid_piece_bridged_into_thin_lines_is_no_line() {
        let draw = |img: &mut RgbImage| {
            rect_outline(img, 1);
            rect_filled_at(img, 202, 90, 212, 120);
        };
        let mut layer = outline_layer();
        for y in 90..120 {
            for x in 202..212 {
                if x == 202 || x == 211 || y == 90 || y == 119 {
                    layer.put_pixel(x, y, Luma([255]));
                }
            }
        }
        let lines = judge(&layer, lumas_of(5, draw), &never()).expect("thin lines");
        assert_eq!(lines.get_pixel(150, 60).0[0], 255, "the outline lost");
        assert_eq!(
            lines.get_pixel(202, 105).0[0],
            0,
            "the solid piece's edge is a line"
        );
        assert_eq!(
            lines.get_pixel(211, 105).0[0],
            0,
            "the solid piece's edge is a line"
        );
    }

    #[test]
    fn scene_beside_keeps_a_solid_part_of_the_layer() {
        let mut lines = Mask::new(300, 200);
        for x in 20..120 {
            lines.put_pixel(x, 100, Luma([255]));
        }
        // A solid part's outline 2 px below the lines' end.
        let mut layer = lines.clone();
        for y in 102..112 {
            for x in 122..132 {
                if x == 122 || x == 131 || y == 102 || y == 111 {
                    layer.put_pixel(x, y, Luma([255]));
                }
            }
        }
        let beside = scene_beside(&lines, &layer, 300);
        assert_eq!(
            beside.get_pixel(60, 102).0[0],
            255,
            "scene beside the lines"
        );
        assert_eq!(beside.get_pixel(122, 105).0[0], 0, "the solid part's edge");
        assert_eq!(
            beside.get_pixel(126, 106).0[0],
            0,
            "the solid part's inside"
        );
        assert_eq!(beside.get_pixel(120, 101).0[0], 0, "next to the solid part");
    }

    #[test]
    fn thin_lines_on_a_crop_match_the_whole_photo() {
        let mut layer = Mask::new(2400, 1600);
        for x in 600..1200 {
            layer.put_pixel(x, 800, Luma([255]));
        }
        let draw = |img: &mut RgbImage| {
            for x in 600..1200 {
                img.put_pixel(x, 800, Rgb([250, 250, 250]));
            }
        };
        let lumas = lumas_sized(4, 2400, 1600, draw);
        let mut mag = MagImage::new(2400, 1600);
        for x in 600..1200 {
            mag.put_pixel(x, 800, Luma([200.0]));
        }
        let win = window(&lumas, &mag, 80.0).expect("window");
        assert!(win.lumas.dimensions().0 < 2400, "the window is a crop");
        let (lines, beside) = thin_lines(&layer, &win, &never()).expect("thin lines");
        let whole = judge(&layer, lumas, &never()).expect("whole");
        assert_eq!(lines, whole);
        assert_eq!(beside, scene_beside(&whole, &layer, 2400));
        assert!(window(&lumas_of(1, |_| ()), &MagImage::new(300, 200), 80.0).is_none());
    }
}
