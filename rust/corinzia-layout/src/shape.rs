//! Each drawn thing's skylines, built as LilyPond builds a stencil's
//! (`lily/stencil-integral.cc`, `lily/freetype.cc`, `lily/lazy-skyline-pair.hh`):
//! glyph outlines and curves cut into straight segments (a cubic Bézier
//! into pieces about `QUANTIZATION_UNIT` long, a quadratic one replaced by
//! its chord), sloped lines widened by their thickness, polygons by their
//! edges, boxes as boxes; each side's skyline is the envelope of those
//! segments (`Skyline (segments, ...)`).
//!
//! Fast: a glyph's and a text's skylines are built once and cached, then
//! scaled and moved into place; a staff merges its objects' skylines only
//! when asked, two at a time (as LilyPond's `Lazy_skyline_pair` does).
//!
//! Ported from GNU LilyPond, Copyright (C) the LilyPond authors, under the
//! GNU General Public License, version 3 or later (see
//! `THIRD-PARTY-NOTICES.md`).

use crate::contour::Contour;
use crate::display::Item;
use crate::font::Font;
use std::collections::HashMap;
use std::rc::Rc;

/// `QUANTIZATION_UNIT` (`stencil-integral.cc`), staff spaces.
pub const QUANTIZATION_UNIT: f64 = 0.2;

/// A straight segment: x0, y0, x1, y1.
pub type Seg = [f64; 4];

/// A thing's two skylines, in the page's coordinates (y down): `up` its
/// outline seen from above (heights `-y`), `down` from below (heights `y`).
#[derive(Clone, Debug)]
pub struct SkyPair {
    pub up: Contour,
    pub down: Contour,
}

impl Default for SkyPair {
    fn default() -> Self {
        SkyPair { up: Contour::empty(true), down: Contour::empty(false) }
    }
}

impl SkyPair {
    /// The envelopes of `segs` (y down).
    pub fn from_segments(segs: &[Seg]) -> Self {
        SkyPair { up: Contour::from_segments(segs, 0.0, true), down: Contour::from_segments(segs, 0.0, false) }
    }
    pub fn from_box(r: [f32; 4]) -> Self {
        if !r.iter().all(|v| v.is_finite()) {
            return SkyPair::default();
        }
        SkyPair { up: Contour::from_boxes(&[r], 0.0, true), down: Contour::from_boxes(&[r], 0.0, false) }
    }
    pub fn is_empty(&self) -> bool {
        self.up.is_empty() && self.down.is_empty()
    }
    /// Scaled by `k` about the origin.
    pub fn scaled(&self, k: f64) -> Self {
        SkyPair { up: self.up.scaled(k), down: self.down.scaled(k) }
    }
    /// Moved by (dx, dy), y down.
    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.up.shift(dx);
        self.down.shift(dx);
        self.up.raise(-dy);
        self.down.raise(dy);
    }
    pub fn merge(&mut self, o: &SkyPair) {
        self.up.merge(&o.up);
        self.down.merge(&o.down);
    }
    /// Merges many: all their buildings built into one outline at once.
    pub fn merge_all(v: Vec<SkyPair>) -> SkyPair {
        match v.len() {
            0 => SkyPair::default(),
            1 => v.into_iter().next().unwrap_or_default(),
            _ => SkyPair {
                up: Contour::union(&v.iter().map(|p| &p.up).collect::<Vec<_>>()),
                down: Contour::union(&v.iter().map(|p| &p.down).collect::<Vec<_>>()),
            },
        }
    }
}

/// Collects an outline's segments as `ly_FT_add_outline_to_skyline` does,
/// scaled by `k` (font units to staff spaces) and flipped to y down.
pub struct Flatten {
    pub segs: Vec<Seg>,
    k: f64,
    at: (f64, f64),
    start: (f64, f64),
}

impl Flatten {
    pub fn new(k: f64) -> Self {
        Flatten { segs: Vec::new(), k, at: (0.0, 0.0), start: (0.0, 0.0) }
    }
    fn p(&self, x: f32, y: f32) -> (f64, f64) {
        (x as f64 * self.k, -(y as f64) * self.k)
    }
    fn line(&mut self, to: (f64, f64)) {
        self.segs.push([self.at.0, self.at.1, to.0, to.1]);
        self.at = to;
    }
}

impl ttf_parser::OutlineBuilder for Flatten {
    fn move_to(&mut self, x: f32, y: f32) {
        self.at = self.p(x, y);
        self.start = self.at;
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.p(x, y);
        self.line(to);
    }
    /// `curve2to`: "a second order bezier. We don't have code to handle
    /// these. Substitute a line segment instead."
    fn quad_to(&mut self, _x1: f32, _y1: f32, x: f32, y: f32) {
        let to = self.p(x, y);
        self.line(to);
    }
    /// `curve3to`: pieces by the chord's length over 0.2, at least 2.
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (p0, c1, c2, p3) = (self.at, self.p(x1, y1), self.p(x2, y2), self.p(x, y));
        let chord = ((p3.0 - p0.0).powi(2) + (p3.1 - p0.1).powi(2)).sqrt();
        let n = ((chord / QUANTIZATION_UNIT) as usize).max(2);
        for i in 1..n {
            let pt = bezier(p0, c1, c2, p3, i as f64 / n as f64);
            self.line(pt);
        }
        self.line(p3);
    }
    fn close(&mut self) {
        let s = self.start;
        if s != self.at {
            self.line(s);
        }
    }
}

fn bezier(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0, a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1)
}

/// `add_draw_bezier_segments`: pieces by the control polygon's length
/// over 0.2.
fn bezier_segments(p: [(f64, f64); 4], out: &mut Vec<Seg>) {
    let len: f64 = (0..3).map(|i| ((p[i + 1].0 - p[i].0).powi(2) + (p[i + 1].1 - p[i].1).powi(2)).sqrt()).sum();
    let n = (len / QUANTIZATION_UNIT).max(0.0) as usize;
    let mut last = p[0];
    for i in 1..n {
        let pt = bezier(p[0], p[1], p[2], p[3], i as f64 / n as f64);
        out.push([last.0, last.1, pt.0, pt.1]);
        last = pt;
    }
    out.push([last.0, last.1, p[3].0, p[3].1]);
}

/// `Lazy_skyline_pair::add_segment` with a thickness: widened by the
/// radius along the line's run and offset by it either side.
fn thick_segment(a: (f64, f64), b: (f64, f64), th: f64, out: &mut Vec<Seg>) {
    let r = th / 2.0;
    let (mut p, mut q) = (a, b);
    if p.0 > q.0 {
        std::mem::swap(&mut p, &mut q);
    }
    p.0 -= r;
    q.0 += r;
    for d in [-r, r] {
        out.push([p.0, p.1 + d, q.0, q.1 + d]);
    }
}

/// A text's cache key: string, size (bits), italic, bold, family.
type TextKey = (String, u32, bool, bool, &'static str);
/// A character's skylines and advance.
type CharSky = (SkyPair, f64);
/// A character's: character, size (bits), italic, bold, family.
type CharKey = (char, u32, bool, bool, &'static str);

thread_local! {
    static GLYPHS: std::cell::RefCell<HashMap<u32, Rc<SkyPair>>> = Default::default();
    static TEXTS: std::cell::RefCell<HashMap<TextKey, Rc<SkyPair>>> = Default::default();
    static CHARS: std::cell::RefCell<HashMap<CharKey, Option<Rc<CharSky>>>> = Default::default();
}

/// A glyph's skylines at scale 1 with its origin at (0, 0), cached.
fn glyph_pair(font: &Font, code: u32) -> Option<Rc<SkyPair>> {
    let g = crate::font::Glyph::of_code(code)?;
    let key = code | if font.has(g) { font.music.flag() } else { 0 };
    if let Some(p) = GLYPHS.with(|c| c.borrow().get(&key).cloned()) {
        return Some(p);
    }
    let segs = font.outline_segments(g)?;
    let p = Rc::new(SkyPair::from_segments(&segs));
    GLYPHS.with(|c| c.borrow_mut().insert(key, p.clone()));
    Some(p)
}

/// A text's skylines with its baseline's left end at (0, 0), cached.
fn text_pair(text: &str, size: f32, italic: bool, bold: bool) -> Option<Rc<SkyPair>> {
    let key = (text.to_string(), size.to_bits(), italic, bold, crate::display::engraving_text_font());
    if let Some(p) = TEXTS.with(|c| c.borrow().get(&key).cloned()) {
        return Some(p);
    }
    // Each character's skylines built once, then set along the line.
    let font = crate::display::engraving_text_font();
    let mut parts = Vec::with_capacity(text.len());
    let mut x = 0.0;
    for ch in text.chars() {
        let k = (ch, size.to_bits(), italic, bold, font);
        let cp = match CHARS.with(|c| c.borrow().get(&k).cloned()) {
            Some(v) => v,
            None => {
                let v = crate::display::char_outline_segments(ch, size, italic, bold).map(|(segs, adv)| Rc::new((SkyPair::from_segments(&segs), adv)));
                CHARS.with(|c| c.borrow_mut().insert(k, v.clone()));
                v
            }
        }?;
        parts.push((x, cp.clone()));
        x += cp.1;
    }
    // Spread to `text_width` where bold is faked wider.
    let w = crate::display::text_width(text, size, bold) as f64;
    let spread = if x > 0.0 && (w - x).abs() > 1e-4 { w / x } else { 1.0 };
    let placed: Vec<SkyPair> = parts
        .into_iter()
        .filter(|(_, cp)| !cp.0.is_empty())
        .map(|(x0, cp)| {
            let mut q = cp.0.clone();
            q.translate(x0 * spread, 0.0);
            q
        })
        .collect();
    let p = Rc::new(SkyPair::merge_all(placed));
    TEXTS.with(|c| c.borrow_mut().insert(key, p.clone()));
    Some(p)
}

/// The skylines of one drawn thing, where it is drawn.
pub fn item_pair(item: &Item, font: &Font) -> SkyPair {
    let fallback = || SkyPair::from_box(item.bounds(font));
    match item {
        Item::Glyph { glyph, at, scale, .. } if glyph & crate::byz_font::BYZ == 0 => match glyph_pair(font, *glyph) {
            Some(p) => {
                let mut p = if *scale == 1.0 { (*p).clone() } else { p.scaled(*scale as f64) };
                p.translate(at.x as f64, at.y as f64);
                p
            }
            None => fallback(),
        },
        Item::Text { text, at, size, italic, bold, anchor, angle, .. } if *angle == 0.0 => match text_pair(text, *size, *italic, *bold) {
            Some(p) => {
                let x0 = at.x - crate::display::text_width(text, *size, *bold) * (*anchor as f32) / 2.0;
                let mut p = (*p).clone();
                p.translate(x0 as f64, at.y as f64);
                p
            }
            None => fallback(),
        },
        // A sloped line (`draw-line`: a hairpin's): its thickness either
        // side. Straight ones (stems, barlines, staff and ledger lines) are
        // LilyPond's boxes.
        Item::Line { from, to, width, .. } if (from.x - to.x).abs() > 1e-3 && (from.y - to.y).abs() > 1e-3 => {
            let mut segs = Vec::with_capacity(2);
            thick_segment((from.x as f64, from.y as f64), (to.x as f64, to.y as f64), *width as f64, &mut segs);
            SkyPair::from_segments(&segs)
        }
        // A beam: a polygon, by its edges.
        Item::Quad { p, .. } => {
            let segs: Vec<Seg> = (0..4).map(|k| [p[k].x as f64, p[k].y as f64, p[(k + 1) % 4].x as f64, p[(k + 1) % 4].y as f64]).collect();
            SkyPair::from_segments(&segs)
        }
        // A slur or tie: its two curves.
        Item::Crescent { from, c1, c2, to, d1, d2, .. } => {
            let q = |p: &crate::display::Point| (p.x as f64, p.y as f64);
            let mut segs = Vec::new();
            bezier_segments([q(from), q(c1), q(c2), q(to)], &mut segs);
            bezier_segments([q(from), q(d1), q(d2), q(to)], &mut segs);
            SkyPair::from_segments(&segs)
        }
        _ => fallback(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::Glyph;

    #[test]
    fn glyph_skylines_follow_the_outline() {
        let font = Font::bravura();
        let head = |x: f32, y: f32| item_pair(&Item::glyph(Glyph::NoteheadBlack, x, y, 0), font);
        let (a, b) = (head(0.0, 0.0), head(0.5, 0.3));
        // Overlapping heads: each must move to clear the other.
        assert!(a.down.distance(&b.up, 0.0) > 0.3 && b.down.distance(&a.up, 0.0) > 0.3);
        // Side by side: they never meet.
        let c = head(3.0, 0.0);
        assert_eq!(a.down.distance(&c.up, 0.0), f64::NEG_INFINITY);
        // A black head reaches half a space above and below its centre, as its outline does.
        let bb = font.bbox(Glyph::NoteheadBlack);
        assert!((a.up.max_height() - bb.ne.1 as f64).abs() < 0.02, "{}", a.up.max_height());
        assert!((a.down.max_height() + bb.sw.1 as f64).abs() < 0.02, "{}", a.down.max_height());
    }

    #[test]
    fn sloped_lines_are_widened_by_their_thickness() {
        let font = Font::bravura();
        let l = item_pair(&Item::line(0.0, 0.0, 4.0, -2.0, 0.2, 0), font);
        // At x 2 the line is at y -1: its top 0.1 above.
        assert!((l.up.height(2.0) - 1.1).abs() < 1e-6);
        assert!((l.down.height(2.0) + 0.9).abs() < 1e-6);
    }
}
