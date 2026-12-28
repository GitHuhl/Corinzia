//! The score canvas: engraved pages (display lists from corinzia-layout)
//! drawn as vector geometry, so every zoom level is sharp. Glyph outlines
//! come straight from Bravura; text is converted to paths as well. Geometry
//! is cached and rebuilt only when the engraving, zoom, pan or selection
//! changes.

use crate::editor::SlurHandle;
use corinzia_layout::display::{DisplayList, Item};
use corinzia_score::score::ids;
use corinzia_layout::font::Font as MusicFont;
use iced::mouse;
use iced::widget::canvas::{self, path, Cache, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};
use std::collections::HashMap;
use std::sync::OnceLock;

/// Pixels per staff space at zoom 1.
pub const BASE_PX: f32 = 8.0;
/// Gap between pages, in staff spaces.
const PAGE_GAP: f32 = 6.0;

const INK: Color = Color::from_rgb(0.08, 0.08, 0.1);
/// The selection on the white page: the accent, a shade deeper for contrast.
const SELECTED: Color = Color::from_rgb(0.85, 0.28, 0.09);
/// Signs of hidden marks (on screen only).
const HIDDEN: Color = Color::from_rgb(0.62, 0.64, 0.7);
const PLAYHEAD: Color = Color::from_rgb(0.16, 0.62, 0.36);
const CARET: Color = Color::from_rgb(0.12, 0.47, 0.90);

/// The colours of voices 1 to 4 on screen: black (as printed), then red,
/// green and blue, each dark enough to read on the page and apart from the
/// selection's orange and the caret's light blue.
pub const VOICE_COLOURS: [Color; 4] = [
    Color::from_rgb(0.0, 0.0, 0.0),
    Color::from_rgb(0.78, 0.06, 0.14),
    Color::from_rgb(0.05, 0.53, 0.24),
    Color::from_rgb(0.10, 0.22, 0.80),
];

/// Voice `v` (1 to 4)'s colour.
pub fn voice_colour(v: u8) -> Color {
    VOICE_COLOURS[(v.clamp(1, 4) - 1) as usize]
}

/// A picture's image handle, made once for its pixels.
fn picture_handle(p: &corinzia_layout::display::Picture) -> iced::advanced::image::Handle {
    type Handles = HashMap<usize, (std::sync::Weak<Vec<u8>>, iced::advanced::image::Handle)>;
    static HANDLES: OnceLock<std::sync::Mutex<Handles>> = OnceLock::new();
    let key = std::sync::Arc::as_ptr(&p.rgba) as usize;
    let mut map = HANDLES.get_or_init(Default::default).lock().unwrap();
    if let Some((w, h)) = map.get(&key) {
        if w.upgrade().is_some_and(|d| std::sync::Arc::ptr_eq(&d, &p.rgba)) {
            return h.clone();
        }
    }
    map.retain(|_, (w, _)| w.strong_count() > 0);
    let h = iced::advanced::image::Handle::from_rgba(p.width, p.height, p.rgba.to_vec());
    map.insert(key, (std::sync::Arc::downgrade(&p.rgba), h.clone()));
    h
}

/// Bravura glyph outlines as paths in staff spaces (y down), built once.
pub(crate) fn glyph_path(codepoint: u32) -> Option<Path> {
    static CACHE: OnceLock<std::sync::Mutex<HashMap<u32, Option<Path>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(p) = cache.lock().unwrap().get(&codepoint) {
        return p.clone();
    }
    struct B(path::Builder, f32);
    impl ttf_parser::OutlineBuilder for B {
        fn move_to(&mut self, x: f32, y: f32) {
            self.0.move_to(Point::new(x / self.1, -y / self.1));
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.0.line_to(Point::new(x / self.1, -y / self.1));
        }
        fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
            self.0.quadratic_curve_to(Point::new(x1 / self.1, -y1 / self.1), Point::new(x / self.1, -y / self.1));
        }
        fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
            let u = self.1;
            self.0.bezier_curve_to(Point::new(x1 / u, -y1 / u), Point::new(x2 / u, -y2 / u), Point::new(x / u, -y / u));
        }
        fn close(&mut self) {
            self.0.close();
        }
    }
    // Byzantine glyphs come from Neanes, the rest from Bravura.
    let (data, ch) = corinzia_layout::byz_font::glyph_source(codepoint);
    let face = ttf_parser::Face::parse(data, 0).ok()?;
    let gid = ch.and_then(|c| face.glyph_index(c));
    let path = gid.and_then(|g| {
        let mut b = B(path::Builder::new(), face.units_per_em() as f32 / 4.0);
        face.outline_glyph(g, &mut b).map(|_| b.0.build())
    });
    cache.lock().unwrap().insert(codepoint, path.clone());
    path
}

/// A glyph's ink box in staff spaces (y up), from its outline: (left,
/// bottom, right, top).
pub(crate) fn glyph_bounds(codepoint: u32) -> Option<(f32, f32, f32, f32)> {
    let (data, ch) = corinzia_layout::byz_font::glyph_source(codepoint);
    let face = ttf_parser::Face::parse(data, 0).ok()?;
    let r = face.glyph_bounding_box(face.glyph_index(ch?)?)?;
    let u = face.units_per_em() as f32 / 4.0;
    Some((r.x_min as f32 / u, r.y_min as f32 / u, r.x_max as f32 / u, r.y_max as f32 / u))
}

fn is_hit_target(codepoint: u32) -> bool {
    use corinzia_layout::font::Glyph::*;
    [NoteheadBlack, NoteheadHalf, NoteheadWhole, RestWhole, RestHalf, RestQuarter, Rest8th, Rest16th, Rest32nd, Rest64th]
        .iter()
        .any(|g| g.codepoint() == codepoint & !corinzia_layout::font::FONT_FLAGS)
}

/// Where each page sits, in staff spaces: pages side by side (Panorama has one).
pub fn page_origins(pages: &[DisplayList], vertical: bool) -> Vec<Vector> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for p in pages {
        out.push(if vertical { Vector::new(0.0, at) } else { Vector::new(at, 0.0) });
        at += if vertical { p.height } else { p.width } + PAGE_GAP;
    }
    out
}

/// A point on a cubic Bézier.
fn bezier(p: [corinzia_layout::display::Point; 4], t: f32) -> Point {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point::new(a * p[0].x + b * p[1].x + c * p[2].x + d * p[3].x, a * p[0].y + b * p[1].y + c * p[2].y + d * p[3].y)
}

/// A curve's middle line (between its two edges), as points.
fn midline(item: &Item) -> Option<Vec<Point>> {
    let Item::Crescent { from, c1, c2, to, d1, d2, .. } = item else { return None };
    let outer = [*from, *c1, *c2, *to];
    let inner = [*from, *d1, *d2, *to];
    Some((0..=24).map(|k| k as f32 / 24.0).map(|t| {
        let (a, b) = (bezier(outer, t), bezier(inner, t));
        Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0)
    }).collect())
}

/// The pieces of curve `id` (a slur, one per system), as (page, item).
fn curve_pieces<'a>(pages: &'a [DisplayList], id: u64) -> impl Iterator<Item = (usize, &'a Item)> + 'a {
    pages.iter().enumerate().flat_map(move |(k, p)| p.items.iter().filter(move |i| matches!(i, Item::Crescent { id: c, .. } if *c == id)).map(move |i| (k, i)))
}

/// Whether slur `id` is drawn above its notes.
pub fn slur_above(pages: &[DisplayList], id: u64) -> Option<bool> {
    let (_, item) = curve_pieces(pages, id).next()?;
    let Item::Crescent { from, c1, c2, to, .. } = item else { return None };
    Some((c1.y + c2.y) / 2.0 < (from.y + to.y) / 2.0)
}

/// The drag handles of slur `id` in desk coordinates: its two ends.
pub fn slur_handles(pages: &[DisplayList], origins: &[Vector], id: u64) -> Vec<(SlurHandle, Point)> {
    // A hairpin: at its narrow and wide ends, midway between its strokes.
    if ids::as_hairpin(id).is_some() {
        let mut ends: Vec<(usize, f32, f32, f32, f32)> = vec![]; // (page, x0, y at x0, x1, y at x1)
        for (k, p) in pages.iter().enumerate() {
            for item in &p.items {
                if let Item::Line { from, to, id: i, .. } = item {
                    if *i == id {
                        ends.push((k, from.x, from.y, to.x, to.y));
                    }
                }
            }
        }
        // Strokes come in pairs: the first pair starts it, the last ends it.
        let (Some(a), Some(b)) = (ends.get(..2), ends.len().checked_sub(2).and_then(|n| ends.get(n..))) else { return vec![] };
        let at = |k: usize, x: f32, y: f32| Point::new(x + origins[k].x, y + origins[k].y);
        return vec![(SlurHandle::Start, at(a[0].0, a[0].1, (a[0].2 + a[1].2) / 2.0)), (SlurHandle::End, at(b[0].0, b[0].3, (b[0].4 + b[1].4) / 2.0))];
    }
    let pieces: Vec<_> = curve_pieces(pages, id).collect();
    let (Some(&(k0, first)), Some(&(k1, last))) = (pieces.first(), pieces.last()) else { return vec![] };
    let at = |k: usize, p: Point| Point::new(p.x + origins[k].x, p.y + origins[k].y);
    let (Some(a), Some(b)) = (midline(first), midline(last)) else { return vec![] };
    vec![(SlurHandle::Start, at(k0, a[0])), (SlurHandle::End, at(k1, b[b.len() - 1]))]
}

/// The element under a point given in staff spaces (desk coordinates).
pub fn hit_test(pages: &[DisplayList], origins: &[Vector], at: Point) -> Option<u64> {
    let font = MusicFont::bravura();
    let mut best: Option<(f32, u64)> = None;
    for (p, o) in pages.iter().zip(origins) {
        let local = Point::new(at.x - o.x, at.y - o.y);
        for item in p.items.iter().chain(&p.signposts) {
            // Slurs (and ties, which select their note) along their curve;
            // notes and rests under them win.
            if let (Item::Crescent { id, .. }, Some(line)) = (item, midline(item)) {
                if *id != 0 && line.iter().any(|q| q.distance(local) < 0.45) && best.is_none_or(|b| b.0 > 3.0) {
                    best = Some((3.0, *id));
                }
                continue;
            }
            // A hairpin along its strokes.
            if let Item::Line { from, to, id, .. } = item {
                if ids::as_hairpin(*id).is_some() {
                    let (d, l2) = (Point::new(to.x - from.x, to.y - from.y), (to.x - from.x).powi(2) + (to.y - from.y).powi(2));
                    let t = if l2 > 0.0 { (((local.x - from.x) * d.x + (local.y - from.y) * d.y) / l2).clamp(0.0, 1.0) } else { 0.0 };
                    let q = Point::new(from.x + t * d.x, from.y + t * d.y);
                    if q.distance(local) < 0.45 && best.is_none_or(|b| b.0 > 3.0) {
                        best = Some((3.0, *id));
                    }
                }
                continue;
            }
            // Notes, rests and dynamics, and text that belongs to something
            // (titles, tempo marks, texts, chord symbols, lyrics).
            let id = match item {
                Item::Glyph { glyph, id, .. } if *id != 0 && (is_hit_target(*glyph) || ids::as_dynamic(*id).is_some() || ids::as_meter(*id).is_some()) => id,
                Item::Text { id, .. } if *id != 0 => id,
                _ => continue,
            };
            let r = item.bounds(font);
            let pad = 0.25;
            if local.x >= r[0] - pad && local.x <= r[2] + pad && local.y >= r[1] - pad && local.y <= r[3] + pad {
                let area = (r[2] - r[0]) * (r[3] - r[1]);
                if best.is_none_or(|b| area < b.0) {
                    best = Some((area, *id));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// A point on a staff: which part, where in time (quarters from the
/// movement start) and which line or space (half spaces below the top line).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaffPoint {
    /// The page it is on (movements shown one after another: which one).
    pub page: usize,
    pub part: usize,
    pub quarter: f64,
    pub step_below_top: i32,
}

/// A dynamic or lyric being dragged: where its note's head is (desk), on
/// which staff (its part), whether it may leave that staff (lyrics may,
/// dynamics not), and the note it snaps to: where (a staff point to drop
/// on) and how far from where it was (desk).
#[derive(Clone, Copy)]
struct MarkDrag {
    id: u64,
    moving: bool,
    head: Point,
    top: f32,
    part: usize,
    locked: bool,
    target: Option<(StaffPoint, Vector)>,
}

impl MarkDrag {
    /// From the item `id` (its ink): its staff and the notehead it belongs
    /// to (the nearest one on that staff).
    fn start(pages: &[DisplayList], origins: &[Vector], id: u64) -> Option<MarkDrag> {
        let (k, at) = pages.iter().enumerate().find_map(|(k, p)| {
            p.items.iter().find(|i| i.id() == id).and_then(|i| match i {
                Item::Glyph { at, .. } | Item::Text { at, .. } => Some((k, Point::new(at.x + origins[k].x, at.y + origins[k].y))),
                _ => None,
            })
        })?;
        let (_, st) = locate_staff(pages, origins, at)?;
        let head = staff_heads(&pages[k], origins[k], st).min_by(|a, b| (a.x - at.x).abs().total_cmp(&(b.x - at.x).abs()))?;
        Some(MarkDrag { id, moving: false, head, top: st.top + origins[k].y, part: st.part, locked: ids::as_dynamic(id).is_some(), target: None })
    }

    /// Snaps to the notehead nearest `desk` on the staff there (a dynamic:
    /// only on its own staff; elsewhere it keeps the last).
    fn snap_to(&mut self, pages: &[DisplayList], origins: &[Vector], desk: Point) {
        let Some((sp, st)) = locate_staff(pages, origins, desk) else { return };
        if self.locked && st.part != self.part {
            return;
        }
        let (page, origin) = (&pages[sp.page], origins[sp.page]);
        let Some(head) = staff_heads(page, origin, st).min_by(|a, b| (a.x - desk.x).abs().total_cmp(&(b.x - desk.x).abs())) else { return };
        let Some(at) = locate(pages, origins, Point::new(head.x + 0.5, st.top + origin.y + 2.0)) else { return };
        self.target = Some((at, Vector::new(head.x - self.head.x, st.top + origin.y - self.top)));
    }
}

/// The noteheads on staff `st` of `page` (desk points: their left, on
/// their line or space).
fn staff_heads<'a>(page: &'a DisplayList, origin: Vector, st: &'a corinzia_layout::display::StaffGeom) -> impl Iterator<Item = Point> + 'a {
    let (top, bottom) = (st.top - 6.0 * st.space, st.top + 10.0 * st.space);
    page.items.iter().filter_map(move |i| match i {
        Item::Glyph { glyph, at, .. } if is_notehead_glyph(*glyph) && at.y >= top && at.y <= bottom && at.x >= st.left && at.x <= st.right => Some(Point::new(at.x + origin.x, at.y + origin.y)),
        _ => None,
    })
}

/// Whether `id` is drawn as a notehead (SMuFL's noteheads block).
fn is_notehead(pages: &[DisplayList], id: u64) -> bool {
    pages.iter().any(|p| p.items.iter().any(|i| matches!(i, Item::Glyph { glyph, id: g, .. } if *g == id && is_notehead_glyph(*glyph))))
}

/// Whether `glyph` is in SMuFL's noteheads block, in any music font (the
/// font's flag bits masked off: a score in Emmentaler or Leland sets them).
fn is_notehead_glyph(glyph: u32) -> bool {
    (0xE0A0..=0xE0FF).contains(&(glyph & !corinzia_layout::font::FONT_FLAGS))
}

/// The staff point under a desk position: the nearest staff of the system
/// it falls in, with time interpolated between that system's columns.
pub fn locate(pages: &[DisplayList], origins: &[Vector], at: Point) -> Option<StaffPoint> {
    locate_staff(pages, origins, at).map(|(sp, _)| sp)
}

/// [`locate`], with the staff found.
fn locate_staff<'a>(pages: &'a [DisplayList], origins: &[Vector], at: Point) -> Option<(StaffPoint, &'a corinzia_layout::display::StaffGeom)> {
    for (page, (p, o)) in pages.iter().zip(origins).enumerate() {
        let local = Point::new(at.x - o.x, at.y - o.y);
        if local.x < 0.0 || local.y < 0.0 || local.x > p.width || local.y > p.height {
            continue;
        }
        // Nearest staff by vertical distance to its middle line, within reach.
        let st = p
            .staves
            .iter()
            .filter(|s| local.x >= s.left - 1.0 && local.x <= s.right + 1.0)
            .min_by(|a, b| (local.y - a.top - 2.0).abs().total_cmp(&(local.y - b.top - 2.0).abs()))?;
        if (local.y - st.top - 2.0).abs() > 9.0 {
            return None;
        }
        let cols: Vec<_> = p.columns.iter().filter(|c| c.system == st.system).collect();
        let quarter = match cols.iter().position(|c| c.x > local.x) {
            None => cols.last()?.quarter,
            Some(0) => cols[0].quarter,
            Some(i) => {
                let (a, b) = (cols[i - 1], cols[i]);
                a.quarter + (b.quarter - a.quarter) * ((local.x - a.x) / (b.x - a.x).max(1e-6)) as f64
            }
        };
        return Some((StaffPoint { page, part: st.part, quarter, step_below_top: ((local.y - st.top) * 2.0 / st.space.max(0.1)).round() as i32 }, st));
    }
    None
}

/// What a right-click can change on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextTarget {
    Clef,
    Key,
    /// A time signature, shown or hidden: its meter's index.
    Time(Option<usize>),
    /// A tempo mark, shown or hidden: its index.
    Tempo(usize),
    Barline,
}

/// The clef, key signature, time signature or barline under a desk point.
/// Their marks carry no id: they are told apart by glyph (accidentals of
/// notes carry the note's id, a key signature's do not) and barlines are
/// the vertical strokes as tall as a staff.
pub fn context_target(pages: &[DisplayList], origins: &[Vector], at: Point) -> Option<ContextTarget> {
    use corinzia_layout::font::Glyph::*;
    let font = MusicFont::bravura();
    let clefs = [GClef, FClef, CClef, GClef8vb, FClef8vb, GClef8va, GClef15ma, GClef15mb, FClef8va, FClef15mb, PercussionClef, TabClef6, TabClef4].map(|g| g.codepoint());
    let keys = [Sharp, Flat, Natural].map(|g| g.codepoint());
    let times: Vec<u32> = (0..10).map(TimeSigDigit).chain([TimeSigCommon, TimeSigCut]).map(|g| g.codepoint()).collect();
    let mut best: Option<(f32, ContextTarget)> = None;
    for (p, o) in pages.iter().zip(origins) {
        let local = Point::new(at.x - o.x, at.y - o.y);
        for item in p.items.iter().chain(&p.signposts) {
            let found = match item {
                // A tempo mark: its words, its metronome mark, or its sign.
                Item::Glyph { id, .. } | Item::Text { id, .. } if ids::as_tempo(*id).is_some() => {
                    let r = item.bounds(font);
                    let pad = 0.3;
                    if local.x < r[0] - pad || local.x > r[2] + pad || local.y < r[1] - pad || local.y > r[3] + pad {
                        continue;
                    }
                    ((local.x - (r[0] + r[2]) / 2.0).abs(), ContextTarget::Tempo(ids::as_tempo(*id).unwrap_or(0)))
                }
                Item::Glyph { glyph, id, .. } if *id == 0 || ids::as_meter(*id).is_some() => {
                    // (Whatever the music font: its bits aside.)
                    let glyph = &(*glyph & !corinzia_layout::font::FONT_FLAGS);
                    let kind = if *id == 0 && clefs.contains(glyph) {
                        ContextTarget::Clef
                    } else if *id == 0 && keys.contains(glyph) {
                        ContextTarget::Key
                    } else if times.contains(glyph) {
                        ContextTarget::Time(ids::as_meter(*id))
                    } else {
                        continue;
                    };
                    let r = item.bounds(font);
                    let pad = 0.3;
                    if local.x < r[0] - pad || local.x > r[2] + pad || local.y < r[1] - pad || local.y > r[3] + pad {
                        continue;
                    }
                    ((local.x - (r[0] + r[2]) / 2.0).abs(), kind)
                }
                Item::Line { from, to, id: 0, .. } if (from.x - to.x).abs() < 1e-3 && (from.y - to.y).abs() >= 3.9 => {
                    let (y0, y1) = (from.y.min(to.y), from.y.max(to.y));
                    let dx = (local.x - from.x).abs();
                    if dx > 0.6 || local.y < y0 - 0.5 || local.y > y1 + 0.5 {
                        continue;
                    }
                    (dx, ContextTarget::Barline)
                }
                _ => continue,
            };
            if best.is_none_or(|b| found.0 < b.0) {
                best = Some(found);
            }
        }
    }
    best.map(|b| b.1)
}

/// x of a written position in one system, interpolated between its columns.
fn column_x(page: &DisplayList, system: u32, quarter: f64) -> Option<f32> {
    let cols: Vec<_> = page.columns.iter().filter(|c| c.system == system).collect();
    let (first, last) = (cols.first()?, cols.last()?);
    if quarter < first.quarter - 1e-9 || quarter > last.quarter + 1e-9 {
        return None;
    }
    match cols.iter().position(|c| c.quarter >= quarter - 1e-9) {
        Some(0) | None => Some(cols[0].x.max(if quarter > first.quarter { last.x } else { first.x })),
        Some(i) => {
            let (a, b) = (cols[i - 1], cols[i]);
            if (b.quarter - quarter).abs() < 1e-9 {
                return Some(b.x);
            }
            Some(a.x + ((quarter - a.quarter) / (b.quarter - a.quarter).max(1e-9)) as f32 * (b.x - a.x))
        }
    }
}

/// Every note/rest glyph id inside a desk rectangle.
pub fn ids_in(pages: &[DisplayList], origins: &[Vector], a: Point, b: Point) -> Vec<u64> {
    let (x0, x1, y0, y1) = (a.x.min(b.x), a.x.max(b.x), a.y.min(b.y), a.y.max(b.y));
    let font = MusicFont::bravura();
    let mut out = Vec::new();
    for (p, o) in pages.iter().zip(origins) {
        for item in &p.items {
            let Item::Glyph { glyph, id, .. } = item else { continue };
            if *id == 0 || !is_hit_target(*glyph) {
                continue;
            }
            let r = item.bounds(font);
            let (cx, cy) = ((r[0] + r[2]) / 2.0 + o.x, (r[1] + r[3]) / 2.0 + o.y);
            if cx >= x0 && cx <= x1 && cy >= y0 && cy <= y1 && !out.contains(id) {
                out.push(*id);
            }
        }
    }
    out
}

#[derive(Debug, Clone)]
pub enum ViewEvent {
    /// A click (no drag): the element hit, where, and with Shift held.
    Click { hit: Option<u64>, at: Option<StaffPoint>, shift: bool },
    /// A rubber band: the notes and rests inside it.
    Marquee { ids: Vec<u64>, shift: bool },
    Pan(Vector),
    Zoom { factor: f32, around: Point },
    /// An end of the selected slur dragged to a point in the score.
    SlurDrag { handle: SlurHandle, at: StaffPoint },
    /// The drag is over: the next one is a new undo step.
    SlurDragEnd,
    /// A notehead dragged up or down: its pitch moves `steps` staff
    /// positions from where it was when the drag began.
    PitchDrag { id: u64, steps: i32 },
    /// The pitch drag is over (the mouse released).
    PitchDragEnd,
    /// A text box moved by so much (staff spaces), or by its handle made
    /// wider.
    BoxDrag { id: u64, resize: bool, by: Vector },
    /// The text box drag is over.
    BoxDragEnd,
    /// A dynamic or a lyric dragged and let go here: onto the note there.
    MarkDrop { id: u64, at: StaffPoint },
    /// A second click on the same spot: edit what is there.
    DoubleClick { hit: Option<u64> },
    /// A right-click (no drag) on a clef, key or time signature or barline;
    /// `screen` is the pointer in the canvas.
    Context { target: ContextTarget, at: Option<StaffPoint>, screen: Point },
}

/// The note that note input would write under the pointer, drawn as a
/// shadow: its notehead and dots, snapped to the duration's grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ghost {
    pub glyph: u32,
    pub dots: u8,
    /// The grid, in quarters (the undotted duration).
    pub grid: f64,
}

/// The input caret: a part and a time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Caret {
    pub part: usize,
    pub quarter: f64,
    /// The voice notes are written into (1 to 4): the caret's colour when
    /// voices are coloured.
    pub voice: Option<u8>,
    /// Chord mode: notes stack at the caret, shown by a + at its top.
    pub chord: bool,
}

/// A highlighted passage: parts `from..=to`, quarters `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Highlight {
    pub part_from: usize,
    pub part_to: usize,
    pub start: f64,
    pub end: f64,
}

#[derive(Clone)]
pub struct ScoreView<'a> {
    pub pages: &'a [DisplayList],
    pub vertical: bool,
    pub zoom: f32,
    pub pan: Vector, // screen pixels
    /// Ids drawn in the selection colour (a note, or a passage's contents).
    pub selected: &'a std::collections::HashSet<u64>,
    /// The voice (1 to 4) of each note, rest and chord by id, when notes
    /// are coloured by voice; ids not in it are drawn in ink.
    pub voices: Option<&'a HashMap<u64, u8>>,
    pub caret: Option<Caret>,
    pub highlight: Option<Highlight>,
    /// The playback position (written quarters) while playing, and the
    /// pages of the movement playing.
    pub playhead: Option<(f64, std::ops::Range<usize>)>,
    /// The pages of the movement being edited (several movements may be
    /// shown): the caret and the passage are drawn there.
    pub active: std::ops::Range<usize>,
    /// The slur selected: drawn with drag handles.
    pub slur: Option<u64>,
    /// In note input: the note a click would write.
    pub ghost: Option<Ghost>,
    /// The text boxes on the pages (desk rectangles), and the one selected
    /// (outlined, with a handle at its right edge to make it wider).
    pub boxes: Vec<(u64, Rectangle)>,
    pub box_selected: Option<u64>,
    pub cache: &'a Cache,
    /// In Panorama: the cache for the header kept at the left edge, what it
    /// holds, and the pages' generation.
    pub header: Option<(&'a Cache, &'a std::cell::Cell<u64>, u64)>,
    /// The scale (pixels per staff space) `cache` holds the pages at: they
    /// are drawn once there, unpanned, and placed by a transformation (see
    /// `ScoreCanvas`), so panning and zooming do not draw them again.
    pub drawn_px: f32,
}

/// How far (pixels) a press may move and still be a click.
const CLICK_SLOP: f32 = 8.0;

/// How soon a second click makes a double-click.
const DOUBLE_CLICK: std::time::Duration = std::time::Duration::from_millis(450);

#[derive(Default)]
pub struct Interaction {
    press: Option<Point>,
    current: Option<Point>,
    marquee: bool,
    panning: Option<Point>,
    /// The end of the selected slur being dragged.
    slur_drag: Option<SlurHandle>,
    /// A press on a notehead: its id, and the height of a staff step (desk
    /// units). Moved past the slop, it drags the pitch.
    pitch_press: Option<(u64, f32)>,
    /// Dragging a pitch: the steps last sent.
    pitch_drag: Option<i32>,
    /// A press on a dynamic or a lyric, being dragged to another note.
    mark_drag: Option<MarkDrag>,
    /// A press on a text box: its id, whether on its handle (a resize),
    /// the desk point last sent, and whether it has moved past the slop.
    box_drag: Option<(u64, bool, Point, bool)>,
    /// When and where the last click was (for double-clicks).
    last_click: Option<(std::time::Instant, Point)>,
    modifiers: iced::keyboard::Modifiers,
    /// Where a right button went down, until it drags (then it pans).
    right_press: Option<Point>,
    /// The pointer over the canvas (for the note-input shadow).
    hover: Option<Point>,
    /// Fingers on a touchscreen (two pinch to zoom and pan).
    fingers: Vec<(iced::touch::Finger, Point)>,
}

impl ScoreView<'_> {
    fn scale(&self) -> f32 {
        self.zoom * BASE_PX
    }
    /// The end of the selected slur whose handle is at `desk`.
    fn slur_target(&self, desk: Point) -> Option<SlurHandle> {
        let id = self.slur?;
        let origins = page_origins(self.pages, self.vertical);
        // Handles keep a usable size when zoomed out.
        let reach = (0.7f32).max(6.0 / self.scale());
        let handles = slur_handles(self.pages, &origins, id);
        handles.iter().filter(|(_, p)| p.distance(desk) < reach).min_by(|a, b| a.1.distance(desk).total_cmp(&b.1.distance(desk))).map(|(h, _)| *h)
    }
    /// The text box under `desk`: its id, and whether on the selected
    /// box's handle (its right edge's middle).
    fn box_at(&self, desk: Point) -> Option<(u64, bool)> {
        let reach = (0.8f32).max(8.0 / self.scale());
        if let Some((id, r)) = self.box_selected.and_then(|s| self.boxes.iter().find(|(id, _)| *id == s)) {
            if Point::new(r.x + r.width, r.y + r.height / 2.0).distance(desk) < reach {
                return Some((*id, true));
            }
        }
        self.boxes.iter().find(|(_, r)| r.expand(0.3).contains(desk)).map(|(id, _)| (*id, false))
    }
    fn to_desk(&self, p: Point) -> Point {
        Point::new((p.x - self.pan.x) / self.scale(), (p.y - self.pan.y) / self.scale())
    }
}

impl canvas::Program<ViewEvent> for ScoreView<'_> {
    type State = Interaction;

    fn update(&self, state: &mut Interaction, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<ViewEvent>> {
        let pos = cursor.position_in(bounds);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = pos?;
                // On the selected slur: a handle, or the curve (moves it all).
                if let Some(h) = self.slur_target(self.to_desk(p)) {
                    state.slur_drag = Some(h);
                    return Some(canvas::Action::capture());
                }
                state.press = Some(p);
                state.current = Some(p);
                state.marquee = false;
                state.pitch_drag = None;
                state.box_drag = self.box_at(self.to_desk(p)).map(|(id, resize)| (id, resize, self.to_desk(p), false));
                // A dynamic or a lyric: dragged to another note.
                state.mark_drag = (!state.modifiers.shift() && state.box_drag.is_none())
                    .then(|| hit_test(self.pages, &page_origins(self.pages, self.vertical), self.to_desk(p)))
                    .flatten()
                    .filter(|&id| ids::as_dynamic(id).is_some() || ids::as_lyric(id).is_some())
                    .and_then(|id| MarkDrag::start(self.pages, &page_origins(self.pages, self.vertical), id));
                // On a single notehead (no Shift): a drag changes its pitch.
                let origins = page_origins(self.pages, self.vertical);
                let desk = self.to_desk(p);
                state.pitch_press = (!state.modifiers.shift())
                    .then(|| hit_test(self.pages, &origins, desk))
                    .flatten()
                    .filter(|&id| is_notehead(self.pages, id))
                    .and_then(|id| locate_staff(self.pages, &origins, desk).map(|(_, st)| (id, st.space.max(0.1) / 2.0)));
                Some(canvas::Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(b @ (mouse::Button::Middle | mouse::Button::Right))) => {
                let p = pos?;
                state.panning = Some(p);
                state.right_press = (*b == mouse::Button::Right).then_some(p);
                Some(canvas::Action::capture())
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                state.hover.take().map(|_| canvas::Action::request_redraw())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let hover = std::mem::replace(&mut state.hover, pos.filter(|_| self.ghost.is_some()));
                if let (Some(from), Some(p)) = (state.right_press, pos) {
                    if p.distance(from) > 4.0 {
                        state.right_press = None; // a drag: it pans
                    }
                }
                if let (Some(from), Some(p)) = (state.panning, pos) {
                    state.panning = Some(p);
                    return Some(canvas::Action::publish(ViewEvent::Pan(p - from)).and_capture());
                }
                if let (Some(handle), Some(p)) = (state.slur_drag, pos) {
                    // The end snaps to the note nearest the pointer.
                    let origins = page_origins(self.pages, self.vertical);
                    return Some(match locate(self.pages, &origins, self.to_desk(p)) {
                        Some(at) => canvas::Action::publish(ViewEvent::SlurDrag { handle, at }).and_capture(),
                        None => canvas::Action::capture(),
                    });
                }
                // A dynamic or lyric pressed and moving: it snaps, live, to
                // the notehead nearest the pointer (a dynamic on its own
                // staff only), where it would land.
                if let (Some(drag), Some(from), Some(p)) = (state.mark_drag.as_mut(), state.press, pos) {
                    if drag.moving || p.distance(from) > CLICK_SLOP {
                        drag.moving = true;
                        let origins = page_origins(self.pages, self.vertical);
                        drag.snap_to(self.pages, &origins, self.to_desk(p));
                        return Some(canvas::Action::request_redraw().and_capture());
                    }
                    return Some(canvas::Action::capture());
                }
                // A press on a text box moving: the box moves (or, by its
                // handle, gets wider).
                if let (Some((id, resize, last, moved)), Some(from), Some(p)) = (state.box_drag, state.press, pos) {
                    if moved || p.distance(from) > CLICK_SLOP {
                        let desk = self.to_desk(p);
                        state.box_drag = Some((id, resize, desk, true));
                        return Some(canvas::Action::publish(ViewEvent::BoxDrag { id, resize, by: desk - last }).and_capture());
                    }
                    return Some(canvas::Action::capture());
                }
                // A press on a notehead moving up or down: its pitch, by the
                // staff steps moved.
                if let (Some((id, step)), Some(from), Some(p)) = (state.pitch_press, state.press, pos) {
                    if state.pitch_drag.is_some() || p.distance(from) > CLICK_SLOP {
                        let steps = ((from.y - p.y) / self.scale() / step).round() as i32;
                        if state.pitch_drag.replace(steps) != Some(steps) {
                            return Some(canvas::Action::publish(ViewEvent::PitchDrag { id, steps }).and_capture());
                        }
                        return Some(canvas::Action::capture());
                    }
                }
                // A press moving far enough draws a rubber band (a hand's
                // tremor while clicking stays a click).
                if let (Some(from), Some(p)) = (state.press, pos) {
                    if state.marquee || p.distance(from) > CLICK_SLOP {
                        state.marquee = true;
                        state.current = Some(p);
                        return Some(canvas::Action::request_redraw().and_capture());
                    }
                }
                // The note-input shadow follows the pointer by itself (not
                // only while something else keeps the window redrawing).
                (hover != state.hover).then(canvas::Action::request_redraw)
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)) => {
                state.panning.take()?;
                let p = state.right_press.take();
                let origins = page_origins(self.pages, self.vertical);
                match p.and_then(|p| context_target(self.pages, &origins, self.to_desk(p)).map(|t| (t, p))) {
                    Some((target, screen)) => Some(canvas::Action::publish(ViewEvent::Context { target, at: locate(self.pages, &origins, self.to_desk(screen)), screen }).and_capture()),
                    None => Some(canvas::Action::capture()),
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle)) => {
                state.panning.take().map(|_| canvas::Action::capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if state.slur_drag.take().is_some() {
                    return Some(canvas::Action::publish(ViewEvent::SlurDragEnd).and_capture());
                }
                let from = state.press.take()?;
                state.pitch_press = None;
                if let Some((_, _, _, true)) = state.box_drag.take() {
                    return Some(canvas::Action::publish(ViewEvent::BoxDragEnd).and_capture());
                }
                // A dynamic or lyric dragged: dropped on the note it snapped to.
                if let Some(drag) = state.mark_drag.take().filter(|d| d.moving) {
                    return Some(match drag.target {
                        Some((at, _)) => canvas::Action::publish(ViewEvent::MarkDrop { id: drag.id, at }).and_capture(),
                        None => canvas::Action::request_redraw().and_capture(),
                    });
                }
                if state.pitch_drag.take().is_some() {
                    return Some(canvas::Action::publish(ViewEvent::PitchDragEnd).and_capture());
                }
                let shift = state.modifiers.shift();
                let origins = page_origins(self.pages, self.vertical);
                if std::mem::take(&mut state.marquee) {
                    let to = state.current.take().unwrap_or(from);
                    // A band no bigger than a notehead was a click that
                    // wandered: a click where it began.
                    let (a, b) = (self.to_desk(from), self.to_desk(to));
                    if (a.x - b.x).abs() > 1.2 || (a.y - b.y).abs() > 1.2 {
                        let ids = ids_in(self.pages, &origins, a, b);
                        return Some(canvas::Action::publish(ViewEvent::Marquee { ids, shift }).and_capture());
                    }
                }
                let desk = self.to_desk(from);
                let hit = hit_test(self.pages, &origins, desk);
                // A second click soon after, on the same spot: a double-click.
                let now = std::time::Instant::now();
                let double = state.last_click.is_some_and(|(t, p)| now.duration_since(t) < DOUBLE_CLICK && p.distance(from) < 5.0);
                state.last_click = if double { None } else { Some((now, from)) };
                if double {
                    return Some(canvas::Action::publish(ViewEvent::DoubleClick { hit }).and_capture());
                }
                let at = locate(self.pages, &origins, desk);
                Some(canvas::Action::publish(ViewEvent::Click { hit, at, shift }).and_capture())
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let p = pos?;
                let (dx, dy) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (x * 40.0, y * 40.0),
                    mouse::ScrollDelta::Pixels { x, y } => (*x, *y),
                };
                // Ctrl+wheel (and a pinch the system sends as one) zooms
                // around the cursor. A touchpad scrolls both ways; a wheel
                // scrolls down the pages, and in Panorama through time
                // unless the strip is taller than the view; Shift+wheel
                // sideways.
                let touchpad = matches!(delta, mouse::ScrollDelta::Pixels { .. });
                let tall = self.pages.first().is_some_and(|pg| pg.height * self.scale() > bounds.height);
                let ev = if state.modifiers.control() {
                    ViewEvent::Zoom { factor: (1.0f32 + dy / 400.0).clamp(0.5, 2.0), around: p }
                } else if state.modifiers.shift() {
                    ViewEvent::Pan(Vector::new(dy + dx, 0.0))
                } else if self.vertical || touchpad || tall {
                    ViewEvent::Pan(Vector::new(dx, dy))
                } else {
                    ViewEvent::Pan(Vector::new(dy + dx, 0.0))
                };
                Some(canvas::Action::publish(ev).and_capture())
            }
            // Two fingers: the gap between them zooms, their middle pans.
            Event::Touch(t) => {
                use iced::touch::Event as T;
                match t {
                    T::FingerPressed { id, position } => {
                        state.fingers.retain(|f| f.0 != *id);
                        state.fingers.push((*id, *position));
                        None
                    }
                    T::FingerLifted { id, .. } | T::FingerLost { id, .. } => {
                        state.fingers.retain(|f| f.0 != *id);
                        None
                    }
                    T::FingerMoved { id, position } => {
                        if state.fingers.len() < 2 {
                            if let Some(f) = state.fingers.iter_mut().find(|f| f.0 == *id) {
                                f.1 = *position;
                            }
                            return None;
                        }
                        let before = (state.fingers[0].1, state.fingers[1].1);
                        if let Some(f) = state.fingers.iter_mut().find(|f| f.0 == *id) {
                            f.1 = *position;
                        }
                        let after = (state.fingers[0].1, state.fingers[1].1);
                        let gap = |(a, b): (Point, Point)| a.distance(b).max(1.0);
                        let mid = |(a, b): (Point, Point)| Point::new((a.x + b.x) / 2.0 - bounds.x, (a.y + b.y) / 2.0 - bounds.y);
                        let (m0, m1) = (mid(before), mid(after));
                        let factor = gap(after) / gap(before);
                        let ev = if (factor - 1.0).abs() > 0.002 { ViewEvent::Zoom { factor: factor.clamp(0.5, 2.0), around: m1 } } else { ViewEvent::Pan(Vector::new(m1.x - m0.x, m1.y - m0.y)) };
                        Some(canvas::Action::publish(ev).and_capture())
                    }
                }
            }
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => {
                state.modifiers = *m;
                None
            }
            _ => None,
        }
    }

    fn draw(&self, state: &Interaction, renderer: &Renderer, theme: &Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        // (Drawn by `ScoreCanvas` in layers; this is the plain-canvas form.)
        let layers = self.layers(state, renderer, theme, bounds, cursor);
        layers.below.into_iter().chain(layers.content).chain(layers.above).collect()
    }

    fn mouse_interaction(&self, state: &Interaction, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        self.interaction(state, bounds, cursor)
    }
}

/// The score canvas's drawing in three layers: the desk below, the pages
/// (cached at `drawn_px`, unpanned) placed by `transform`, and the
/// overlay above (caret, playhead, shadow, rubber band), drawn fresh.
pub struct Layers {
    pub below: Vec<Geometry>,
    pub content: Vec<Geometry>,
    pub transform: iced::Transformation,
    /// Panorama's header (cached at `drawn_px`) and where it goes: at the
    /// canvas's left edge, panned only up and down.
    pub header: Option<(Geometry, iced::Transformation)>,
    pub above: Vec<Geometry>,
}

impl ScoreView<'_> {
    pub fn layers(&self, state: &Interaction, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Layers {
        let px = self.scale();
        let origins = page_origins(self.pages, self.vertical);
        let mut desk = Frame::new(renderer, bounds.size());
        desk.fill_rectangle(Point::ORIGIN, bounds.size(), crate::theme::palette().desk);
        // The whole score at the cache's scale, from the desk's origin (its
        // frame as large as the pages: a frame clips to its size).
        let dpx = if self.drawn_px > 0.0 { self.drawn_px } else { px };
        let extent = self.pages.iter().zip(&origins).fold(Size::new(1.0f32, 1.0f32), |s: Size, (p, o)| Size::new(s.width.max((o.x + p.width) * dpx + 4.0), s.height.max((o.y + p.height) * dpx + 4.0)));
        let geometry = self.cache.draw(renderer, extent, |frame| {
            frame.scale(dpx);
            for (k, (page, origin)) in self.pages.iter().zip(&origins).enumerate() {
                draw_page(frame, page, *origin, self.selected, self.voices, dpx);
                if let (Some(h), true) = (self.highlight, self.active.contains(&k)) {
                    draw_highlight(frame, page, *origin, h);
                }
            }
        });
        let transform = iced::Transformation::translate(self.pan.x, self.pan.y) * iced::Transformation::scale(px / dpx);
        let header = self.header_layer(renderer, px, dpx);
        // The overlay (caret, rubber band) changes often: drawn fresh each frame.
        let mut overlay = Frame::new(renderer, bounds.size());
        overlay.with_save(|f| {
            f.translate(self.pan);
            f.scale(px);
            if let Some(c) = self.caret {
                for (page, origin) in self.pages.iter().zip(&origins).skip(self.active.start).take(self.active.len()) {
                    draw_caret(f, page, *origin, c, px);
                }
            }
            if let Some((q, pages)) = &self.playhead {
                for (page, origin) in self.pages.iter().zip(&origins).skip(pages.start).take(pages.len()) {
                    draw_playhead(f, page, *origin, *q, px);
                }
            }
            if let (Some(g), Some(h)) = (self.ghost, state.hover) {
                if state.press.is_none() && state.panning.is_none() {
                    draw_ghost(f, self.pages, &origins, &self.active, self.to_desk(h), g, self.caret.and_then(|c| c.voice), px);
                }
            }
            // A dynamic or lyric being dragged: drawn on the note it would
            // land on (still where it was until it snaps to one).
            if let Some(MarkDrag { id, moving: true, target, .. }) = state.mark_drag {
                let by = target.map_or(Vector::new(0.0, 0.0), |t| t.1);
                let ghost = Color { a: 0.6, ..SELECTED };
                let family = self.pages.first().and_then(|pg| corinzia_layout::display::text_family(&pg.text_font));
                for (page, origin) in self.pages.iter().zip(&origins) {
                    for item in page.items.iter().filter(|i| i.id() == id) {
                        f.with_save(|g| {
                            g.translate(*origin + by);
                            match item {
                                Item::Glyph { glyph, at, scale, .. } => {
                                    if let Some(path) = glyph_path(*glyph) {
                                        g.translate(Vector::new(at.x, at.y));
                                        g.scale(*scale);
                                        g.fill(&path, ghost);
                                    }
                                }
                                Item::Text { text, at, size, italic, bold, anchor, angle, .. } => draw_text(g, text, *at, *size, *italic, *bold, *anchor, *angle, family, ghost),
                                _ => {}
                            }
                        });
                    }
                }
            }
            // Text boxes: a faint outline (on screen only), the selected one
            // in the selection's colour with its handle.
            for (id, r) in &self.boxes {
                let sel = self.box_selected == Some(*id);
                let c = if sel { SELECTED } else { Color::from_rgba(0.5, 0.5, 0.6, 0.35) };
                let r = r.expand(0.3);
                f.stroke(&Path::rectangle(r.position(), r.size()), Stroke::default().with_width(if sel { 1.5 } else { 1.0 }).with_color(c));
                if sel {
                    let h = (0.35f32).max(4.0 / px);
                    let at = Point::new(r.x + r.width, r.y + r.height / 2.0);
                    let square = Path::rectangle(Point::new(at.x - h, at.y - h), Size::new(2.0 * h, 2.0 * h));
                    f.fill(&square, Color::WHITE);
                    f.stroke(&square, Stroke::default().with_width(1.5).with_color(SELECTED));
                }
            }
            if let Some(id) = self.slur {
                let r = (0.35f32).max(4.0 / px);
                for (_, at) in slur_handles(self.pages, &origins, id) {
                    let square = Path::rectangle(Point::new(at.x - r, at.y - r), Size::new(2.0 * r, 2.0 * r));
                    f.fill(&square, Color::WHITE);
                    f.stroke(&square, Stroke::default().with_width(1.5).with_color(SELECTED));
                }
            }
        });
        if let (true, Some(a), Some(b)) = (state.marquee, state.press, state.current) {
            let r = Rectangle::new(Point::new(a.x.min(b.x), a.y.min(b.y)), Size::new((a.x - b.x).abs(), (a.y - b.y).abs()));
            overlay.fill_rectangle(r.position(), r.size(), Color { a: 0.12, ..SELECTED });
            overlay.stroke(&Path::rectangle(r.position(), r.size()), Stroke::default().with_width(1.0).with_color(SELECTED));
        }
        Layers { below: vec![desk.into_geometry()], content: vec![geometry], transform, header, above: vec![overlay.into_geometry()] }
    }

    /// Panorama's header, once the system's start has scrolled off the
    /// left edge: the one in force there, on a band of half-clear paper.
    /// Drawn again only when another header comes into force or the scale
    /// changes, so panning costs a lookup.
    fn header_layer(&self, renderer: &Renderer, px: f32, dpx: f32) -> Option<(Geometry, iced::Transformation)> {
        let (cache, drawn, generation) = self.header?;
        let page = self.pages.first().filter(|_| self.pages.len() == 1 && !self.vertical)?;
        let left = -self.pan.x / px; // desk x at the canvas's left edge
        let start = page.staves.first()?.left;
        if page.headers.is_empty() || left <= start {
            return None;
        }
        let k = page.headers.partition_point(|h| h.x <= left + h.width).max(1) - 1;
        let h = &page.headers[k];
        let key = {
            use std::hash::{Hash, Hasher};
            let mut s = std::collections::hash_map::DefaultHasher::new();
            (generation, k, dpx.to_bits()).hash(&mut s);
            s.finish()
        };
        if drawn.get() != key {
            drawn.set(key);
            cache.clear();
        }
        let size = Size::new(h.width * dpx + 8.0, page.height * dpx + 4.0);
        let family = corinzia_layout::display::text_family(&page.text_font);
        let geometry = cache.draw(renderer, size, |f| {
            f.scale(dpx);
            f.fill_rectangle(Point::ORIGIN, Size::new(h.width, page.height), Color::from_rgba(1.0, 1.0, 1.0, 0.86));
            let edge = Color::from_rgba(0.0, 0.0, 0.0, 0.18);
            f.stroke(&Path::line(Point::new(h.width, 0.0), Point::new(h.width, page.height)), Stroke::default().with_width(1.0).with_color(edge));
            let ink = Color { a: 0.72, ..INK };
            for item in &h.items {
                match item {
                    Item::Glyph { glyph, at, scale, .. } => {
                        if let Some(p) = glyph_path(*glyph) {
                            f.with_save(|g| {
                                g.translate(Vector::new(at.x, at.y));
                                g.scale(*scale);
                                g.fill(&p, ink);
                            });
                        }
                    }
                    Item::Line { from, to, width, .. } => {
                        f.stroke(&Path::line(Point::new(from.x, from.y), Point::new(to.x, to.y)), Stroke::default().with_width(*width * dpx).with_color(ink));
                    }
                    Item::Text { text, at, size, italic, bold, anchor, angle, .. } => draw_text(f, text, *at, *size, *italic, *bold, *anchor, *angle, family, ink),
                    _ => {}
                }
            }
        });
        Some((geometry, iced::Transformation::translate(0.0, self.pan.y) * iced::Transformation::scale(px / dpx)))
    }

    fn interaction(&self, state: &Interaction, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.pitch_drag.is_some() {
            return mouse::Interaction::ResizingVertically;
        }
        if state.panning.is_some() || state.slur_drag.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.position_in(bounds).and_then(|p| self.slur_target(self.to_desk(p))).is_some() {
            mouse::Interaction::Grab
        } else if state.marquee {
            mouse::Interaction::Crosshair
        } else {
            mouse::Interaction::default()
        }
    }
}

/// Where the note-input shadow stands for the pointer at `desk`: the
/// notehead's origin, its staff's top line, the step below it, and the
/// staff line width.
pub fn ghost_spot(pages: &[DisplayList], origins: &[Vector], active: &std::ops::Range<usize>, desk: Point, g: Ghost) -> Option<(Point, f32, i32, f32)> {
    let (sp, st) = locate_staff(pages, origins, desk)?;
    if !active.contains(&sp.page) || !(-12..=20).contains(&sp.step_below_top) {
        return None;
    }
    let (page, o) = (&pages[sp.page], origins[sp.page]);
    let k = (sp.quarter / g.grid + 0.35).floor().max(0.0);
    let x = column_x(page, st.system, k * g.grid)?;
    let top = o.y + st.top;
    Some((Point::new(o.x + x, top + sp.step_below_top as f32 * 0.5 * st.space), top, sp.step_below_top, st.line_width))
}

/// The note-input shadow: where a click at `desk` would write the note
/// (the same grid snap as note input), with ledger lines and dots.
#[allow(clippy::too_many_arguments)]
fn draw_ghost(f: &mut Frame, pages: &[DisplayList], origins: &[Vector], active: &std::ops::Range<usize>, desk: Point, g: Ghost, voice: Option<u8>, px: f32) {
    let Some((Point { x, y }, top, step, line_width)) = ghost_spot(pages, origins, active, desk, g) else { return };
    let color = Color { a: 0.45, ..voice.map_or(CARET, voice_colour) };
    let r = Item::Glyph { glyph: g.glyph, at: corinzia_layout::display::Point { x: 0.0, y: 0.0 }, scale: 1.0, id: 0 }.bounds(MusicFont::bravura());
    let w = r[2] - r[0];
    // Ledger lines above and below the staff.
    let ledger = |f: &mut Frame, s: i32| {
        let y = top + s as f32 * 0.5;
        f.stroke(&Path::line(Point::new(x - 0.4, y), Point::new(x + w + 0.4, y)), Stroke::default().with_width(line_width * 1.6 * px).with_color(color));
    };
    for s in (step..=-2).filter(|s| s % 2 == 0) {
        ledger(f, s);
    }
    for s in (10..=step).filter(|s| s % 2 == 0) {
        ledger(f, s);
    }
    if let Some(p) = glyph_path(g.glyph) {
        f.with_save(|h| {
            h.translate(Vector::new(x, y));
            h.fill(&p, color);
        });
    }
    // Dots sit in a space.
    let dot_y = if step % 2 == 0 { y - 0.5 } else { y };
    for d in 0..g.dots {
        f.fill(&Path::circle(Point::new(x + w + 0.45 + d as f32 * 0.55, dot_y), 0.2), color);
    }
}

/// A line through the whole system at the playback position.
fn draw_playhead(frame: &mut Frame, page: &DisplayList, origin: Vector, quarter: f64, px: f32) {
    let systems: std::collections::BTreeSet<u32> = page.staves.iter().map(|s| s.system).collect();
    for sys in systems {
        let cols: Vec<_> = page.columns.iter().filter(|c| c.system == sys).collect();
        let (Some(first), Some(last)) = (cols.first(), cols.last()) else { continue };
        if quarter < first.quarter || quarter >= last.quarter {
            continue;
        }
        let Some(x) = column_x(page, sys, quarter) else { continue };
        let staves: Vec<_> = page.staves.iter().filter(|s| s.system == sys).collect();
        let (top, bottom) = (staves.first().map(|s| s.top).unwrap_or(0.0), staves.last().map(|s| s.top).unwrap_or(0.0));
        let line = Path::line(Point::new(origin.x + x - 0.6, origin.y + top - 2.0), Point::new(origin.x + x - 0.6, origin.y + bottom + 6.0));
        frame.stroke(&line, Stroke::default().with_width(0.3 * px).with_color(PLAYHEAD));
        return;
    }
}

/// Translucent band over the staves of a passage, per system.
fn draw_highlight(frame: &mut Frame, page: &DisplayList, origin: Vector, h: Highlight) {
    let systems: std::collections::BTreeSet<u32> = page.staves.iter().map(|s| s.system).collect();
    for sys in systems {
        let staves: Vec<_> = page.staves.iter().filter(|s| s.system == sys && s.part >= h.part_from && s.part <= h.part_to).collect();
        let (Some(top), Some(bottom)) = (staves.first(), staves.last()) else { continue };
        let cols: Vec<_> = page.columns.iter().filter(|c| c.system == sys).collect();
        let (Some(c0), Some(c1)) = (cols.first(), cols.last()) else { continue };
        if h.end <= c0.quarter || h.start >= c1.quarter {
            continue;
        }
        let x0 = column_x(page, sys, h.start.max(c0.quarter)).unwrap_or(c0.x) - 0.8;
        // A range ending at a bar's end stops at its barline (not at the
        // next bar's first note, past a time or key signature).
        let barline = page.barlines.iter().find(|b| b.system == sys && (b.quarter - h.end).abs() < 1e-9).map(|b| b.x);
        let x1 = match barline {
            Some(x) => x,
            None if h.end >= c1.quarter => top.right,
            None => column_x(page, sys, h.end).unwrap_or(c1.x) - 0.8,
        };
        let (y0, y1) = (top.top - 1.5, bottom.top + 5.5);
        frame.fill_rectangle(Point::new(origin.x + x0, origin.y + y0), Size::new(x1 - x0, y1 - y0), Color { a: 0.13, ..SELECTED });
    }
}

/// Where the caret stands on a page: x and the top line of its staff.
fn caret_spot(page: &DisplayList, c: Caret) -> Option<(f32, f32)> {
    for st in page.staves.iter().filter(|s| s.part == c.part) {
        let cols: Vec<_> = page.columns.iter().filter(|k| k.system == st.system).collect();
        let (Some(first), Some(last)) = (cols.first(), cols.last()) else { continue };
        // The end of a system belongs to the next one, except at the very end.
        let is_last_system = page.columns.iter().all(|k| k.quarter <= last.quarter + 1e-9);
        if c.quarter < first.quarter - 1e-9 || c.quarter > last.quarter + 1e-9 || (c.quarter >= last.quarter - 1e-9 && !is_last_system && c.quarter > first.quarter) {
            continue;
        }
        let Some(x) = column_x(page, st.system, c.quarter) else { continue };
        return Some((x, st.top));
    }
    None
}

fn draw_caret(frame: &mut Frame, page: &DisplayList, origin: Vector, c: Caret, px: f32) {
    if let Some((x, top)) = caret_spot(page, c) {
        let x = origin.x + x - 0.6;
        let colour = c.voice.map_or(CARET, voice_colour);
        let line = Path::line(Point::new(x, origin.y + top - 1.5), Point::new(x, origin.y + top + 5.5));
        frame.stroke(&line, Stroke::default().with_width(0.28 * px).with_color(colour));
        let tick = |y: f32| Path::line(Point::new(x - 0.5, y), Point::new(x + 0.5, y));
        frame.stroke(&tick(origin.y + top - 1.5), Stroke::default().with_width(0.2 * px).with_color(colour));
        frame.stroke(&tick(origin.y + top + 5.5), Stroke::default().with_width(0.2 * px).with_color(colour));
        if c.chord {
            // A + above the caret's top: letters stack into the chord here.
            let (cx, cy, r) = (x + 1.1, origin.y + top - 2.4, 0.6);
            let plus = Path::new(|b| {
                b.move_to(Point::new(cx - r, cy));
                b.line_to(Point::new(cx + r, cy));
                b.move_to(Point::new(cx, cy - r));
                b.line_to(Point::new(cx, cy + r));
            });
            frame.stroke(&plus, Stroke::default().with_width(0.25 * px).with_color(colour));
        }
    }
}

/// Where a popover points, in desk coordinates: under item `id` if it is
/// on the page, else under the staff at `at` (on the `active` pages).
pub fn anchor(pages: &[DisplayList], origins: &[Vector], active: &std::ops::Range<usize>, id: Option<u64>, at: Option<Caret>) -> Option<Point> {
    let font = MusicFont::bravura();
    if let Some(id) = id.filter(|i| *i != 0) {
        for (p, o) in pages.iter().zip(origins) {
            if let Some(item) = p.items.iter().find(|i| i.id() == id) {
                let r = item.bounds(font);
                return Some(Point::new(o.x + (r[0] + r[2]) / 2.0, o.y + r[3]));
            }
        }
    }
    let c = at?;
    pages.iter().zip(origins).skip(active.start).take(active.len()).find_map(|(p, o)| caret_spot(p, c).map(|(x, top)| Point::new(o.x + x, o.y + top + 5.0)))
}

/// `px`: pixels per staff space. iced transforms a path's points but not its
/// stroke width, so stroke widths are given in pixels.
fn draw_page(frame: &mut Frame, page: &DisplayList, origin: Vector, selected: &std::collections::HashSet<u64>, voices: Option<&HashMap<u64, u8>>, px: f32) {
    frame.with_save(|f| {
        f.translate(origin);
        // Paper with a soft edge.
        f.fill_rectangle(Point::new(0.5, 0.6), Size::new(page.width, page.height), Color::from_rgba(0.0, 0.0, 0.0, 0.35));
        f.fill_rectangle(Point::ORIGIN, Size::new(page.width, page.height), Color::WHITE);
        // Pictures under the music (an image handle kept per picture, so
        // it is uploaded once).
        for pic in &page.pictures {
            let r = pic.rect;
            let bounds = Rectangle { x: r[0], y: r[1], width: r[2] - r[0], height: r[3] - r[1] };
            f.draw_image(bounds, iced::advanced::image::Image::new(picture_handle(pic)));
        }
        for st in &page.staves {
            let lines = Path::new(|b| {
                for y in st.line_ys() {
                    b.move_to(Point::new(st.left, y));
                    b.line_to(Point::new(st.right, y));
                }
            });
            f.stroke(&lines, Stroke::default().with_width(st.line_width * px).with_color(INK));
        }
        // The page's text family (shipped with Corinzia), else the system serif.
        let family = corinzia_layout::display::text_family(&page.text_font);
        for item in &page.items {
            let id = item.id();
            let color = if id != 0 && selected.contains(&id) {
                SELECTED
            } else {
                voices.and_then(|v| v.get(&id)).map_or(INK, |&v| voice_colour(v))
            };
            match item {
                Item::Glyph { glyph, at, scale, .. } => {
                    if let Some(p) = glyph_path(*glyph) {
                        f.with_save(|g| {
                            g.translate(Vector::new(at.x, at.y));
                            if (*scale - 1.0).abs() > 1e-6 {
                                g.scale(*scale);
                            }
                            g.fill(&p, color);
                        });
                    }
                }
                Item::Line { from, to, width, .. } => {
                    let p = Path::line(Point::new(from.x, from.y), Point::new(to.x, to.y));
                    f.stroke(&p, Stroke::default().with_width(*width * px).with_color(color));
                }
                Item::Quad { p, .. } => {
                    let path = Path::new(|b| {
                        b.move_to(Point::new(p[0].x, p[0].y));
                        for c in &p[1..] {
                            b.line_to(Point::new(c.x, c.y));
                        }
                        b.close();
                    });
                    f.fill(&path, color);
                }
                Item::Crescent { from, c1, c2, to, d1, d2, .. } => {
                    let q = |v: &corinzia_layout::display::Point| Point::new(v.x, v.y);
                    let path = Path::new(|b| {
                        b.move_to(q(from));
                        b.bezier_curve_to(q(c1), q(c2), q(to));
                        b.bezier_curve_to(q(d2), q(d1), q(from));
                        b.close();
                    });
                    f.fill(&path, color);
                }
                // (Lyrics, texts and dynamics in words: in the selection's colour too.)
                Item::Text { text, at, size, italic, bold, anchor, angle, .. } => draw_text(f, text, *at, *size, *italic, *bold, *anchor, *angle, family, color),
            }
        }
        // Signs of what is hidden (on screen only): faint, unless selected.
        for item in &page.signposts {
            if let Item::Glyph { glyph, at, scale, id } = item {
                let color = if *id != 0 && selected.contains(id) { SELECTED } else { HIDDEN };
                if let Some(p) = glyph_path(*glyph) {
                    f.with_save(|g| {
                        g.translate(Vector::new(at.x, at.y));
                        g.scale(*scale);
                        g.fill(&p, color);
                    });
                }
            }
        }
    });
}

/// Text as vector paths (shaped by cosmic-text), drawn at 10× and scaled down
/// so small sizes keep their outlines.
#[allow(clippy::too_many_arguments)]
fn draw_text(f: &mut Frame, content: &str, at: corinzia_layout::display::Point, size: f32, italic: bool, bold: bool, anchor: u8, angle: f32, family: Option<&corinzia_layout::display::TextFamily>, color: Color) {
    const K: f32 = 10.0;
    // Only the styles the family has: asking for a bold or italic face it
    // lacks would draw in another font altogether (and wider or narrower
    // than the engraver measured).
    let (italic, bold) = match family {
        Some(fam) => {
            let (_, real_italic, real_bold) = fam.face(italic, bold);
            (real_italic, real_bold)
        }
        None => (italic, bold),
    };
    let font = iced::Font {
        family: family.map_or(iced::font::Family::Serif, |f| iced::font::Family::Name(f.name)),
        weight: if bold { iced::font::Weight::Bold } else { iced::font::Weight::Normal },
        style: if italic { iced::font::Style::Italic } else { iced::font::Style::Normal },
        ..iced::Font::DEFAULT
    };
    let text = Text {
        content: content.to_string(),
        position: Point::ORIGIN,
        size: iced::Pixels(size * K),
        font,
        align_x: match anchor {
            1 => iced::alignment::Horizontal::Center.into(),
            2 => iced::alignment::Horizontal::Right.into(),
            _ => iced::alignment::Horizontal::Left.into(),
        },
        align_y: iced::alignment::Vertical::Bottom,
        color,
        ..Text::default()
    };
    f.with_save(|g| {
        // Baseline: the bottom of the line box (1.3 em high) sits ~0.4 em
        // below it: the descent and half the leading. (At 0.25 text stood
        // too high: letters touched the top of rehearsal-mark boxes.)
        // Turned about the baseline point.
        g.translate(Vector::new(at.x, at.y));
        if angle != 0.0 {
            g.rotate(angle);
        }
        g.translate(Vector::new(0.0, size * 0.4));
        g.scale(1.0 / K);
        text.draw_with(|path, color| g.fill(&path, color));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use corinzia_layout::font::MusicFont;

    /// A notehead is one in every music font: a score set in Emmentaler
    /// (its glyphs flagged) still drags to repitch.
    #[test]
    fn noteheads_are_found_in_every_music_font() {
        let black = corinzia_layout::font::Glyph::NoteheadBlack.codepoint();
        for f in [MusicFont::Bravura, MusicFont::Emmentaler] {
            assert!(is_notehead_glyph(black | f.flag()), "{f:?}");
        }
        assert!(!is_notehead_glyph(corinzia_layout::font::Glyph::Flag8thUp.codepoint() | MusicFont::Emmentaler.flag()));
    }
}
