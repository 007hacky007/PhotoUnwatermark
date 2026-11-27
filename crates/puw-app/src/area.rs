//! A binary area of a photo, and drawing one at a spot.

use puw_core::{Error, Mask};

use crate::Result;
use crate::spot::Spot;

/// A binary area of a photo, kept as its bounding box and one bit per pixel inside it, so a
/// watermark-sized area of a 36 MP photo takes kilobytes, not the 36 MB of a full-size [`Mask`].
/// An empty area keeps no pixels at all. Expanded only when needed ([`Area::resized`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Area {
    /// Size of the photo (upright pixels).
    w: u32,
    h: u32,
    /// The bounding box: top-left corner and size; zero size when the area is empty.
    x: u32,
    y: u32,
    bw: u32,
    bh: u32,
    /// Row by row, `bw.div_ceil(8)` bytes per row; bit `i % 8` of byte `i / 8` is pixel `x + i`.
    bits: Vec<u8>,
}

impl Area {
    /// The area of the non-zero pixels of `full`.
    pub fn from_mask(full: &Mask) -> Area {
        let (w, h) = full.dimensions();
        let Some(r) = puw_core::mask::bbox(full) else {
            return Area::empty(w, h);
        };
        let (x, y, bw, bh) = (r.left() as u32, r.top() as u32, r.width(), r.height());
        let stride = bw.div_ceil(8) as usize;
        let mut bits = vec![0u8; stride * bh as usize];
        let src = full.as_raw();
        for (j, out) in bits.chunks_exact_mut(stride).enumerate() {
            let start = (y as usize + j) * w as usize + x as usize;
            for (i, &v) in src[start..start + bw as usize].iter().enumerate() {
                if v != 0 {
                    out[i / 8] |= 1 << (i % 8);
                }
            }
        }
        Area {
            w,
            h,
            x,
            y,
            bw,
            bh,
            bits,
        }
    }

    /// No area on a photo of `w` x `h`.
    pub fn empty(w: u32, h: u32) -> Area {
        Area {
            w,
            h,
            x: 0,
            y: 0,
            bw: 0,
            bh: 0,
            bits: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.bw == 0 || self.bh == 0
    }

    /// The area at full size, 0/255.
    pub fn to_full(&self) -> Mask {
        self.resized(self.w, self.h)
    }

    /// The area at `tw` x `th`, 0/255: the same as [`puw_core::mask::resize_any`] of
    /// [`Area::to_full`] (a target pixel is set when any covered photo pixel overlaps it), but
    /// without making the full-size mask.
    pub fn resized(&self, tw: u32, th: u32) -> Mask {
        let mut out = Mask::new(tw, th);
        if self.is_empty() || tw == 0 || th == 0 {
            return out;
        }
        // Target pixels [t0, t1] overlapped by photo pixel `s` of `n`, mapped onto `t` pixels.
        let span = |s: u32, n: u32, t: u32| -> (usize, usize) {
            let (s, n, t) = (u64::from(s), u64::from(n), u64::from(t));
            let t0 = s * t / n;
            let t1 = ((s + 1) * t).div_ceil(n) - 1;
            (t0 as usize, t1 as usize)
        };
        let cols: Vec<(usize, usize)> =
            (0..self.bw).map(|i| span(self.x + i, self.w, tw)).collect();
        let stride = self.bw.div_ceil(8) as usize;
        let tw = tw as usize;
        let mut row = vec![false; tw];
        let dst: &mut [u8] = &mut out;
        for (j, line) in self.bits.chunks_exact(stride).enumerate() {
            if line.iter().all(|&b| b == 0) {
                continue;
            }
            row.fill(false);
            for (i, &(t0, t1)) in cols.iter().enumerate() {
                if line[i / 8] & (1 << (i % 8)) != 0 {
                    row[t0..=t1].fill(true);
                }
            }
            let (ty0, ty1) = span(self.y + j as u32, self.h, th);
            for ty in ty0..=ty1 {
                for (d, &r) in dst[ty * tw..(ty + 1) * tw].iter_mut().zip(&row) {
                    if r {
                        *d = 255;
                    }
                }
            }
        }
        out
    }

    /// Bytes this area takes in memory.
    #[cfg(test)]
    pub fn stored_bytes(&self) -> usize {
        std::mem::size_of::<Area>() + self.bits.capacity()
    }
}

impl Area {
    /// The pixel at `(x, y)` is set (false outside the photo).
    // Drawing at a spot is first used by the board's picture tasks.
    #[allow(dead_code)]
    fn get(&self, x: i64, y: i64) -> bool {
        let (i, j) = (x - i64::from(self.x), y - i64::from(self.y));
        if i < 0 || j < 0 || i >= i64::from(self.bw) || j >= i64::from(self.bh) {
            return false;
        }
        let stride = self.bw.div_ceil(8) as usize;
        let (i, j) = (i as usize, j as usize);
        self.bits[j * stride + i / 8] & (1 << (i % 8)) != 0
    }

    /// The bounding box of the set pixels as `[x, y, w, h]`; `None` when the area is empty.
    pub fn bounds(&self) -> Option<[u32; 4]> {
        (!self.is_empty()).then_some([self.x, self.y, self.bw, self.bh])
    }

    /// The area of an edit-size mask (`w` x `h`, non-zero = set). Fails when the length is wrong.
    pub fn from_edit_bytes(bytes: &[u8], w: u32, h: u32) -> Result<Area> {
        let mask = Mask::from_raw(w, h, bytes.to_vec()).ok_or_else(|| {
            Error::InvalidInput(format!(
                "area has {} values, expected {}x{}",
                bytes.len(),
                w,
                h
            ))
        })?;
        Ok(Area::from_mask(&mask))
    }

    /// The area drawn on a `w` x `h` target, `spot` mapping this area's pixels onto the target's.
    ///
    /// A target pixel is set when any source pixel within `r` (a square) of the one under its
    /// centre is set, `r` growing as the spot shrinks, so a downscale never drops a thin stroke
    /// and a scale of 1 or more is nearest-pixel. A spot that cannot be inverted gives an empty
    /// area.
    // First used by the board's picture tasks.
    #[allow(dead_code)]
    pub fn warp(&self, spot: &Spot, w: u32, h: u32) -> Area {
        let (Some(inv), false) = (spot.inverse(), self.is_empty()) else {
            return Area::empty(w, h);
        };
        let (a, b, c, d) = (
            f64::from(spot.a),
            f64::from(spot.d),
            f64::from(spot.b),
            f64::from(spot.e),
        );
        let p = a * a + b * b + c * c + d * d;
        let det = a * d - b * c;
        let s_max = ((p + (p * p - 4.0 * det * det).max(0.0).sqrt()) / 2.0).sqrt();
        let s_min = det.abs() / s_max;
        let r = (0.5 / s_min - 0.5 - 1e-4).ceil().clamp(0.0, 1.0e6) as i64;

        // The target box that can see a set pixel: this area's bounds grown by `r`, mapped.
        let (x0, y0) = (f64::from(self.x) - r as f64, f64::from(self.y) - r as f64);
        let (x1, y1) = (
            f64::from(self.x + self.bw) + r as f64,
            f64::from(self.y + self.bh) + r as f64,
        );
        let corners = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].map(|(x, y)| {
            let (u, v) = spot.apply(x as f32, y as f32);
            (f64::from(u), f64::from(v))
        });
        let lo = |f: fn(&(f64, f64)) -> f64, cap: u32| {
            let m = corners.iter().map(f).fold(f64::INFINITY, f64::min).floor();
            m.clamp(0.0, f64::from(cap)) as u32
        };
        let hi = |f: fn(&(f64, f64)) -> f64, cap: u32| {
            let m = corners
                .iter()
                .map(f)
                .fold(f64::NEG_INFINITY, f64::max)
                .ceil();
            m.clamp(0.0, f64::from(cap)) as u32
        };
        let (u0, u1) = (lo(|p| p.0, w), hi(|p| p.0, w));
        let (v0, v1) = (lo(|p| p.1, h), hi(|p| p.1, h));

        let mut out = Mask::new(w, h);
        for v in v0..v1 {
            for u in u0..u1 {
                let (x, y) = inv.apply(u as f32 + 0.5, v as f32 + 0.5);
                if !x.is_finite() || !y.is_finite() {
                    continue;
                }
                let (fx, fy) = (x.floor() as i64, y.floor() as i64);
                let hit = (fy - r..=fy + r).any(|sy| (fx - r..=fx + r).any(|sx| self.get(sx, sy)));
                if hit {
                    out.put_pixel(u, v, image::Luma([255]));
                }
            }
        }
        Area::from_mask(&out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use puw_core::mask::{binarize, resize_any};

    /// A `w` x `h` mask with a speckled block, the same for the same `seed`.
    fn speckles(w: u32, h: u32, seed: u32) -> Mask {
        Mask::from_fn(w, h, |x, y| {
            let v =
                (x.wrapping_mul(7919) ^ y.wrapping_mul(104_729) ^ seed).wrapping_mul(2_654_435_761);
            let inside = x > w / 5 && x < w / 2 + seed % 7 && y > h / 3 && y < h / 2 + 3;
            image::Luma([if inside && !v.is_multiple_of(5) {
                200
            } else {
                0
            }])
        })
    }

    fn area_of(w: u32, h: u32, pixels: &[(u32, u32)]) -> Area {
        let mut m = Mask::new(w, h);
        for &(x, y) in pixels {
            m.put_pixel(x, y, image::Luma([255]));
        }
        Area::from_mask(&m)
    }

    fn set_pixels(a: &Area) -> Vec<(u32, u32)> {
        let m = a.to_full();
        let mut v: Vec<_> = m
            .enumerate_pixels()
            .filter(|(_, _, p)| p.0[0] != 0)
            .map(|(x, y, _)| (x, y))
            .collect();
        v.sort_by_key(|&(x, y)| (y, x));
        v
    }

    #[test]
    fn area_resizes_like_the_full_mask() {
        for (w, h, seed) in [(37, 23, 1), (100, 61, 2), (13, 77, 3), (64, 64, 4)] {
            let full = speckles(w, h, seed);
            let area = Area::from_mask(&full);
            assert!(!area.is_empty());
            assert_eq!(area.to_full(), binarize(&full), "{w}x{h}");
            for (tw, th) in [(w / 3, h / 2), (w * 2 + 1, h * 3), (5, 9), (1, 1)] {
                assert_eq!(
                    area.resized(tw, th),
                    resize_any(&full, tw, th),
                    "{w}x{h} -> {tw}x{th}"
                );
            }
        }
        let none = Area::from_mask(&Mask::new(30, 20));
        assert!(none.is_empty());
        assert_eq!(none.resized(7, 5), Mask::new(7, 5));
        assert_eq!(none.stored_bytes(), std::mem::size_of::<Area>());
    }

    #[test]
    fn warp_identity_is_the_area() {
        let a = Area::from_mask(&speckles(60, 40, 3));
        assert_eq!(a.warp(&Spot::IDENTITY, 60, 40), a);
    }

    #[test]
    fn warp_shift_moves_the_bounds() {
        let a = area_of(40, 30, &[(5, 6), (9, 8)]);
        let moved = a.warp(&Spot::shift(10.0, 4.0), 40, 30);
        assert_eq!(a.bounds(), Some([5, 6, 5, 3]));
        assert_eq!(moved.bounds(), Some([15, 10, 5, 3]));
        assert_eq!(set_pixels(&moved), vec![(15, 10), (19, 12)]);
    }

    #[test]
    fn warp_half_keeps_thin_lines() {
        let line: Vec<_> = (0..40).map(|i| (i, i)).collect();
        let a = area_of(40, 40, &line);
        let half = a.warp(&Spot::scale(0.5, 0.5), 20, 20);
        let set = set_pixels(&half);
        for row in 0..20 {
            assert!(set.iter().any(|&(_, y)| y == row), "row {row} lost");
        }
    }

    #[test]
    fn warp_double_fills_blocks() {
        let a = area_of(10, 10, &[(3, 4)]);
        let big = a.warp(&Spot::scale(2.0, 2.0), 20, 20);
        assert_eq!(set_pixels(&big), vec![(6, 8), (7, 8), (6, 9), (7, 9)]);
    }

    #[test]
    fn warp_quarter_turn() {
        // An L of 5 x 3 pixels at (5, 5): the left column and the bottom row.
        let mut l: Vec<(u32, u32)> = (5..8).map(|y| (5, y)).collect();
        l.extend((6..10).map(|x| (x, 7)));
        let a = area_of(20, 20, &l);
        // A quarter turn about the centre of the box maps pixel (x, y) to (13 - y, x - 1).
        let turn = Spot::turn_about(std::f32::consts::FRAC_PI_2, 7.5, 6.5);
        let mut want: Vec<(u32, u32)> = l.iter().map(|&(x, y)| (13 - y, x - 1)).collect();
        want.sort_by_key(|&(x, y)| (y, x));
        assert_eq!(set_pixels(&a.warp(&turn, 20, 20)), want);
    }

    #[test]
    fn warp_clips_to_target() {
        let a = area_of(20, 10, &[(2, 2), (12, 2)]);
        let moved = a.warp(&Spot::shift(-5.0, 0.0), 20, 10);
        assert_eq!(set_pixels(&moved), vec![(7, 2)]);
        let off = a.warp(&Spot::shift(100.0, 0.0), 20, 10);
        assert!(off.is_empty());
    }

    #[test]
    fn warp_empty_is_empty() {
        let a = Area::empty(20, 10);
        assert!(a.warp(&Spot::scale(2.0, 2.0), 40, 20).is_empty());
        assert_eq!(a.warp(&Spot::IDENTITY, 7, 5), Area::empty(7, 5));
    }

    #[test]
    fn warp_degenerate_spot_is_empty() {
        let a = area_of(20, 10, &[(2, 2)]);
        let flat = Spot::scale(0.0, 1.0);
        assert!(a.warp(&flat, 20, 10).is_empty());
        let nan = Spot::shift(f32::NAN, 0.0);
        assert!(a.warp(&nan, 20, 10).is_empty());
    }

    #[test]
    fn from_edit_bytes_rejects_a_wrong_length() {
        assert!(Area::from_edit_bytes(&[0; 11], 4, 3).is_err());
        let a = Area::from_edit_bytes(&[0, 7, 0, 0, 0, 0], 3, 2).unwrap();
        assert_eq!(a.bounds(), Some([1, 0, 1, 1]));
        assert_eq!(Area::from_edit_bytes(&[0; 6], 3, 2).unwrap().bounds(), None);
    }
}
