//! The engraver's output: a flat, renderer-agnostic display list in staff
//! spaces (x right, y down; the top line of the first staff is y = 0). Any
//! renderer (the app's iced canvas, PDF, tiny-skia for tests) draws it,
//! and `id`s map every mark back to the model for hit testing.

use crate::font::Glyph;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}
pub fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A SMuFL glyph with its origin at `at` (SMuFL origin); `scale` 1 = full size
    /// (clef changes are drawn smaller).
    Glyph { glyph: u32, at: Point, scale: f32, id: u64 },
    /// Text: baseline at `at`, `size` = em in staff spaces; anchor 0 start, 1 middle, 2 end;
    /// turned by `angle` (radians, clockwise as y runs down) about `at`.
    Text { text: String, at: Point, size: f32, italic: bool, bold: bool, anchor: u8, id: u64, angle: f32 },
    /// A straight stroke (staff lines, stems, ledger lines, barlines).
    Line { from: Point, to: Point, width: f32, id: u64 },
    /// A filled quadrilateral (beams).
    Quad { p: [Point; 4], id: u64 },
    /// A filled crescent between two cubic Béziers sharing end points (ties, slurs):
    /// the outer curve via `c1`/`c2`, the inner one via `d1`/`d2`.
    Crescent { from: Point, c1: Point, c2: Point, to: Point, d1: Point, d2: Point, id: u64 },
}

impl Item {
    pub fn glyph(g: Glyph, x: f32, y: f32, id: u64) -> Item {
        Item::Glyph { glyph: g.codepoint(), at: pt(x, y), scale: 1.0, id }
    }
    pub fn glyph_scaled(g: Glyph, x: f32, y: f32, scale: f32, id: u64) -> Item {
        Item::Glyph { glyph: g.codepoint(), at: pt(x, y), scale, id }
    }
    pub fn line(x0: f32, y0: f32, x1: f32, y1: f32, width: f32, id: u64) -> Item {
        Item::Line { from: pt(x0, y0), to: pt(x1, y1), width, id }
    }
    pub fn id(&self) -> u64 {
        match self {
            Item::Glyph { id, .. } | Item::Text { id, .. } | Item::Line { id, .. } | Item::Quad { id, .. } | Item::Crescent { id, .. } => *id,
        }
    }
}

/// Geometry besides the marks: staves (drawn by every renderer from this,
/// and used for the caret and mouse entry) and the time -> x map (playhead).
#[derive(Clone, Debug, Default)]
pub struct StaffGeom {
    pub part: usize,
    pub top: f32, // y of the top line; five lines one space apart
    pub left: f32,
    pub right: f32,
    pub line_width: f32,
    pub system: u32, // index of the system on its page
    /// One line (an audio track's staff, on the middle line) rather than five.
    pub single: bool,
    /// The distance between its lines (1, less for a small staff).
    pub space: f32,
}

impl StaffGeom {
    /// The heights of the staff's lines.
    pub fn line_ys(&self) -> impl Iterator<Item = f32> + '_ {
        let ys: &[f32] = if self.single { &[2.0] } else { &[0.0, 1.0, 2.0, 3.0, 4.0] };
        ys.iter().map(|k| self.top + k * self.space)
    }
    /// The staff's height (four spaces).
    pub fn height(&self) -> f32 {
        4.0 * self.space
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub quarter: f64, // written position in quarters from the movement start
    pub x: f32,
    pub system: u32,
}

#[derive(Clone, Debug, Default)]
pub struct DisplayList {
    pub width: f32,
    pub height: f32,
    /// Points per staff space when printed (0: as wide as A4).
    pub space_pt: f32,
    pub items: Vec<Item>,
    pub staves: Vec<StaffGeom>,
    pub columns: Vec<Column>,
    /// Each bar's closing barline: where its bar ends (quarters) and its x.
    pub barlines: Vec<Column>,
    /// Marks shown on screen only, never printed: where a hidden time
    /// signature stands (to find it again).
    pub signposts: Vec<Item>,
    /// Pictures (frames), drawn under the marks.
    pub pictures: Vec<Picture>,
    /// The text family its text is in (a name from `TEXT_FAMILIES`; empty
    /// or unknown: the system serif).
    pub text_font: String,
    /// Panorama only: what is in force from each change on, for the view
    /// to keep at its left edge once the system's start has scrolled away.
    pub headers: Vec<Header>,
}

/// The names, clefs, keys and time in force from `x` on (where they take
/// effect, the barline opening the bar), set as at a line's start with the
/// staff lines under them, from x 0 to `width`.
#[derive(Clone, Debug, Default)]
pub struct Header {
    pub x: f32,
    pub width: f32,
    pub items: Vec<Item>,
}

impl Header {
    pub fn translated(self, dx: f32, dy: f32) -> Header {
        Header { x: self.x + dx, width: self.width, items: self.items.into_iter().map(|i| i.translated(0.0, dy)).collect() }
    }
}

/// A picture on the page: its pixels (8-bit RGBA, straight alpha) and the
/// box it fills (x0, y0, x1, y1 in staff spaces).
#[derive(Clone, Debug)]
pub struct Picture {
    pub rect: [f32; 4],
    pub width: u32,
    pub height: u32,
    pub rgba: std::sync::Arc<Vec<u8>>,
    pub id: u64,
}

impl Picture {
    pub fn translated(mut self, dx: f32, dy: f32) -> Picture {
        self.rect = [self.rect[0] + dx, self.rect[1] + dy, self.rect[2] + dx, self.rect[3] + dy];
        self
    }
}

/// A PNG or JPEG file's pixels: (width, height, RGBA), decoded once per
/// file's bytes. `None` if it cannot be read.
pub fn decode_picture(data: &std::sync::Arc<Vec<u8>>) -> Option<(u32, u32, std::sync::Arc<Vec<u8>>)> {
    type Cache = std::collections::HashMap<usize, (std::sync::Weak<Vec<u8>>, Option<(u32, u32, std::sync::Arc<Vec<u8>>)>)>;
    static CACHE: std::sync::OnceLock<std::sync::Mutex<Cache>> = std::sync::OnceLock::new();
    let key = std::sync::Arc::as_ptr(data) as usize;
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap();
    if let Some((w, hit)) = cache.get(&key) {
        if w.upgrade().is_some_and(|d| std::sync::Arc::ptr_eq(&d, data)) {
            return hit.clone();
        }
    }
    let img = image::load_from_memory(data).ok().map(|i| {
        let rgba = i.to_rgba8();
        (rgba.width(), rgba.height(), std::sync::Arc::new(rgba.into_raw()))
    });
    cache.retain(|_, (w, _)| w.strong_count() > 0);
    cache.insert(key, (std::sync::Arc::downgrade(data), img.clone()));
    img
}

static TEXT_FONT: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
static TEXT_FONT_BOLD: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();

/// The text fonts the renderer draws with (.ttf/.otf; the bold cut is
/// optional). With them, text widths are measured exactly instead of
/// estimated. Set once, at startup.
pub fn set_text_font(regular: Vec<u8>, bold: Option<Vec<u8>>) -> bool {
    let ok = ttf_parser::Face::parse(&regular, 0).is_ok() && TEXT_FONT.set(regular).is_ok();
    if let Some(b) = bold.filter(|b| ttf_parser::Face::parse(b, 0).is_ok()) {
        let _ = TEXT_FONT_BOLD.set(b);
    }
    ok
}

/// The text fonts set with `set_text_font` (regular, bold).
pub fn text_fonts() -> (Option<&'static [u8]>, Option<&'static [u8]>) {
    (TEXT_FONT.get().map(Vec::as_slice), TEXT_FONT_BOLD.get().map(Vec::as_slice))
}

/// A text font family shipped with Corinzia: its faces (a missing style is
/// drawn from the regular face, slanted or heavier).
#[derive(Debug)]
pub struct TextFamily {
    /// Its name, as the font files give it (screen renderers find it by
    /// this).
    pub name: &'static str,
    pub regular: &'static [u8],
    pub italic: Option<&'static [u8]>,
    pub bold: Option<&'static [u8]>,
    pub bold_italic: Option<&'static [u8]>,
}

impl TextFamily {
    /// The face for a style: its data, and whether that face is really
    /// italic and really bold (else the renderer slants or thickens it).
    pub fn face(&self, italic: bool, bold: bool) -> (&'static [u8], bool, bool) {
        match (italic, bold) {
            (true, true) => match (self.bold_italic, self.bold, self.italic) {
                (Some(f), ..) => (f, true, true),
                (None, Some(f), _) => (f, false, true),
                (None, None, Some(f)) => (f, true, false),
                _ => (self.regular, false, false),
            },
            (true, false) => self.italic.map_or((self.regular, false, false), |f| (f, true, false)),
            (false, true) => self.bold.map_or((self.regular, false, false), |f| (f, false, true)),
            (false, false) => (self.regular, false, false),
        }
    }
    /// Every face, for a renderer to load.
    pub fn faces(&self) -> impl Iterator<Item = &'static [u8]> {
        std::iter::once(self.regular).chain(self.italic).chain(self.bold).chain(self.bold_italic)
    }
}

macro_rules! font_file {
    ($p:literal) => {
        include_bytes!(concat!("../../../assets/fonts/text/", $p)) as &'static [u8]
    };
}

/// The text fonts shipped (assets/fonts/text), Edwin first: the default.
pub static TEXT_FAMILIES: [TextFamily; 12] = [
    TextFamily { name: "Edwin", regular: font_file!("edwin/edwin-roman.otf"), italic: Some(font_file!("edwin/edwin-italic.otf")), bold: Some(font_file!("edwin/edwin-bold.otf")), bold_italic: Some(font_file!("edwin/edwin-bold-italic.otf")) },
    TextFamily { name: "Academico", regular: font_file!("academico/academico.otf"), italic: None, bold: Some(font_file!("academico/academico-bold.otf")), bold_italic: None },
    TextFamily { name: "Finale Maestro Text", regular: font_file!("finale/finalemaestrotext-regular.otf"), italic: Some(font_file!("finale/finalemaestrotext-italic.otf")), bold: Some(font_file!("finale/finalemaestrotext-bold.otf")), bold_italic: Some(font_file!("finale/finalemaestrotext-bolditalic.otf")) },
    TextFamily { name: "Petaluma Script", regular: font_file!("petalumascript/petalumascript.otf"), italic: None, bold: None, bold_italic: None },
    TextFamily { name: "MuseJazz Text", regular: font_file!("musejazztext/musejazztext.otf"), italic: None, bold: None, bold_italic: None },
    TextFamily { name: "Finale Broadway Text", regular: font_file!("finale/finalebroadwaytext.otf"), italic: None, bold: None, bold_italic: None },
    TextFamily { name: "Finale Jazz Text", regular: font_file!("finale/finalejazztext.otf"), italic: None, bold: None, bold_italic: None },
    TextFamily { name: "Finale Ash Text", regular: font_file!("finale/finaleashtext.otf"), italic: None, bold: None, bold_italic: None },
    TextFamily { name: "FreeSerif", regular: font_file!("freefont/FreeSerif.ttf"), italic: Some(font_file!("freefont/FreeSerifItalic.ttf")), bold: Some(font_file!("freefont/FreeSerifBold.ttf")), bold_italic: Some(font_file!("freefont/FreeSerifBoldItalic.ttf")) },
    TextFamily { name: "FreeSans", regular: font_file!("freefont/FreeSans.ttf"), italic: None, bold: None, bold_italic: None },
    // For Roman numeral analysis (figures as superscripts and the like).
    TextFamily { name: "Campania", regular: font_file!("campania/Campania.otf"), italic: None, bold: None, bold_italic: None },
    // (A placeholder name: the system's serif, or the font set with
    // `set_text_font`.)
    TextFamily { name: SYSTEM_SERIF, regular: &[], italic: None, bold: None, bold_italic: None },
];

/// The text family name meaning the system's serif font (as before text
/// fonts could be chosen).
pub const SYSTEM_SERIF: &str = "System serif";

/// A shipped text family by name (none for the system serif, or a name
/// not known).
pub fn text_family(name: &str) -> Option<&'static TextFamily> {
    TEXT_FAMILIES.iter().find(|f| f.name.eq_ignore_ascii_case(name.trim()) && !f.regular.is_empty())
}

thread_local! {
    /// The text family being engraved with (measured with it).
    static CURRENT_TEXT: std::cell::Cell<&'static str> = const { std::cell::Cell::new("Edwin") };
}

/// Engraving from here on (on this thread) measures text in this family.
pub fn set_engraving_text_font(name: &str) {
    let f = TEXT_FAMILIES.iter().find(|f| f.name.eq_ignore_ascii_case(name.trim())).map_or("Edwin", |f| f.name);
    CURRENT_TEXT.with(|c| c.set(f));
}

/// The text family being engraved with.
pub fn engraving_text_font() -> &'static str {
    CURRENT_TEXT.with(|c| c.get())
}

/// A measured text: its string, size (bits), bold, and family.
type TextKey = (String, u32, bool, &'static str);

/// A font's parsed tables, parsed once per thread (parsing a face reads
/// all its tables: too slow to repeat for every measurement).
pub fn parsed_face(data: &'static [u8]) -> Option<ttf_parser::Face<'static>> {
    thread_local! {
        static FACES: std::cell::RefCell<std::collections::HashMap<(usize, usize), Option<ttf_parser::Face<'static>>>> = Default::default();
    }
    let key = (data.as_ptr() as usize, data.len());
    if let Some(f) = FACES.with(|c| c.borrow().get(&key).cloned()) {
        return f;
    }
    let f = ttf_parser::Face::parse(data, 0).ok();
    FACES.with(|c| c.borrow_mut().insert(key, f.clone()));
    f
}

/// How far `text`'s ink reaches above and below its baseline (staff
/// spaces), from its glyphs' outlines in the text family being engraved
/// with, as LilyPond measures a text stencil (digits have no descent);
/// estimated where the font can't be read.
pub fn text_ink(text: &str, size: f32, bold: bool) -> (f32, f32) {
    thread_local! {
        static INK: std::cell::RefCell<std::collections::HashMap<TextKey, (f32, f32)>> = Default::default();
    }
    let key = (text.to_string(), size.to_bits(), bold, engraving_text_font());
    if let Some(v) = INK.with(|c| c.borrow().get(&key).copied()) {
        return v;
    }
    let v = text_ink_uncached(text, size, bold);
    INK.with(|c| c.borrow_mut().insert(key, v));
    v
}

fn text_ink_uncached(text: &str, size: f32, bold: bool) -> (f32, f32) {
    let estimate = (0.72 * size, 0.22 * size);
    let bold_face = if bold { TEXT_FONT_BOLD.get() } else { None };
    let data = text_family(engraving_text_font()).map(|fam| fam.face(false, bold).0).or(bold_face.or(TEXT_FONT.get()).map(|b| &b[..]));
    let Some(face) = data.and_then(parsed_face) else { return estimate };
    let k = size / face.units_per_em() as f32;
    let (mut up, mut down, mut any) = (f32::MIN, f32::MIN, false);
    for c in text.chars() {
        if let Some(b) = face.glyph_index(c).and_then(|g| face.glyph_bounding_box(g)) {
            up = up.max(b.y_max as f32 * k);
            down = down.max(-(b.y_min as f32) * k);
            any = true;
        }
    }
    if any { (up, down) } else { estimate }
}

/// Each glyph's ink box of `text` set from x 0 on its baseline (staff
/// spaces, y up: x0, x1, bottom, top), as LilyPond's skylines of a text
/// stencil follow its glyphs rather than one box; None where the font
/// can't be read. Spread to `text_width` where bold is faked wider.
pub fn text_glyph_boxes(text: &str, size: f32, italic: bool, bold: bool) -> Option<Vec<[f32; 4]>> {
    let bold_face = if bold { TEXT_FONT_BOLD.get() } else { None };
    let data = text_family(engraving_text_font()).map(|fam| fam.face(italic, bold).0).or(bold_face.or(TEXT_FONT.get()).map(|b| &b[..]))?;
    let face = parsed_face(data)?;
    let k = size / face.units_per_em() as f32;
    let mut x = 0.0;
    let mut out = Vec::new();
    for c in text.chars() {
        let g = face.glyph_index(c);
        if let Some(b) = g.and_then(|g| face.glyph_bounding_box(g)) {
            out.push([x + b.x_min as f32 * k, x + b.x_max as f32 * k, b.y_min as f32 * k, b.y_max as f32 * k]);
        }
        x += g.and_then(|g| face.glyph_hor_advance(g)).unwrap_or(face.units_per_em() / 2) as f32 * k;
    }
    let w = text_width(text, size, bold);
    if x > 0.0 && (w - x).abs() > 1e-4 {
        let f = w / x;
        for b in &mut out {
            b[0] *= f;
            b[1] *= f;
        }
    }
    Some(out)
}

/// One character's outline as straight segments (staff spaces, y down,
/// its origin at 0), cut as LilyPond cuts a text stencil's glyphs for its
/// skylines (`add_glyph_string_segments`), and its advance. None where
/// the font can't be read.
pub fn char_outline_segments(c: char, size: f32, italic: bool, bold: bool) -> Option<(Vec<crate::shape::Seg>, f64)> {
    let bold_face = if bold { TEXT_FONT_BOLD.get() } else { None };
    let data = text_family(engraving_text_font()).map(|fam| fam.face(italic, bold).0).or(bold_face.or(TEXT_FONT.get()).map(|b| &b[..]))?;
    let face = parsed_face(data)?;
    let k = size as f64 / face.units_per_em() as f64;
    let g = face.glyph_index(c);
    let mut f = crate::shape::Flatten::new(k);
    if let Some(g) = g {
        face.outline_glyph(g, &mut f);
    }
    let adv = g.and_then(|g| face.glyph_hor_advance(g)).unwrap_or(face.units_per_em() / 2) as f64 * k;
    Some((f.segs, adv))
}

/// Advance of `text` (staff spaces) in the text family being engraved with
/// (else the font set with `set_text_font`, else estimated).
pub fn text_width(text: &str, size: f32, bold: bool) -> f32 {
    thread_local! {
        static WIDTH: std::cell::RefCell<std::collections::HashMap<TextKey, f32>> = Default::default();
    }
    let key = (text.to_string(), size.to_bits(), bold, engraving_text_font());
    if let Some(v) = WIDTH.with(|c| c.borrow().get(&key).copied()) {
        return v;
    }
    let v = text_width_uncached(text, size, bold);
    WIDTH.with(|c| c.borrow_mut().insert(key, v));
    v
}

fn text_width_uncached(text: &str, size: f32, bold: bool) -> f32 {
    if let Some(fam) = text_family(engraving_text_font()) {
        let (data, _, real_bold) = fam.face(false, bold);
        if let Some(face) = parsed_face(data) {
            let k = size / face.units_per_em() as f32;
            let w: f32 = text.chars().map(|c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).unwrap_or(face.units_per_em() / 2) as f32 * k).sum();
            return if bold && !real_bold { w * 1.07 } else { w };
        }
    }
    let bold_face = if bold { TEXT_FONT_BOLD.get() } else { None };
    if let Some(face) = bold_face.or(TEXT_FONT.get()).and_then(|b| parsed_face(&b[..])) {
        let k = size / face.units_per_em() as f32;
        let w: f32 = text
            .chars()
            .map(|c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).unwrap_or(face.units_per_em() / 2) as f32 * k)
            .sum();
        // Without the bold cut, bold is ~7 % wider than regular.
        return if bold && bold_face.is_none() { w * 1.07 } else { w };
    }
    let per = if bold { 0.56 } else { 0.5 };
    text.chars().map(|c| if c == ' ' { 0.28 } else if c.is_uppercase() { per * 1.25 } else { per }).sum::<f32>() * size
}

impl Item {
    pub fn translated(self, dx: f32, dy: f32) -> Item {
        let m = |p: Point| pt(p.x + dx, p.y + dy);
        match self {
            Item::Glyph { glyph, at, scale, id } => Item::Glyph { glyph, at: m(at), scale, id },
            Item::Text { text, at, size, italic, bold, anchor, id, angle } => Item::Text { text, at: m(at), size, italic, bold, anchor, id, angle },
            Item::Line { from, to, width, id } => Item::Line { from: m(from), to: m(to), width, id },
            Item::Quad { p, id } => Item::Quad { p: p.map(m), id },
            Item::Crescent { from, c1, c2, to, d1, d2, id } => {
                Item::Crescent { from: m(from), c1: m(c1), c2: m(c2), to: m(to), d1: m(d1), d2: m(d2), id }
            }
        }
    }

    /// Bounding box (x0, y0, x1, y1), y down; control points make curves conservative.
    pub fn bounds(&self, font: &crate::font::Font) -> [f32; 4] {
        let span = |pts: &[Point]| {
            let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for p in pts {
                r = [r[0].min(p.x), r[1].min(p.y), r[2].max(p.x), r[3].max(p.y)];
            }
            r
        };
        match self {
            Item::Glyph { glyph, at, scale, .. } => {
                let b = if glyph & crate::byz_font::BYZ != 0 { crate::byz_font::ByzFont::get().bbox_of(*glyph) } else { font.bbox_of(*glyph) };
                [at.x + b.sw.0 * scale, at.y - b.ne.1 * scale, at.x + b.ne.0 * scale, at.y - b.sw.1 * scale]
            }
            Item::Text { text, at, size, bold, anchor, angle, .. } => {
                let w = text_width(text, *size, *bold);
                let x0 = at.x - w * (*anchor as f32) / 2.0;
                let (up, down) = text_ink(text, *size, *bold);
                let r = [x0, at.y - up, x0 + w, at.y + down];
                if *angle == 0.0 {
                    return r;
                }
                // The box's corners turned about `at`.
                let (sn, cs) = angle.sin_cos();
                let turn = |x: f32, y: f32| pt(at.x + (x - at.x) * cs - (y - at.y) * sn, at.y + (x - at.x) * sn + (y - at.y) * cs);
                span(&[turn(r[0], r[1]), turn(r[2], r[1]), turn(r[2], r[3]), turn(r[0], r[3])])
            }
            Item::Line { from, to, width, .. } => {
                let r = span(&[*from, *to]);
                [r[0] - width / 2.0, r[1] - width / 2.0, r[2] + width / 2.0, r[3] + width / 2.0]
            }
            Item::Quad { p, .. } => span(p),
            Item::Crescent { from, c1, c2, to, d1, d2, .. } => {
                // The curve passes 3/4 of the way to its control points' offset.
                let mid = |a: &Point, c: &Point| pt(c.x, a.y + (c.y - a.y) * 0.75);
                span(&[*from, *to, mid(from, c1), mid(to, c2), mid(from, d1), mid(to, d2)])
            }
        }
    }
}

#[cfg(test)]
mod text_font_tests {
    use super::*;

    #[test]
    fn text_is_measured_in_the_engraving_family() {
        let mut widths = Vec::new();
        for name in ["Edwin", "FreeSans", "Petaluma Script"] {
            set_engraving_text_font(name);
            assert_eq!(engraving_text_font(), name);
            widths.push(text_width("Allegro moderato", 12.0, false));
        }
        set_engraving_text_font("Edwin");
        assert!(widths[0] != widths[1] && widths[1] != widths[2], "{widths:?}");
        // Names are matched loosely; unknown ones fall back to Edwin.
        assert!(text_family(" freeserif ").is_some());
        assert!(text_family(SYSTEM_SERIF).is_none());
        set_engraving_text_font("No such font");
        assert_eq!(engraving_text_font(), "Edwin");
    }
}
