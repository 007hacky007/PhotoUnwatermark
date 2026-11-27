//! Spots: where a group's shared shape lands on one photo.

use puw_core::Transform;
use serde::{Deserialize, Serialize};

use crate::images::edit_size;

/// An affine map from a group's shared shape (the frame) to one photo: a point `(x, y)` lands at
/// `(a x + c y + e, b x + d y + f)`, the matrix of an SVG `matrix(a b c d e f)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    pub a: f32,
    pub b: f32,
    pub c: f32,
    pub d: f32,
    pub e: f32,
    pub f: f32,
}

impl Spot {
    /// Every point stays where it is.
    pub const IDENTITY: Spot = Spot {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    /// Where the point `(x, y)` lands.
    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (
            self.a * x + self.c * y + self.e,
            self.b * x + self.d * y + self.f,
        )
    }

    /// This spot first, then `next`.
    pub fn then(&self, next: &Spot) -> Spot {
        Spot {
            a: next.a * self.a + next.c * self.b,
            b: next.b * self.a + next.d * self.b,
            c: next.a * self.c + next.c * self.d,
            d: next.b * self.c + next.d * self.d,
            e: next.a * self.e + next.c * self.f + next.e,
            f: next.b * self.e + next.d * self.f + next.f,
        }
    }

    /// The spot that undoes this one; `None` when it is not finite or flattens the plane.
    pub fn inverse(&self) -> Option<Spot> {
        let all = [self.a, self.b, self.c, self.d, self.e, self.f];
        if !all.iter().all(|v| v.is_finite()) {
            return None;
        }
        let det = self.a * self.d - self.b * self.c;
        if !det.is_finite() || det.abs() < 1e-9 {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Spot {
            a,
            b,
            c,
            d,
            e: -(a * self.e + c * self.f),
            f: -(b * self.e + d * self.f),
        })
    }

    /// The same placement as a core [`Transform`].
    pub fn from_transform(t: Transform) -> Spot {
        Spot {
            a: t.scale_x,
            b: 0.0,
            c: 0.0,
            d: t.scale_y,
            e: t.dx,
            f: t.dy,
        }
    }

    /// Scale about the origin.
    pub fn scale(sx: f32, sy: f32) -> Spot {
        Spot {
            a: sx,
            d: sy,
            ..Spot::IDENTITY
        }
    }

    /// Move by `(dx, dy)`.
    pub fn shift(dx: f32, dy: f32) -> Spot {
        Spot {
            e: dx,
            f: dy,
            ..Spot::IDENTITY
        }
    }

    /// Turn by `radians` about `(cx, cy)` (clockwise on screen for a positive angle, as y points
    /// down).
    pub fn turn_about(radians: f32, cx: f32, cy: f32) -> Spot {
        let (s, c) = radians.sin_cos();
        Spot {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: cx - c * cx + s * cy,
            f: cy - s * cx - c * cy,
        }
    }

    /// The same placement in edit pixels: from the frame's edit image to the photo's edit image,
    /// given the native sizes of both.
    pub fn to_edit(&self, frame: (u32, u32), photo: (u32, u32)) -> Spot {
        let (ef, ep) = (to_edit_scale(frame), to_edit_scale(photo));
        match ef.inverse() {
            Some(inv) => inv.then(self).then(&ep),
            None => *self,
        }
    }

    /// The inverse of [`Spot::to_edit`]: the native placement of an edit-pixel spot.
    pub fn from_edit(edit: &Spot, frame: (u32, u32), photo: (u32, u32)) -> Spot {
        let (ef, ep) = (to_edit_scale(frame), to_edit_scale(photo));
        match ep.inverse() {
            Some(inv) => ef.then(edit).then(&inv),
            None => *edit,
        }
    }

    /// Both spots put the four corners of a `box_wh` box within `tol_px` of each other.
    pub fn close_to(&self, other: &Spot, box_wh: (u32, u32), tol_px: f32) -> bool {
        let (w, h) = (box_wh.0 as f32, box_wh.1 as f32);
        [(0.0, 0.0), (w, 0.0), (0.0, h), (w, h)]
            .iter()
            .all(|&(x, y)| {
                let (px, py) = self.apply(x, y);
                let (qx, qy) = other.apply(x, y);
                (px - qx).hypot(py - qy) <= tol_px
            })
    }
}

/// Native pixels to edit pixels of an image of `size`.
fn to_edit_scale(size: (u32, u32)) -> Spot {
    let (ew, eh) = edit_size(size.0, size.1);
    Spot::scale(
        ew as f32 / size.0.max(1) as f32,
        eh as f32 / size.1.max(1) as f32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Spot {
        Spot::turn_about(0.3, 120.0, 80.0)
            .then(&Spot::scale(1.7, 0.6))
            .then(&Spot::shift(33.0, -12.0))
    }

    fn near(p: (f32, f32), q: (f32, f32), tol: f32) -> bool {
        (p.0 - q.0).abs() <= tol && (p.1 - q.1).abs() <= tol
    }

    #[test]
    fn then_and_inverse_round_trip() {
        let s = sample();
        let back = s.then(&s.inverse().unwrap());
        for (x, y) in [
            (0.0, 0.0),
            (10.0, 5.0),
            (300.0, 200.0),
            (-40.0, 70.0),
            (5.5, 9.25),
        ] {
            assert!(near(back.apply(x, y), (x, y), 1e-3), "({x}, {y})");
        }
        assert!(Spot::scale(0.0, 1.0).inverse().is_none());
        assert!(Spot::shift(f32::NAN, 0.0).inverse().is_none());
    }

    #[test]
    fn turn_about_keeps_the_centre() {
        let t = Spot::turn_about(1.1, 50.0, 30.0);
        assert!(near(t.apply(50.0, 30.0), (50.0, 30.0), 1e-4));
        assert!(near(
            t.apply(51.0, 30.0),
            (50.0 + 1.1f32.cos(), 30.0 + 1.1f32.sin()),
            1e-4
        ));
    }

    #[test]
    fn from_transform_matches_apply() {
        let t = Transform {
            scale_x: 1.4,
            scale_y: 0.8,
            dx: 12.0,
            dy: -3.0,
        };
        let s = Spot::from_transform(t);
        for (x, y) in [(0.0, 0.0), (100.0, 40.0), (-7.0, 9.0)] {
            assert!(near(s.apply(x, y), t.apply(x, y), 1e-4));
        }
    }

    #[test]
    fn edit_spot_round_trips_across_sizes() {
        let frame = (6000, 4000);
        for photo in [(4000, 6000), (900, 1200)] {
            let s = Spot::turn_about(0.05, 3000.0, 2000.0)
                .then(&Spot::scale(0.6, 0.6))
                .then(&Spot::shift(40.0, 25.0));
            let edit = s.to_edit(frame, photo);
            let back = Spot::from_edit(&edit, frame, photo);
            for (x, y) in [(0.0, 0.0), (6000.0, 4000.0), (1234.0, 3210.0)] {
                assert!(near(back.apply(x, y), s.apply(x, y), 1e-3), "{photo:?}");
            }
            // A frame point mapped natively then scaled to edit equals the frame's edit point
            // mapped by the edit spot.
            let (fe, pe) = (edit_size(frame.0, frame.1), edit_size(photo.0, photo.1));
            let (x, y) = (1500.0, 900.0);
            let (nx, ny) = s.apply(x, y);
            let native = (
                nx * pe.0 as f32 / photo.0 as f32,
                ny * pe.1 as f32 / photo.1 as f32,
            );
            let via_edit = edit.apply(
                x * fe.0 as f32 / frame.0 as f32,
                y * fe.1 as f32 / frame.1 as f32,
            );
            assert!(near(native, via_edit, 1e-2), "{photo:?}");
        }
    }

    #[test]
    fn close_to_uses_the_corners() {
        let a = Spot::IDENTITY;
        assert!(a.close_to(&Spot::shift(0.5, 0.0), (100, 50), 1.0));
        assert!(!a.close_to(&Spot::shift(2.0, 0.0), (100, 50), 1.0));
        // A small turn is invisible near the origin but not at the far corner.
        let turned = Spot::turn_about(0.02, 0.0, 0.0);
        assert!(a.close_to(&turned, (10, 10), 1.0));
        assert!(!a.close_to(&turned, (1000, 1000), 1.0));
    }

    #[test]
    fn spot_json_round_trips() {
        let s = sample();
        let json = serde_json::to_value(s).unwrap();
        let mut keys: Vec<_> = json.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["a", "b", "c", "d", "e", "f"]);
        let back: Spot = serde_json::from_value(json).unwrap();
        assert_eq!(back, s);
    }
}
