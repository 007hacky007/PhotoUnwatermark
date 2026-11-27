mod common;

use image::{GrayImage, Luma, RgbImage};
use puw_core::mask::Mask;
use puw_core::ncc::masked_ncc;
use puw_core::template::{
    COARSE_REJECT, MatchBasis, MatchImage, MatchResult, MatchStatus, Transform, UNSURE,
    WatermarkTemplate, build_template, coarse_best, find, find_in, find_until, main_bbox,
    saved_score, scores_at, triangle_luma, within,
};
use std::path::Path;
use std::time::Instant;

fn names(set: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(set.join("marked"))
        .expect("read dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

fn rgb(set: &Path, sub: &str, name: &str) -> RgbImage {
    image::open(set.join(sub).join(format!("{name}.png")))
        .expect("open image")
        .to_rgb8()
}

fn gt(set: &Path, name: &str) -> Mask {
    image::open(set.join("mask").join(format!("{name}.png")))
        .expect("open mask")
        .to_luma8()
}

fn iou(a: &Mask, b: &Mask) -> f32 {
    assert_eq!(a.dimensions(), b.dimensions());
    let (mut inter, mut uni) = (0u64, 0u64);
    for (p, q) in a.pixels().zip(b.pixels()) {
        let (p, q) = (p.0[0] != 0, q.0[0] != 0);
        inter += (p && q) as u64;
        uni += (p || q) as u64;
    }
    if uni == 0 {
        0.0
    } else {
        inter as f32 / uni as f32
    }
}

fn timed_find(t: &WatermarkTemplate, img: &RgbImage) -> (MatchResult, f32) {
    let start = Instant::now();
    let r = find(t, img);
    (r, start.elapsed().as_secs_f32())
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[test]
fn masked_ncc_finds_shift() {
    let (iw, ih, tw, th, ox, oy) = (120, 90, 30, 20, 37, 51);
    let mut rng = Lcg(42);
    let image: Vec<f32> = (0..iw * ih).map(|_| rng.next() * 255.0).collect();
    let mut tmpl = vec![0f32; tw * th];
    for y in 0..th {
        for x in 0..tw {
            tmpl[y * tw + x] = image[(oy + y) * iw + ox + x];
        }
    }
    let ones = vec![1f32; tw * th];
    let map = masked_ncc(&image, iw, ih, &tmpl, &ones, tw, th);
    let ow = iw - tw + 1;
    assert_eq!(map.len(), ow * (ih - th + 1));
    let best = (0..map.len())
        .max_by(|&a, &b| map[a].total_cmp(&map[b]))
        .unwrap();
    assert_eq!((best % ow, best / ow), (ox, oy));
    assert!(map[best] > 0.99, "score {}", map[best]);
}

#[test]
fn fixed_set_all_found() {
    let set = common::synth_dir().join("fixed");
    let names = names(&set);
    assert_eq!(names.len(), 8);
    let t = build_template(&rgb(&set, "marked", &names[0]), &gt(&set, &names[0]));
    assert_eq!(t.pieces.len(), 1);
    for name in &names[1..] {
        let (r, secs) = timed_find(&t, &rgb(&set, "marked", name));
        let v = iou(&r.mask, &gt(&set, name));
        eprintln!(
            "fixed {name}: {:?} conf {:.3} iou {v:.3} {secs:.2}s",
            r.status, r.confidence
        );
        assert_eq!(
            r.status,
            MatchStatus::Found,
            "{name}: conf {}",
            r.confidence
        );
        assert!(v >= 0.8, "{name}: iou {v}");
    }
}

/// Marks that change the luma under their GT mask by less than this on average are treated as
/// invisible: `random/02` (white at alpha ~0.2 over a bright, textured 209 +- 28 background)
/// changes it by 6.9, every other synthetic mark by 16 or more.
const MIN_VISIBLE: f32 = 10.0;

/// Mean absolute luma change (ITU-R 601) the mark makes under its GT mask.
fn visibility(set: &Path, name: &str) -> f32 {
    let (m, c, g) = (
        rgb(set, "marked", name),
        rgb(set, "clean", name),
        gt(set, name),
    );
    let luma =
        |p: &image::Rgb<u8>| 0.299 * p.0[0] as f32 + 0.587 * p.0[1] as f32 + 0.114 * p.0[2] as f32;
    let (mut sum, mut n) = (0f32, 0f32);
    for ((a, b), q) in m.pixels().zip(c.pixels()).zip(g.pixels()) {
        if q.0[0] != 0 {
            sum += (luma(a) - luma(b)).abs();
            n += 1.0;
        }
    }
    sum / n.max(1.0)
}

/// Template from `random/00` (landscape 1536x1024) with its GT mask; the other 11 photos are
/// portrait and landscape at long side 1536 or 1024 with the mark elsewhere. A wrong `Found`
/// (IoU < 0.6) fails on any photo; >= 95 % of the visible marks must be `Found`, the rest
/// `Unsure`. An invisible mark may also end `NotFound`.
#[test]
fn random_set() {
    let set = common::synth_dir().join("random");
    let names = names(&set);
    assert_eq!(names.len(), 12);
    let t = build_template(&rgb(&set, "marked", &names[0]), &gt(&set, &names[0]));
    let (mut visible, mut found) = (0, 0);
    for name in &names[1..] {
        let img = rgb(&set, "marked", name);
        let (r, secs) = timed_find(&t, &img);
        let v = iou(&r.mask, &gt(&set, name));
        let vis = visibility(&set, name);
        eprintln!(
            "random {name} {:?} visibility {vis:.1}: {:?} conf {:.3} iou {v:.3} {secs:.2}s",
            img.dimensions(),
            r.status,
            r.confidence
        );
        if r.status == MatchStatus::Found {
            assert!(v >= 0.6, "{name}: wrong Found, iou {v}");
        }
        if vis < MIN_VISIBLE {
            continue;
        }
        visible += 1;
        match r.status {
            MatchStatus::Found => found += 1,
            MatchStatus::Unsure => {}
            MatchStatus::NotFound => panic!("{name}: NotFound, conf {}", r.confidence),
        }
    }
    assert!(visible >= 10, "only {visible} visible marks");
    assert!(found * 100 >= visible * 95, "Found {found} of {visible}");
}

/// Bounding box of the set pixels as `[x0, y0, x1, y1]`, the pixel edges (pixel `(x, y)` covers
/// `x..x + 1`).
fn edge_box(m: &Mask) -> [f32; 4] {
    let b = puw_core::mask::bbox(m).expect("a set pixel");
    [
        b.left() as f32,
        b.top() as f32,
        (b.right() + 1) as f32,
        (b.bottom() + 1) as f32,
    ]
}

/// `[x0, y0, x1, y1]` with both corners mapped through `t`.
fn mapped(t: &Transform, b: [f32; 4]) -> [f32; 4] {
    let (x0, y0) = t.apply(b[0], b[1]);
    let (x1, y1) = t.apply(b[2], b[3]);
    [x0, y0, x1, y1]
}

fn box_iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let w = (a[2].min(b[2]) - a[0].max(b[0])).max(0.0);
    let h = (a[3].min(b[3]) - a[1].max(b[1])).max(0.0);
    let area = |r: [f32; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    let inter = w * h;
    inter / (area(a) + area(b) - inter)
}

/// The transform of a `Found` result carries the reference's mark onto the photo's, across
/// sizes and orientations. `random/02` (invisible, see [`MIN_VISIBLE`]) need not be found.
#[test]
fn transform_maps_the_reference_onto_the_found_mark() {
    let set = common::synth_dir().join("random");
    let names = names(&set);
    let truth0 = gt(&set, &names[0]);
    let t = build_template(&rgb(&set, "marked", &names[0]), &truth0);
    let from = edge_box(&truth0);
    let mut portrait = 0;
    for name in &names[1..] {
        let img = rgb(&set, "marked", name);
        let r = find(&t, &img);
        if visibility(&set, name) < MIN_VISIBLE && r.status != MatchStatus::Found {
            continue;
        }
        assert_eq!(r.status, MatchStatus::Found, "{name}");
        let tr = r.transform.expect("a found mark has a transform");
        let v = box_iou(mapped(&tr, from), edge_box(&gt(&set, name)));
        eprintln!(
            "transform {name} {:?}: {tr:?} box iou {v:.3}",
            img.dimensions()
        );
        assert!(v >= 0.8, "{name}: box iou {v}");
        portrait += (img.height() > img.width()) as u32;
    }
    assert!(portrait >= 4, "only {portrait} portrait photos");
}

/// The fixed set's mark sits at the same place on photos of the same size.
#[test]
fn fixed_set_transform_is_identity() {
    let set = common::synth_dir().join("fixed");
    let names = names(&set);
    let t = build_template(&rgb(&set, "marked", &names[0]), &gt(&set, &names[0]));
    for name in &names {
        let r = find(&t, &rgb(&set, "marked", name));
        let tr = r.transform.expect("found");
        assert!(
            (tr.scale_x - 1.0).abs() <= 0.01 && (tr.scale_y - 1.0).abs() <= 0.01,
            "{name}: {tr:?}"
        );
        assert!(tr.dx.abs() <= 3.0 && tr.dy.abs() <= 3.0, "{name}: {tr:?}");
    }
}

#[test]
fn not_found_has_no_transform() {
    let random = common::synth_dir().join("random");
    let t = build_template(&rgb(&random, "marked", "00"), &gt(&random, "00"));
    let set = common::synth_dir().join("negative");
    let mut not_found = 0;
    for name in names(&set) {
        let r = find(&t, &rgb(&set, "marked", &name));
        assert_eq!(
            r.transform.is_none(),
            r.status == MatchStatus::NotFound,
            "{name}: {:?}",
            r.status
        );
        not_found += (r.status == MatchStatus::NotFound) as u32;
    }
    assert!(not_found >= 1, "no photo without the mark gave NotFound");
    let img = rgb(&random, "marked", "00");
    let empty = build_template(&img, &GrayImage::new(img.width(), img.height()));
    assert_eq!(find(&empty, &img).transform, None);
}

/// `m` plus a filled disc of radius 12 (the editor's default brush dot) at `(cx, cy)`.
fn with_dot(m: &Mask, cx: i64, cy: i64) -> Mask {
    let mut out = m.clone();
    for y in cy - 12..=cy + 12 {
        for x in cx - 12..=cx + 12 {
            if (x - cx).pow(2) + (y - cy).pow(2) <= 144 {
                out.put_pixel(x as u32, y as u32, Luma([255]));
            }
        }
    }
    out
}

/// A stray brush dot far from the mark: matching still finds the mark (the dot is carried along
/// at its offset, not searched for), the template's main box stays the mark's, and the saved
/// position scores as without the dot.
#[test]
fn stray_dot_is_carried_along() {
    let set = common::synth_dir().join("random");
    let names = names(&set);
    let truth0 = gt(&set, &names[0]);
    let b0 = puw_core::mask::bbox(&truth0).expect("mark");
    let (w, h) = truth0.dimensions();
    // 300 px beside the mark, on whichever side has room.
    let dx: i64 = if b0.left() > 320 { -300 } else { 300 };
    let (dot_x, dot_y) = (
        i64::from(if dx < 0 { b0.left() } else { b0.right() }) + dx,
        i64::from(b0.top()) + i64::from(b0.height()) / 2,
    );
    let area = with_dot(&truth0, dot_x, dot_y);
    let ref_img = rgb(&set, "marked", &names[0]);
    let t = build_template(&ref_img, &area);
    assert_eq!(t.pieces.len(), 2, "the dot is a piece of its own");
    let mb = main_bbox(&t).expect("main box");
    let rel = |v: i32, n: u32| v as f32 / n as f32;
    assert!((mb[0] - rel(b0.left(), w)).abs() < 0.01, "{mb:?}");
    assert!(mb[2] < 1.2 * rel(b0.width() as i32, w), "{mb:?}");
    let plain = build_template(&ref_img, &truth0);
    assert_eq!(saved_score(&t, &ref_img), saved_score(&plain, &ref_img));

    let mut found = 0;
    for name in &names[1..] {
        let img = rgb(&set, "marked", name);
        let truth = gt(&set, name);
        let (r, secs) = timed_find(&t, &img);
        let (p, _) = timed_find(&plain, &img);
        eprintln!(
            "dot {name}: {:?} conf {:.3} (without dot {:?} {:.3}) {secs:.2}s",
            r.status, r.confidence, p.status, p.confidence
        );
        assert_eq!(r.status, p.status, "{name}");
        if r.status != MatchStatus::Found {
            continue;
        }
        found += 1;
        // The mark is where it is without the dot, and the dot sits at its offset from it.
        let b = puw_core::mask::bbox(&p.mask).expect("found");
        let (iw, ih) = img.dimensions();
        let main_only: Mask = Mask::from_fn(iw, ih, |x, y| {
            let near = (x as i32) >= b.left() - 2
                && (x as i32) <= b.right() + 2
                && (y as i32) >= b.top() - 2
                && (y as i32) <= b.bottom() + 2;
            Luma([if near { r.mask.get_pixel(x, y).0[0] } else { 0 }])
        });
        assert!(iou(&main_only, &p.mask) > 0.95, "{name}");
        assert!(iou(&p.mask, &truth) >= 0.6, "{name}");
        // Offsets scale with the photo's long side.
        let k = iw.max(ih) as f32 / w.max(h) as f32;
        let ex = b.left() as f32 + (dot_x - i64::from(b0.left())) as f32 * k;
        let ey = b.top() as f32 + (dot_y - i64::from(b0.top())) as f32 * k;
        let (ex, ey) = (ex.round() as i64, ey.round() as i64);
        if (0..i64::from(iw)).contains(&ex) && (0..i64::from(ih)).contains(&ey) {
            assert_eq!(r.mask.get_pixel(ex as u32, ey as u32).0[0], 255, "{name}");
        }
    }
    assert!(found >= 9, "found {found}");
}

#[test]
fn negatives_never_found() {
    let fixed = common::synth_dir().join("fixed");
    let random = common::synth_dir().join("random");
    // Single-piece templates from the sets, the two-piece and the twin template (multi-piece
    // paths), and the stamped text template.
    let templates = [
        build_template(&rgb(&fixed, "marked", "00"), &gt(&fixed, "00")),
        build_template(&rgb(&random, "marked", "00"), &gt(&random, "00")),
        two_piece_template(&fixed).0,
        twin_template(&fixed),
        text_template(&fixed),
    ];
    let set = common::synth_dir().join("negative");
    let names = names(&set);
    assert_eq!(names.len(), 6);
    for (ti, t) in templates.iter().enumerate() {
        for name in &names {
            let r = find(t, &rgb(&set, "marked", name));
            eprintln!(
                "negative {name} (template {ti}): {:?} conf {:.3}",
                r.status, r.confidence
            );
            assert_ne!(
                r.status,
                MatchStatus::Found,
                "{name}: conf {}",
                r.confidence
            );
            if r.status == MatchStatus::NotFound {
                assert!(r.mask.pixels().all(|p| p.0[0] == 0));
            }
        }
    }
}

#[test]
fn roundtrip_serde() {
    let set = common::synth_dir().join("fixed");
    let t = build_template(&rgb(&set, "marked", "00"), &gt(&set, "00"));
    let json = serde_json::to_string(&t).expect("serialize");
    let back: WatermarkTemplate = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(back, t);
    let img = rgb(&set, "marked", "03");
    let (a, b) = (find(&t, &img), find(&back, &img));
    assert_eq!(a.status, b.status);
    assert_eq!(a.confidence, b.confidence);
    assert_eq!(a.mask, b.mask);
}

#[test]
fn empty_mask_gives_not_found() {
    let set = common::synth_dir().join("fixed");
    let img = rgb(&set, "marked", "00");
    let t = build_template(&img, &GrayImage::new(img.width(), img.height()));
    assert!(t.pieces.is_empty());
    let r = find(&t, &img);
    assert_eq!(r.status, MatchStatus::NotFound);
    assert_eq!(r.mask.dimensions(), img.dimensions());
    assert!(r.mask.pixels().all(|p| p.0[0] == 0));
}

/// Two-piece mark: a ring logo and, 60 px to its right, the outline text of the fixed set.
fn two_piece_layer(text: &Mask) -> Mask {
    let (r_out, r_in) = (40.0f32, 27.0f32);
    let gap = 60;
    let side = (2.0 * r_out) as u32 + 1;
    let w = side + gap + text.width();
    let h = side.max(text.height());
    let mut layer = GrayImage::new(w, h);
    let c = r_out;
    for y in 0..side {
        for x in 0..side {
            let d = ((x as f32 - c).powi(2) + (y as f32 - c).powi(2)).sqrt();
            // Ring plus a horizontal bar through the middle.
            let bar = (y as f32 - c).abs() <= 5.0 && d <= r_out;
            if (d <= r_out && d >= r_in) || bar {
                layer.put_pixel(x, y, Luma([255]));
            }
        }
    }
    let ty = (h - text.height()) / 2;
    for (x, y, p) in text.enumerate_pixels() {
        if p.0[0] != 0 {
            layer.put_pixel(side + gap + x, ty + y, Luma([255]));
        }
    }
    layer
}

/// Blend white through `layer` at `alpha` with `layer`'s top-left at `(x, y)`; returns the GT.
fn stamp(img: &mut RgbImage, layer: &Mask, x: u32, y: u32, alpha: f32) -> Mask {
    let mut gt = GrayImage::new(img.width(), img.height());
    for (lx, ly, p) in layer.enumerate_pixels() {
        if p.0[0] == 0 {
            continue;
        }
        let (ix, iy) = (x + lx, y + ly);
        let px = img.get_pixel_mut(ix, iy);
        for c in &mut px.0 {
            *c = (*c as f32 * (1.0 - alpha) + 255.0 * alpha).round() as u8;
        }
        gt.put_pixel(ix, iy, Luma([255]));
    }
    gt
}

fn crop_text(fixed: &Path) -> Mask {
    let m = gt(fixed, "00");
    let b = puw_core::mask::bbox(&m).expect("mark");
    image::imageops::crop_imm(&m, b.left() as u32, b.top() as u32, b.width(), b.height()).to_image()
}

/// Template from `fixed/clean/00` with the two-piece mark stamped at (200, 150).
fn two_piece_template(fixed: &Path) -> (WatermarkTemplate, Mask) {
    let layer = two_piece_layer(&crop_text(fixed));
    let mut ref_img = rgb(fixed, "clean", "00");
    let ref_gt = stamp(&mut ref_img, &layer, 200, 150, 0.3);
    (build_template(&ref_img, &ref_gt), layer)
}

const TOGETHER: [(u32, u32); 4] = [(900, 700), (60, 820), (520, 40), (1000, 380)];

/// Logo and text positions, moved independently of each other.
const APART: [((u32, u32), (u32, u32)); 4] = [
    ((100, 100), (900, 800)),
    ((1300, 200), (300, 600)),
    ((700, 850), (200, 300)),
    ((50, 900), (1000, 100)),
];

/// `fixed/clean/<i+1>` with the two-piece layer stamped as a whole at `TOGETHER[i]`.
fn together_case(fixed: &Path, layer: &Mask, i: usize) -> (RgbImage, Mask) {
    let mut img = rgb(fixed, "clean", &format!("{:02}", i + 1));
    let (x, y) = TOGETHER[i];
    let truth = stamp(&mut img, layer, x, y, 0.3);
    (img, truth)
}

/// `fixed/clean/<i+1>` with the logo and the text stamped separately at `APART[i]`.
fn apart_case(fixed: &Path, layer: &Mask, i: usize) -> (RgbImage, Mask) {
    let mut img = rgb(fixed, "clean", &format!("{:02}", i + 1));
    let logo = image::imageops::crop_imm(layer, 0, 0, 81, 81).to_image();
    let text = crop_text(fixed);
    let ((lx, ly), (tx, ty)) = APART[i];
    let g1 = stamp(&mut img, &logo, lx, ly, 0.3);
    let g2 = stamp(&mut img, &text, tx, ty, 0.3);
    (img, puw_core::mask::union(&g1, &g2))
}

#[test]
fn multi_piece_moved_together() {
    let fixed = common::synth_dir().join("fixed");
    let (t, layer) = two_piece_template(&fixed);
    assert_eq!(t.pieces.len(), 2);
    for i in 0..TOGETHER.len() {
        let (img, truth) = together_case(&fixed, &layer, i);
        let (r, secs) = timed_find(&t, &img);
        let v = iou(&r.mask, &truth);
        eprintln!(
            "two-piece together {i}: {:?} conf {:.3} iou {v:.3} {secs:.2}s",
            r.status, r.confidence
        );
        assert_eq!(r.status, MatchStatus::Found, "{i}: conf {}", r.confidence);
        assert!(v >= 0.6, "{i}: iou {v}");
    }
}

/// The pieces moved independently: the group match is carried by the text alone, so the
/// per-piece check rejects it and each piece is searched on its own.
#[test]
fn multi_piece_moved_apart() {
    let fixed = common::synth_dir().join("fixed");
    let (t, layer) = two_piece_template(&fixed);
    for i in 0..APART.len() {
        let (img, truth) = apart_case(&fixed, &layer, i);
        let (r, secs) = timed_find(&t, &img);
        let v = iou(&r.mask, &truth);
        eprintln!(
            "two-piece apart {i}: {:?} conf {:.3} iou {v:.3} {secs:.2}s",
            r.status, r.confidence
        );
        assert_eq!(r.status, MatchStatus::Found, "{i}: conf {}", r.confidence);
        assert!(v >= 0.6, "{i}: iou {v}");
    }
}

/// Template from `fixed/clean/00` with the fixed set's text stamped twice, 60 px apart (two
/// identical pieces).
fn twin_template(fixed: &Path) -> WatermarkTemplate {
    let text = crop_text(fixed);
    let mut ref_img = rgb(fixed, "clean", "00");
    let a = stamp(&mut ref_img, &text, 200, 150, 0.3);
    let b = stamp(&mut ref_img, &text, 200 + text.width() + 60, 150, 0.3);
    build_template(&ref_img, &puw_core::mask::union(&a, &b))
}

/// Positions of the two text copies for `twin_case`, moved independently of each other.
const TWINS: [((u32, u32), (u32, u32)); 4] = [
    ((100, 100), (900, 800)),
    ((1000, 200), (300, 600)),
    ((700, 850), (200, 300)),
    ((50, 900), (1000, 100)),
];

/// `fixed/clean/<i+1>` with the text stamped twice at `TWINS[i]`; the GT is the union.
fn twin_case(fixed: &Path, i: usize) -> (RgbImage, Mask) {
    let text = crop_text(fixed);
    let mut img = rgb(fixed, "clean", &format!("{:02}", i + 1));
    let ((ax, ay), (bx, by)) = TWINS[i];
    let a = stamp(&mut img, &text, ax, ay, 0.3);
    let b = stamp(&mut img, &text, bx, by, 0.3);
    (img, puw_core::mask::union(&a, &b))
}

/// Two identical pieces moved independently: the per-piece search must not put both on the
/// same instance and call that `Found`.
#[test]
fn twin_pieces_never_wrong_found() {
    let fixed = common::synth_dir().join("fixed");
    let t = twin_template(&fixed);
    assert_eq!(t.pieces.len(), 2);
    for i in 0..TWINS.len() {
        let (img, truth) = twin_case(&fixed, i);
        let (r, secs) = timed_find(&t, &img);
        let v = iou(&r.mask, &truth);
        eprintln!(
            "twins {i}: {:?} conf {:.3} iou {v:.3} {secs:.2}s",
            r.status, r.confidence
        );
        if r.status == MatchStatus::Found {
            assert!(v >= 0.6, "{i}: wrong Found, iou {v}");
        }
    }
}

/// The two pieces found independently but at clearly different scales (logo x1.35, text x1):
/// the geometry is inconsistent, so the photo may not be `Found`.
#[test]
fn multi_piece_inconsistent_scale_not_found() {
    let fixed = common::synth_dir().join("fixed");
    let (t, layer) = two_piece_template(&fixed);
    let logo = image::imageops::crop_imm(&layer, 0, 0, 81, 81).to_image();
    let big_logo = puw_core::mask::resize(&logo, 109, 109);
    for (i, ((lx, ly), (tx, ty))) in APART.into_iter().enumerate() {
        let mut img = rgb(&fixed, "clean", &format!("{:02}", i + 1));
        stamp(
            &mut img,
            &big_logo,
            lx.min(1536 - 110),
            ly.min(1024 - 110),
            0.3,
        );
        stamp(&mut img, &crop_text(&fixed), tx, ty, 0.3);
        let r = find(&t, &img);
        eprintln!(
            "inconsistent scale {i}: {:?} conf {:.3}",
            r.status, r.confidence
        );
        assert_ne!(r.status, MatchStatus::Found, "{i}: conf {}", r.confidence);
    }
}

/// Scale and position of the mark for `scaled_case`: the midpoints of the coarse scale grid
/// (the worst case for the coarse search).
const SCALED: [(f32, u32, u32); 9] = [
    (0.725, 900, 700),
    (0.775, 100, 850),
    (0.825, 500, 60),
    (0.925, 950, 400),
    (1.025, 300, 500),
    (1.1375, 800, 100),
    (1.2125, 100, 300),
    (1.2875, 600, 800),
    (1.3625, 900, 500),
];

/// Template from `fixed/clean/00` with the fixed set's text stamped at (300, 200).
fn text_template(fixed: &Path) -> WatermarkTemplate {
    let mut ref_img = rgb(fixed, "clean", "00");
    let ref_gt = stamp(&mut ref_img, &crop_text(fixed), 300, 200, 0.3);
    build_template(&ref_img, &ref_gt)
}

/// A 1536x1024 clean photo with the text stamped at `SCALED[i]`: the mark did not scale with
/// the photo.
fn scaled_case(fixed: &Path, i: usize) -> (RgbImage, Mask) {
    let text = crop_text(fixed);
    let (scale, x, y) = SCALED[i];
    let (w, h) = (text.width() as f32 * scale, text.height() as f32 * scale);
    let scaled = puw_core::mask::resize(&text, w.round() as u32, h.round() as u32);
    let mut img = rgb(fixed, "clean", &format!("{:02}", i % 7 + 1));
    let truth = stamp(&mut img, &scaled, x, y, 0.3);
    (img, truth)
}

#[test]
fn scaled_mark_found() {
    let fixed = common::synth_dir().join("fixed");
    let t = text_template(&fixed);
    let mut bad = Vec::new();
    for (i, &(scale, _, _)) in SCALED.iter().enumerate() {
        let (img, truth) = scaled_case(&fixed, i);
        let (r, secs) = timed_find(&t, &img);
        let v = iou(&r.mask, &truth);
        eprintln!(
            "scaled x{scale}: {:?} conf {:.3} iou {v:.3} {secs:.2}s",
            r.status, r.confidence
        );
        if r.status != MatchStatus::Found || v < 0.6 {
            bad.push(scale);
        }
    }
    assert!(
        bad.is_empty(),
        "not Found with iou >= 0.6 at scales {bad:?}"
    );
}

/// `scores_at` scores a template where `find` placed it: at the found transform it gives the
/// search's own score (the same placement, +-2 px), for a mark moved and scaled and for a mark
/// of two pieces moved together; at the identity it gives `saved_score`.
#[test]
fn scores_at_the_found_place() {
    let fixed = common::synth_dir().join("fixed");
    let text = text_template(&fixed);
    let (pair, layer) = two_piece_template(&fixed);
    let cases = (0..SCALED.len())
        .map(|i| (&text, scaled_case(&fixed, i).0))
        .chain((0..TOGETHER.len()).map(|i| (&pair, together_case(&fixed, &layer, i).0)));
    for (n, (t, img)) in cases.enumerate() {
        let r = find(t, &img);
        assert_eq!(r.status, MatchStatus::Found, "case {n}: premise");
        let at = scores_at(&[t], &img, r.transform.expect("found")).expect("same size")[0];
        assert!(
            (at - r.confidence).abs() <= 1e-4,
            "case {n}: {at:.4} at the found place, the search {:.4}",
            r.confidence
        );
        assert_eq!(
            scores_at(&[t], &img, Transform::IDENTITY),
            saved_score(t, &img).map(|s| vec![s]),
            "case {n}"
        );
    }
}

/// Prints score distributions and timings used to choose `FOUND`/`UNSURE`:
/// `cargo test -p puw-core --release --test template score_sweep -- --ignored --nocapture`.
#[test]
#[ignore = "prints score distributions, run with --release --nocapture"]
fn score_sweep() {
    let synth = common::synth_dir();
    let (fixed, random, negative) = (
        synth.join("fixed"),
        synth.join("random"),
        synth.join("negative"),
    );
    let (two, layer) = two_piece_template(&fixed);
    let t_fixed = build_template(&rgb(&fixed, "marked", "00"), &gt(&fixed, "00"));
    let t_random = build_template(&rgb(&random, "marked", "00"), &gt(&random, "00"));
    let mut times = Vec::new();
    let mut run = |t: &WatermarkTemplate, img: &RgbImage| {
        let (r, secs) = timed_find(t, img);
        times.push(secs);
        r
    };

    let mut pos: Vec<(String, f32)> = Vec::new();
    for n in names(&fixed).iter().skip(1) {
        pos.push((
            format!("fixed/{n}"),
            run(&t_fixed, &rgb(&fixed, "marked", n)).confidence,
        ));
    }
    for n in names(&random).iter().skip(1) {
        let tag = if visibility(&random, n) < MIN_VISIBLE {
            " (invisible)"
        } else {
            ""
        };
        let c = run(&t_random, &rgb(&random, "marked", n)).confidence;
        pos.push((format!("random/{n}{tag}"), c));
    }
    let text = text_template(&fixed);
    for (i, (scale, _, _)) in SCALED.iter().enumerate() {
        let c = run(&text, &scaled_case(&fixed, i).0).confidence;
        pos.push((format!("scaled x{scale}"), c));
    }
    let twin = twin_template(&fixed);
    for i in 0..TWINS.len() {
        let c = run(&twin, &twin_case(&fixed, i).0).confidence;
        pos.push((format!("twins {i}"), c));
    }
    for i in 0..TOGETHER.len() {
        let c = run(&two, &together_case(&fixed, &layer, i).0).confidence;
        pos.push((format!("two-piece together {i}"), c));
        let c = run(&two, &apart_case(&fixed, &layer, i).0).confidence;
        pos.push((format!("two-piece apart {i}"), c));
    }

    // Negatives: photos without the mark, for each template (its own source photo excluded).
    let mut neg: Vec<(String, f32)> = Vec::new();
    for (tn, t) in [
        ("fixed", &t_fixed),
        ("random", &t_random),
        ("two-piece", &two),
        ("text", &text),
        ("twin", &twin),
    ] {
        let mut photos: Vec<(String, RgbImage)> = Vec::new();
        for n in names(&negative) {
            photos.push((format!("negative/{n}"), rgb(&negative, "marked", &n)));
        }
        for (set, dir) in [("fixed", &fixed), ("random", &random)] {
            for n in names(dir).iter().skip(1) {
                photos.push((format!("{set}/clean/{n}"), rgb(dir, "clean", n)));
            }
        }
        for (name, img) in photos {
            neg.push((format!("{tn} template on {name}"), run(t, &img).confidence));
        }
    }

    for (label, v) in [("positives", &mut pos), ("negatives", &mut neg)] {
        v.sort_by(|a, b| a.1.total_cmp(&b.1));
        eprintln!("{label} ({}):", v.len());
        for (name, c) in v.iter() {
            eprintln!("  {c:.3} {name}");
        }
    }
    times.sort_by(f32::total_cmp);
    eprintln!(
        "find on 1024-1536 px photos: {} runs, median {:.2}s, max {:.2}s",
        times.len(),
        times[times.len() / 2],
        times[times.len() - 1]
    );

    // Large photos (mark scaled with the photo): fast path and full search.
    let big = |set: &Path, name: &str, w: u32, h: u32| {
        let img = image::imageops::resize(
            &rgb(set, "marked", name),
            w,
            h,
            image::imageops::FilterType::Triangle,
        );
        let gt =
            image::imageops::resize(&gt(set, name), w, h, image::imageops::FilterType::Nearest);
        (img, gt)
    };
    for (t, set, name, w, h) in [
        (&t_fixed, &fixed, "01", 6000, 4000),
        (&t_random, &random, "01", 4000, 6000),
    ] {
        let (img, truth) = big(set, name, w, h);
        let (r, secs) = timed_find(t, &img);
        let v = iou(&r.mask, &truth);
        eprintln!(
            "{w}x{h}: {:?} conf {:.3} iou {v:.3} in {secs:.2}s",
            r.status, r.confidence
        );
    }
}

/// `within` cuts each piece's shape down to the kept pixels, keeping its box and edges, and drops
/// pieces with nothing left; a mask of another size, or one that keeps nothing, gives `None`.
#[test]
fn within_cuts_the_pieces_to_the_kept_pixels() {
    let set = common::synth_dir().join("random");
    let names = names(&set);
    let truth = gt(&set, &names[0]);
    let b = puw_core::mask::bbox(&truth).expect("mark");
    let (w, h) = truth.dimensions();
    let dx: i64 = if b.left() > 320 { -300 } else { 300 };
    let dot = (
        i64::from(if dx < 0 { b.left() } else { b.right() }) + dx,
        i64::from(b.top()) + i64::from(b.height()) / 2,
    );
    let img = rgb(&set, "marked", &names[0]);
    let t = build_template(&img, &with_dot(&truth, dot.0, dot.1));
    assert_eq!(t.pieces.len(), 2);

    // Keep the left half of the mark only: the dot's piece goes, the mark's keeps its box.
    let cols = b.left() as u32..b.left() as u32 + b.width() / 2;
    let rows = b.top() as u32..=b.bottom() as u32;
    let keep = GrayImage::from_fn(w, h, |x, y| {
        Luma([if cols.contains(&x) && rows.contains(&y) {
            255
        } else {
            0
        }])
    });
    let cut = within(&t, &keep).expect("part of the mark is kept");
    assert_eq!(cut.pieces.len(), 1);
    let (mark, kept) = (
        t.pieces
            .iter()
            .find(|p| p.rel_bbox == cut.pieces[0].rel_bbox)
            .expect("same box"),
        &cut.pieces[0],
    );
    assert_eq!((kept.edges_w, kept.edges_h), (mark.edges_w, mark.edges_h));
    assert_eq!(kept.edges, mark.edges);
    let px = |p: &puw_core::template::Piece| {
        image::load_from_memory(&p.shape)
            .expect("png")
            .to_luma8()
            .pixels()
            .filter(|v| v.0[0] != 0)
            .count()
    };
    assert!(
        px(kept) > 0 && px(kept) < px(mark),
        "{} of {}",
        px(kept),
        px(mark)
    );
    // Kept everywhere: the template as it was.
    let all = GrayImage::from_pixel(w, h, Luma([255]));
    assert_eq!(within(&t, &all).as_ref(), Some(&t));
    assert!(within(&t, &GrayImage::new(w, h)).is_none());
    assert!(within(&t, &GrayImage::new(w / 2, h)).is_none());
}

/// A search that is told to stop gives up at once with `NotFound`.
#[test]
fn find_until_gives_up_when_told() {
    let set = common::synth_dir().join("random");
    let names = names(&set);
    let t = build_template(&rgb(&set, "marked", &names[0]), &gt(&set, &names[0]));
    let img = rgb(&set, "marked", &names[4]);
    assert_eq!(find(&t, &img).status, MatchStatus::Found, "premise");
    let stop = std::sync::atomic::AtomicBool::new(true);
    let start = Instant::now();
    let r = find_until(&t, &img, &stop);
    let secs = start.elapsed().as_secs_f32();
    assert_eq!(r.status, MatchStatus::NotFound);
    assert_eq!(r.confidence, 0.0);
    assert!(r.transform.is_none());
    let (_, full) = timed_find(&t, &img);
    eprintln!("stopped find {secs:.3} s, full find {full:.3} s");
    assert!(secs < full, "{secs:.3} s vs {full:.3} s");
}

/// The luma a prepared photo keeps (x 128, rounded, as `u16`) is the luma matching worked on
/// before, to within the rounding: on a photo at the reference size, so only the rounding is
/// checked here ([`reduction_is_close_to_triangle`] checks the reduction).
#[test]
fn prepared_luma_is_the_working_luma() {
    let img = rgb(&common::synth_dir().join("random"), "marked", "00");
    let (w, h) = img.dimensions();
    assert_eq!((w, h), (1536, 1024), "premise: at the reference size");
    let prepared = MatchImage::new(&img);
    assert_eq!(prepared.native_size(), (w, h));
    let old = triangle_luma(&img, w as usize, h as usize);
    let mut worst = 0f32;
    for y in 0..h {
        for x in 0..w {
            let d = (prepared.luma_at(x, y) - old[(y * w + x) as usize]).abs();
            worst = worst.max(d);
        }
    }
    assert!(worst <= 1.0 / 256.0 + 1e-4, "luma off by {worst}");
}

/// `fixed/marked/<name>` enlarged 4 x (6144 x 4096) with a triangle filter.
fn big(fixed: &Path, name: &str) -> RgbImage {
    let img = rgb(fixed, "marked", name);
    image::imageops::resize(&img, 6144, 4096, image::imageops::FilterType::Triangle)
}

/// A large photo is box-averaged by a whole factor before the triangle resize to the reference
/// space: its luma stays close to that of a plain triangle resize.
#[test]
fn reduction_is_close_to_triangle() {
    let img = big(&common::synth_dir().join("fixed"), "01");
    let prepared = MatchImage::new(&img);
    let plain = triangle_luma(&img, 1536, 1024);
    let (mut sum, mut worst) = (0f64, 0f32);
    for y in 0..1024u32 {
        for x in 0..1536u32 {
            let d = (prepared.luma_at(x, y) - plain[(y * 1536 + x) as usize]).abs();
            sum += d as f64;
            worst = worst.max(d);
        }
    }
    let mean = sum / (1536.0 * 1024.0);
    eprintln!("reduction against triangle: mean {mean:.3}, max {worst:.2} grey levels");
    assert!(mean < 1.0, "mean {mean:.3}");
    assert!(worst < 8.0, "max {worst:.2}");
}

/// The fixed set enlarged 4 x: the mark is found where it is, as on the photos at their size.
#[test]
fn big_photo_matches_like_small() {
    let fixed = common::synth_dir().join("fixed");
    let truth = image::imageops::resize(
        &gt(&fixed, "00"),
        6144,
        4096,
        image::imageops::FilterType::Nearest,
    );
    let t = build_template(&big(&fixed, "00"), &truth);
    let prepared = MatchImage::new(&big(&fixed, "01"));
    let r = find_in(&t, &prepared, &std::sync::atomic::AtomicBool::new(false));
    assert_eq!(r.status, MatchStatus::Found, "conf {:.3}", r.confidence);
    let tr = r.transform.expect("found");
    assert!(
        (tr.scale_x - 1.0).abs() <= 0.01 && (tr.scale_y - 1.0).abs() <= 0.01,
        "{tr:?}"
    );
    assert!(
        tr.dx.abs() <= 0.01 * 6144.0 && tr.dy.abs() <= 0.01 * 6144.0,
        "{tr:?}"
    );
}

/// A two-piece mark whose pieces moved apart is placed piece by piece: the result says so
/// (`PiecesApart`), its transform is the largest piece's, and matching with a set prior that
/// speaks for the saved position keeps it held back instead of putting the set position over
/// it.
#[test]
fn pieces_apart_basis() {
    let fixed = common::synth_dir().join("fixed");
    let ring =
        image::imageops::crop_imm(&two_piece_layer(&crop_text(&fixed)), 0, 0, 81, 81).to_image();
    let mut ref_img = rgb(&fixed, "marked", "00");
    let ring_at_ref = stamp(&mut ref_img, &ring, 60, 60, 0.3);
    let t = build_template(
        &ref_img,
        &puw_core::mask::union(&gt(&fixed, "00"), &ring_at_ref),
    );
    assert_eq!(t.pieces.len(), 2, "premise: text and ring");
    let mut img = rgb(&fixed, "marked", "01");
    stamp(&mut img, &ring, 880, 560, 0.3);
    let prepared = MatchImage::new(&img);
    let never = std::sync::atomic::AtomicBool::new(false);

    let r = find_in(&t, &prepared, &never);
    eprintln!(
        "pieces apart: {:?} {:?} {:.3}",
        r.status, r.basis, r.confidence
    );
    assert_ne!(r.status, MatchStatus::NotFound);
    assert_eq!(r.basis, MatchBasis::PiecesApart);
    let tr = r.transform.expect("placed");
    assert!(
        (tr.scale_x - 1.0).abs() * 1536.0 <= 3.0 && (tr.scale_y - 1.0).abs() * 1024.0 <= 3.0,
        "{tr:?}"
    );
    assert!(tr.dx.abs() <= 3.0 && tr.dy.abs() <= 3.0, "{tr:?}");

    let paths: Vec<std::path::PathBuf> = (0..8)
        .map(|i| fixed.join("marked").join(format!("0{i}.png")))
        .collect();
    let layers = puw_core::build_set_layers(&paths, &puw_core::Progress::none()).expect("layers");
    let prior = puw_core::PositionPrior::new(&t, &layers).expect("a prior");
    assert!(
        prior.speaks() && !prior.supports(),
        "premise: a prior that speaks"
    );
    let m = puw_core::match_in(&t, Some(&prior), &prepared, &never);
    eprintln!(
        "pieces apart, with the prior: {:?} {:?} {:.3}",
        m.status, m.basis, m.confidence
    );
    assert_eq!(m.status, MatchStatus::Unsure);
    assert_eq!(m.basis, MatchBasis::PiecesApart);
}

/// One golden row: label, status, basis, transform `[scale_x, scale_y, dx, dy]`, confidence.
type Golden = (&'static str, MatchStatus, MatchBasis, Option<[f32; 4]>, f32);

/// Recorded at edc07fc (before photos were prepared once), with `find` on the photos; `random 02`
/// re-recorded with `COARSE_REJECT`: the search is cut short and its confidence is the fast
/// path's.
#[rustfmt::skip]
const SYNTHETIC_GOLDEN: &[Golden] = &[
    ("random 00", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 1.0000, 0.000, 0.000]), 1.00000),
    ("random 01", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 1.0000, -304.000, 442.000]), 0.95076),
    ("random 02", MatchStatus::NotFound, MatchBasis::Search, None, 0.00642),
    ("random 03", MatchStatus::Found, MatchBasis::Search, Some([0.6700, 0.6700, -105.190, -293.460]), 0.79785),
    ("random 04", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 1.0000, 669.000, -138.000]), 0.94422),
    ("random 05", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 1.0000, -260.000, 199.000]), 0.80279),
    ("random 06", MatchStatus::Found, MatchBasis::Search, Some([0.6683, 0.6683, 439.763, 150.375]), 0.70931),
    ("random 07", MatchStatus::Found, MatchBasis::Search, Some([0.6700, 0.6700, -78.390, 417.410]), 0.82708),
    ("random 08", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 1.0000, -368.000, -30.000]), 0.98749),
    ("random 09", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 1.0000, 125.000, 222.000]), 0.88728),
    ("random 10", MatchStatus::Found, MatchBasis::Search, Some([0.6700, 0.6700, -184.250, -322.270]), 0.55331),
    ("random 11", MatchStatus::Found, MatchBasis::Search, Some([0.6703, 0.6703, -47.593, -316.391]), 0.80398),
    ("styles 00_centered_text", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 0.9995, 0.000, 0.000]), 1.00000),
    ("styles 01_corner_logo", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 0.9995, 0.000, 0.000]), 1.00000),
    ("styles 02_tiled_text", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 0.9995, 0.000, 0.000]), 1.00000),
    ("styles 03_overlay_lines", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 0.9995, 0.000, 0.000]), 1.00000),
    ("styles 04_outline_lettering", MatchStatus::Found, MatchBasis::Search, Some([1.0000, 0.9995, 0.000, 0.000]), 1.00000),
    ("negative 00", MatchStatus::NotFound, MatchBasis::Search, None, 0.18712),
    ("negative 01", MatchStatus::NotFound, MatchBasis::Search, None, 0.19382),
    ("negative 02", MatchStatus::NotFound, MatchBasis::Search, None, 0.17766),
    ("negative 03", MatchStatus::NotFound, MatchBasis::Search, None, 0.20087),
    ("negative 04", MatchStatus::NotFound, MatchBasis::Search, None, 0.20129),
    ("negative 05", MatchStatus::NotFound, MatchBasis::Search, None, 0.17402),
];

/// Whether `r` is the golden row `g`: the same status and basis, the transform within 0.5 px
/// (the scale over the reference's long side of 1536) and the confidence within 1e-3.
fn agrees(g: &Golden, r: &MatchResult) -> bool {
    let place = match (g.3, r.transform) {
        (None, None) => true,
        (Some([sx, sy, dx, dy]), Some(t)) => {
            (t.scale_x - sx).abs() * 1536.0 <= 0.5
                && (t.scale_y - sy).abs() * 1536.0 <= 0.5
                && (t.dx - dx).abs() <= 0.5
                && (t.dy - dy).abs() <= 0.5
        }
        _ => false,
    };
    g.1 == r.status && g.2 == r.basis && place && (r.confidence - g.4).abs() <= 1e-3
}

/// Matching a prepared photo gives what matching the photo gave before, on the synthetic sets
/// (all at or below the reference size): `random` with the template of photo 00, each `styles`
/// photo with its own truth, `negative` with the template of `fixed` 00.
#[test]
fn matching_is_unchanged_on_synthetic_sets() {
    let synth = common::synth_dir();
    let (fixed, random, styles, negative) = (
        synth.join("fixed"),
        synth.join("random"),
        synth.join("styles"),
        synth.join("negative"),
    );
    let never = std::sync::atomic::AtomicBool::new(false);
    let run = |t: &WatermarkTemplate, img: &RgbImage| find_in(t, &MatchImage::new(img), &never);
    let mut rows: Vec<(String, MatchResult)> = Vec::new();
    let t = build_template(&rgb(&random, "marked", "00"), &gt(&random, "00"));
    for n in names(&random) {
        rows.push((format!("random {n}"), run(&t, &rgb(&random, "marked", &n))));
    }
    for n in names(&styles) {
        let img = rgb(&styles, "marked", &n);
        rows.push((
            format!("styles {n}"),
            run(&build_template(&img, &gt(&styles, &n)), &img),
        ));
    }
    let t = build_template(&rgb(&fixed, "marked", "00"), &gt(&fixed, "00"));
    for n in names(&negative) {
        rows.push((
            format!("negative {n}"),
            run(&t, &rgb(&negative, "marked", &n)),
        ));
    }
    assert_eq!(rows.len(), SYNTHETIC_GOLDEN.len());
    let mut bad = Vec::new();
    for (g, (label, r)) in SYNTHETIC_GOLDEN.iter().zip(&rows) {
        assert_eq!(g.0, label);
        if !agrees(g, r) {
            bad.push(format!(
                "{label}: {:?} {:?} {:?} {:.5}",
                r.status, r.basis, r.transform, r.confidence
            ));
        }
    }
    assert!(bad.is_empty(), "changed rows:\n{}", bad.join("\n"));
}

/// `img` moved by `(dx, dy)` px, the uncovered edge filled by repeating the border.
fn shifted(img: &RgbImage, dx: i64, dy: i64) -> RgbImage {
    let (w, h) = img.dimensions();
    RgbImage::from_fn(w, h, |x, y| {
        let sx = (x as i64 - dx).clamp(0, w as i64 - 1) as u32;
        let sy = (y as i64 - dy).clamp(0, h as i64 - 1) as u32;
        *img.get_pixel(sx, sy)
    })
}

/// The coarse score of `t` on `img`.
fn coarse(t: &WatermarkTemplate, img: &RgbImage) -> f32 {
    coarse_best(t, &MatchImage::new(img)).unwrap_or(f32::NEG_INFINITY)
}

/// Labelled scores.
type Scores = Vec<(String, f32)>;

/// The coarse scores at the true placement (`random` with the template of 00, visible marks;
/// `styles`, each photo's own truth on itself shifted by 40 px; `fixed` with the template of 00)
/// and on the `negative` photos with each of those templates.
fn coarse_rows() -> (Scores, Scores) {
    let synth = common::synth_dir();
    let (fixed, random, styles, negative) = (
        synth.join("fixed"),
        synth.join("random"),
        synth.join("styles"),
        synth.join("negative"),
    );
    let (mut pos, mut neg) = (Vec::new(), Vec::new());
    let mut templates: Vec<(String, WatermarkTemplate)> = Vec::new();
    let t = build_template(&rgb(&random, "marked", "00"), &gt(&random, "00"));
    for n in names(&random).iter().skip(1) {
        if visibility(&random, n) >= MIN_VISIBLE {
            pos.push((
                format!("random {n}"),
                coarse(&t, &rgb(&random, "marked", n)),
            ));
        }
    }
    templates.push(("random".into(), t));
    for n in names(&styles) {
        let img = rgb(&styles, "marked", &n);
        let t = build_template(&img, &gt(&styles, &n));
        pos.push((format!("styles {n}"), coarse(&t, &shifted(&img, 40, 40))));
        templates.push((format!("styles {n}"), t));
    }
    let t = build_template(&rgb(&fixed, "marked", "00"), &gt(&fixed, "00"));
    for n in names(&fixed).iter().skip(1) {
        pos.push((format!("fixed {n}"), coarse(&t, &rgb(&fixed, "marked", n))));
    }
    templates.push(("fixed".into(), t));
    for (tn, t) in &templates {
        for n in names(&negative) {
            neg.push((
                format!("{tn} on negative {n}"),
                coarse(t, &rgb(&negative, "marked", &n)),
            ));
        }
    }
    (pos, neg)
}

/// Prints the coarse scores that set `COARSE_REJECT`:
/// `cargo test -p puw-core --release --test template coarse_score_sweep -- --ignored --nocapture`.
/// With `PUW_REAL_DIR` and `PUW_MODELS_DIR` also the lowest and highest over the photos of set-a
/// with set-a's drawing (the cleaned first guess of its representative photo), aggregates only.
#[test]
#[ignore = "prints score distributions, run with --release --nocapture"]
fn coarse_score_sweep() {
    let (pos, neg) = coarse_rows();
    let min = |v: &[(String, f32)]| v.iter().map(|r| r.1).fold(f32::INFINITY, f32::min);
    let max = |v: &[(String, f32)]| v.iter().map(|r| r.1).fold(f32::NEG_INFINITY, f32::max);
    for (n, c) in &pos {
        eprintln!("true placement {n}: {c:.3}");
    }
    for (n, c) in &neg {
        eprintln!("negative {n}: {c:.3}");
    }
    eprintln!(
        "true placement: {} rows, min {:.3}; negatives: {} rows, max {:.3}; COARSE_REJECT {COARSE_REJECT}",
        pos.len(),
        min(&pos),
        neg.len(),
        max(&neg)
    );
    let (Some(real), Some(models)) = (std::env::var_os("PUW_REAL_DIR"), common::models_dir())
    else {
        return;
    };
    let dir = Path::new(&real).join("set-a");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .expect("read set-a")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.is_file())
        .collect();
    paths.sort();
    let paths = &paths[..paths.len().min(8)];
    let engine = puw_core::Engine::new(
        &puw_core::engine::ModelPaths::from_dir(&models).expect("model files"),
        common::shipping_options(),
    )
    .expect("engine loads");
    let photos: Vec<_> = paths
        .iter()
        .map(|p| puw_core::load(p).expect("load"))
        .collect();
    let rep = &photos[0];
    let guess = puw_core::guess_photo(
        &engine,
        rep,
        &puw_core::SetLayers::none(),
        &puw_core::GuessOptions::default(),
    )
    .expect("guess");
    let drawing = band_cleaned(&guess.mask);
    let t = build_template(&rep.rgb, &drawing);
    let scores: Vec<f32> = photos[1..].iter().map(|p| coarse(&t, &p.rgb)).collect();
    eprintln!(
        "set-a: {} photos, coarse min {:.3} max {:.3}",
        scores.len(),
        scores.iter().copied().fold(f32::INFINITY, f32::min),
        scores.iter().copied().fold(f32::NEG_INFINITY, f32::max)
    );
}

/// A first guess as a person cleans it: groups with under a quarter of the largest group's
/// pixels removed, and a band of 1 % of the height erased across the top.
fn band_cleaned(guess: &Mask) -> Mask {
    let (w, h) = guess.dimensions();
    let comps = puw_core::mask::components(guess);
    let groups = puw_core::mask::group_near(&comps, 0.02 * w.max(h) as f32);
    let size = |g: &Vec<usize>| g.iter().map(|&i| u64::from(comps[i].pixels)).sum::<u64>();
    let most = groups.iter().map(size).max().expect("a group");
    let mut out = Mask::new(w, h);
    for c in groups
        .iter()
        .filter(|g| 4 * size(g) >= most)
        .flatten()
        .map(|&i| &comps[i])
    {
        let (ox, oy) = (c.bbox.left() as u32, c.bbox.top() as u32);
        for (x, y, p) in c.mask.enumerate_pixels() {
            if p.0[0] != 0 {
                out.put_pixel(ox + x, oy + y, *p);
            }
        }
    }
    let top = puw_core::mask::bbox(&out).expect("a set pixel").top() as u32;
    for y in top..(top + h / 100).min(h) {
        for x in 0..w {
            out.put_pixel(x, y, Luma([0]));
        }
    }
    out
}

/// Every `random` photo keeps its find with the cheap miss in place: `Found` or `Unsure` for the
/// visible marks (the invisible one may stay `NotFound`), no `Found` count below the recorded
/// 11, and every `styles` photo on its own truth stays `Found`.
#[test]
fn cheap_miss_keeps_every_find() {
    let synth = common::synth_dir();
    let (random, styles) = (synth.join("random"), synth.join("styles"));
    let t = build_template(&rgb(&random, "marked", "00"), &gt(&random, "00"));
    let mut found = 0;
    for n in names(&random) {
        let r = find(&t, &rgb(&random, "marked", &n));
        eprintln!("random {n}: {:?} {:.3}", r.status, r.confidence);
        if r.status == MatchStatus::Found {
            found += 1;
        }
        if visibility(&random, &n) >= MIN_VISIBLE {
            assert_ne!(r.status, MatchStatus::NotFound, "random {n}");
        }
    }
    assert!(found >= 11, "Found {found} of 12");
    for n in names(&styles) {
        let img = rgb(&styles, "marked", &n);
        let r = find(&build_template(&img, &gt(&styles, &n)), &img);
        assert_eq!(
            r.status,
            MatchStatus::Found,
            "styles {n}: {:.3}",
            r.confidence
        );
    }
}

/// Photos without the mark end `NotFound`. The brief asked for at least 4 of the 6 to be turned
/// away by the coarse score alone, but with the fixed template their coarse scores (0.30-0.36)
/// are above the lowest coarse score at a true placement (0.25), so none is: the count is
/// printed, not asserted (see `docs/notes/thresholds.md`, "Finding speed (Plan 2c)").
#[test]
fn cheap_miss_on_photos_without_it() {
    let synth = common::synth_dir();
    let (fixed, negative) = (synth.join("fixed"), synth.join("negative"));
    let t = build_template(&rgb(&fixed, "marked", "00"), &gt(&fixed, "00"));
    let (mut cheap, mut all) = (0, 0);
    for n in names(&negative) {
        let img = rgb(&negative, "marked", &n);
        let r = find(&t, &img);
        let c = coarse(&t, &img);
        eprintln!(
            "negative {n}: {:?} {:.3} coarse {c:.3}",
            r.status, r.confidence
        );
        assert_eq!(r.status, MatchStatus::NotFound, "negative {n}");
        assert!(r.confidence < UNSURE, "negative {n}: {}", r.confidence);
        all += 1;
        cheap += (c < COARSE_REJECT) as usize;
    }
    assert_eq!(all, 6);
    eprintln!("{cheap} of {all} below COARSE_REJECT {COARSE_REJECT}");
}

/// Photos the template's coarse score turns away (`coarse_best` below `COARSE_REJECT`): the
/// `styles` 02 and 03 drawings on the `negative` photos. Each ends `NotFound` with the fast
/// path's confidence (golden values recorded with the cut in place; the test fails with
/// `COARSE_REJECT` at 0, where the full search gives other confidences).
#[test]
fn coarse_reject_cuts_the_search_short() {
    let synth = common::synth_dir();
    let (styles, negative) = (synth.join("styles"), synth.join("negative"));
    let (mut cut, mut bad) = (0, Vec::new());
    for tn in ["02_tiled_text", "03_overlay_lines"] {
        let img = rgb(&styles, "marked", tn);
        let t = build_template(&img, &gt(&styles, tn));
        for n in names(&negative) {
            let photo = rgb(&negative, "marked", &n);
            let c = coarse(&t, &photo);
            if c >= COARSE_REJECT {
                continue;
            }
            let r = find(&t, &photo);
            eprintln!(
                "{tn} on negative {n}: coarse {c:.3} conf {:.5}",
                r.confidence
            );
            assert_eq!(r.status, MatchStatus::NotFound, "{tn} on {n}");
            assert!(r.mask.pixels().all(|p| p.0[0] == 0));
            let label = format!("{tn} on {n}");
            let ok = COARSE_CUT_GOLDEN
                .iter()
                .any(|g| g.0 == label && (r.confidence - g.1).abs() <= 1e-3);
            if !ok {
                bad.push(format!("(\"{label}\", {:.5}),", r.confidence));
            }
            cut += 1;
        }
    }
    assert!(
        bad.is_empty(),
        "rows not in the golden list:\n{}",
        bad.join("\n")
    );
    assert_eq!(cut, COARSE_CUT_GOLDEN.len());
}

/// Row label and the fast path's confidence.
#[rustfmt::skip]
const COARSE_CUT_GOLDEN: &[(&str, f32)] = &[
    ("02_tiled_text on 00", 0.05649),
    ("02_tiled_text on 01", 0.08648),
    ("02_tiled_text on 02", 0.06347),
    ("02_tiled_text on 03", 0.07110),
    ("02_tiled_text on 04", 0.07154),
    ("02_tiled_text on 05", 0.07800),
    ("03_overlay_lines on 00", 0.00000),
    ("03_overlay_lines on 01", 0.00162),
    ("03_overlay_lines on 03", 0.00000),
    ("03_overlay_lines on 04", 0.00119),
    ("03_overlay_lines on 05", 0.00238),
];
