//! The SMuFL font (Bravura 1.392, vendored in assets/fonts/bravura): outlines
//! from the OpenType file, bounding boxes, anchors and engraving defaults from
//! its metadata. All metrics are in staff spaces (SMuFL: 1 em = 4 spaces).

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

pub static FONT_DATA: &[u8] = include_bytes!("../../../assets/fonts/bravura/Bravura.otf");
static METADATA: &str = include_str!("../../../assets/fonts/bravura/bravura_metadata.json");
static LELAND_DATA: &[u8] = include_bytes!("../../../assets/fonts/leland/Leland.otf");
static LELAND_METADATA: &str = include_str!("../../../assets/fonts/leland/leland_metadata.json");
static PETALUMA_DATA: &[u8] = include_bytes!("../../../assets/fonts/petaluma/Petaluma.otf");
static PETALUMA_METADATA: &str = include_str!("../../../assets/fonts/petaluma/petaluma_metadata.json");
static GOOTVILLE_DATA: &[u8] = include_bytes!("../../../assets/fonts/gootville/Gootville.otf");
static MUSEJAZZ_DATA: &[u8] = include_bytes!("../../../assets/fonts/musejazz/MuseJazz.otf");
static EMMENTALER_DATA: &[u8] = include_bytes!("../../../assets/fonts/emmentaler/MScore.otf");
static EMMENTALER_METADATA: &str = include_str!("../../../assets/fonts/emmentaler/emmentaler_metadata.json");
static MAESTRO_DATA: &[u8] = include_bytes!("../../../assets/fonts/finale/FinaleMaestro.otf");
static MAESTRO_METADATA: &str = include_str!("../../../assets/fonts/finale/FinaleMaestro_metadata.json");
static BROADWAY_DATA: &[u8] = include_bytes!("../../../assets/fonts/finale/FinaleBroadway.otf");
static BROADWAY_METADATA: &str = include_str!("../../../assets/fonts/finale/FinaleBroadway_metadata.json");
static JAZZ_DATA: &[u8] = include_bytes!("../../../assets/fonts/finale/FinaleJazz.otf");
static ASH_DATA: &[u8] = include_bytes!("../../../assets/fonts/finale/FinaleAsh.otf");
static MUSEJAZZ_METADATA: &str = include_str!("../../../assets/fonts/musejazz/musejazz_metadata.json");

/// The music fonts the engraving can use. Bravura is the reference;
/// glyphs another lacks are drawn from Bravura.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MusicFont {
    #[default]
    Bravura,
    /// Leland: rounder, heavier.
    Leland,
    /// Petaluma: handwritten (jazz, lead sheets).
    Petaluma,
    /// Gootville (after Gonville): lighter, LilyPond-like shapes.
    Gootville,
    /// MuseJazz: handwritten.
    MuseJazz,
    /// Emmentaler (LilyPond's shapes, as MuseScore maps them to SMuFL).
    Emmentaler,
    /// MakeMusic's fonts, under their own names: engraved (Maestro),
    /// handwritten (Broadway, Jazz), and Ash.
    FinaleMaestro,
    FinaleBroadway,
    FinaleJazz,
    FinaleAsh,
}

/// Bits of a display-list glyph code naming its music font (none:
/// Bravura).
pub const FONT_FLAGS: u32 = 0xF00_0000;

impl MusicFont {
    pub const ALL: [MusicFont; 10] = [
        MusicFont::Bravura,
        MusicFont::Leland,
        MusicFont::Emmentaler,
        MusicFont::Gootville,
        MusicFont::FinaleMaestro,
        MusicFont::Petaluma,
        MusicFont::MuseJazz,
        MusicFont::FinaleBroadway,
        MusicFont::FinaleJazz,
        MusicFont::FinaleAsh,
    ];
    /// The fonts' outlines parsed, indexed by `font as usize` (not in the
    /// order of `ALL`, which is the order shown).
    pub fn faces() -> Vec<ttf_parser::Face<'static>> {
        let mut fs = MusicFont::ALL.to_vec();
        fs.sort_by_key(|f| *f as usize);
        fs.iter().map(|f| ttf_parser::Face::parse(f.data(), 0).expect("music font")).collect()
    }
    pub fn name(self) -> &'static str {
        match self {
            MusicFont::Bravura => "Bravura",
            MusicFont::Leland => "Leland",
            MusicFont::Petaluma => "Petaluma",
            MusicFont::Gootville => "Gootville",
            MusicFont::MuseJazz => "MuseJazz",
            MusicFont::Emmentaler => "Emmentaler",
            MusicFont::FinaleMaestro => "Finale Maestro",
            MusicFont::FinaleBroadway => "Finale Broadway",
            MusicFont::FinaleJazz => "Finale Jazz",
            MusicFont::FinaleAsh => "Finale Ash",
        }
    }
    pub fn from_name(n: &str) -> Option<MusicFont> {
        MusicFont::ALL.into_iter().find(|f| f.name().eq_ignore_ascii_case(n.trim()))
    }
    /// The bits its glyph codes carry: its number (Bravura none).
    pub fn flag(self) -> u32 {
        (self as u32) << 24
    }
    pub fn of_code(code: u32) -> MusicFont {
        let n = (code & FONT_FLAGS) >> 24;
        MusicFont::ALL.into_iter().find(|f| *f as u32 == n).unwrap_or_default()
    }
    pub fn data(self) -> &'static [u8] {
        match self {
            MusicFont::Bravura => FONT_DATA,
            MusicFont::Leland => LELAND_DATA,
            MusicFont::Petaluma => PETALUMA_DATA,
            MusicFont::Gootville => GOOTVILLE_DATA,
            MusicFont::MuseJazz => MUSEJAZZ_DATA,
            MusicFont::Emmentaler => EMMENTALER_DATA,
            MusicFont::FinaleMaestro => MAESTRO_DATA,
            MusicFont::FinaleBroadway => BROADWAY_DATA,
            MusicFont::FinaleJazz => JAZZ_DATA,
            MusicFont::FinaleAsh => ASH_DATA,
        }
    }
    /// Its SMuFL metadata, if it comes with any (else its glyphs are
    /// measured from their outlines).
    fn metadata(self) -> Option<&'static str> {
        match self {
            MusicFont::Bravura => Some(METADATA),
            MusicFont::Leland => Some(LELAND_METADATA),
            MusicFont::Petaluma => Some(PETALUMA_METADATA),
            MusicFont::Gootville => None,
            MusicFont::MuseJazz => Some(MUSEJAZZ_METADATA),
            MusicFont::Emmentaler => Some(EMMENTALER_METADATA),
            MusicFont::FinaleMaestro => Some(MAESTRO_METADATA),
            MusicFont::FinaleBroadway => Some(BROADWAY_METADATA),
            MusicFont::FinaleJazz | MusicFont::FinaleAsh => None,
        }
    }
}

/// The glyphs the engraver uses: (SMuFL name, codepoint).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Glyph {
    NoteheadBlack, NoteheadHalf, NoteheadWhole, NoteheadDoubleWhole, NoteheadDoubleWholeSquare,
    GClef, FClef, CClef, GClef8vb, FClef8vb, PercussionClef, TabClef6, TabClef4,
    GClef8va, GClef15ma, GClef15mb, FClef8va, FClef15mb,
    Flat, Natural, Sharp, DoubleSharp, DoubleFlat,
    RestMaxima, RestLonga, RestDoubleWhole, RestWhole, RestHalf, RestQuarter, Rest8th, Rest16th, Rest32nd, Rest64th,
    Flag8thUp, Flag8thDown, Flag16thUp, Flag16thDown, Flag32ndUp, Flag32ndDown, Flag64thUp, Flag64thDown,
    Dot,
    TimeSigDigit(u8), TimeSigCommon, TimeSigCut,
    AccentAbove, AccentBelow, StaccatoAbove, StaccatoBelow, TenutoAbove, TenutoBelow,
    StaccatissimoAbove, StaccatissimoBelow, MarcatoAbove, MarcatoBelow, FermataAbove, FermataBelow,
    DynamicP, DynamicM, DynamicF, DynamicR, DynamicS, DynamicZ, DynamicN,
    Trill, Mordent, Turn, BreathMark, Caesura, Tremolo1, Tremolo2, Tremolo3, Tremolo4, Arpeggiato, RepeatDot, WiggleTrill,
    MetNoteQuarterUp, TupletDigit(u8),
    CsymSharp, CsymFlat, CsymNatural, CsymDiminished, CsymHalfDiminished, CsymMajorSeventh,
    BracketTop, BracketBottom, Segno, Coda,
    Ottava, OttavaBassa, Quindicesima, QuindicesimaBassa, PedalPed, PedalUp, PedalDot,
    UpBow, DownBow, Fingering(u8),
    NoteheadXBlack, NoteheadXHalf, NoteheadXWhole, NoteheadCircleX, NoteheadCircleXHalf, NoteheadCircleXWhole,
    NoteheadDiamondBlack, NoteheadDiamondHalf, NoteheadDiamondWhole, NoteheadTriangleBlack, NoteheadTriangleHalf, NoteheadTriangleWhole,
    Repeat1Bar, Repeat2Bars, Repeat4Bars, NoteheadSlash,
    FretDot, FretX, FretO, HarpPedalRaised, HarpPedalCentered, HarpPedalLowered, HarpPedalDivider,
    ChokeCymbal,
}

impl Glyph {
    pub fn info(self) -> (&'static str, u32) {
        use Glyph::*;
        match self {
            NoteheadBlack => ("noteheadBlack", 0xE0A4),
            NoteheadHalf => ("noteheadHalf", 0xE0A3),
            NoteheadWhole => ("noteheadWhole", 0xE0A2),
            NoteheadDoubleWhole => ("noteheadDoubleWhole", 0xE0A0),
            NoteheadDoubleWholeSquare => ("noteheadDoubleWholeSquare", 0xE0A1),
            GClef => ("gClef", 0xE050),
            FClef => ("fClef", 0xE062),
            CClef => ("cClef", 0xE05C),
            GClef8vb => ("gClef8vb", 0xE052),
            FClef8vb => ("fClef8vb", 0xE064),
            GClef8va => ("gClef8va", 0xE053),
            GClef15ma => ("gClef15ma", 0xE054),
            GClef15mb => ("gClef15mb", 0xE051),
            FClef8va => ("fClef8va", 0xE065),
            FClef15mb => ("fClef15mb", 0xE063),
            PercussionClef => ("unpitchedPercussionClef1", 0xE069),
            TabClef6 => ("6stringTabClef", 0xE06D),
            TabClef4 => ("4stringTabClef", 0xE06E),
            Flat => ("accidentalFlat", 0xE260),
            Natural => ("accidentalNatural", 0xE261),
            Sharp => ("accidentalSharp", 0xE262),
            DoubleSharp => ("accidentalDoubleSharp", 0xE263),
            DoubleFlat => ("accidentalDoubleFlat", 0xE264),
            RestMaxima => ("restMaxima", 0xE4E0),
            RestLonga => ("restLonga", 0xE4E1),
            RestDoubleWhole => ("restDoubleWhole", 0xE4E2),
            RestWhole => ("restWhole", 0xE4E3),
            RestHalf => ("restHalf", 0xE4E4),
            RestQuarter => ("restQuarter", 0xE4E5),
            Rest8th => ("rest8th", 0xE4E6),
            Rest16th => ("rest16th", 0xE4E7),
            Rest32nd => ("rest32nd", 0xE4E8),
            Rest64th => ("rest64th", 0xE4E9),
            Flag8thUp => ("flag8thUp", 0xE240),
            Flag8thDown => ("flag8thDown", 0xE241),
            Flag16thUp => ("flag16thUp", 0xE242),
            Flag16thDown => ("flag16thDown", 0xE243),
            Flag32ndUp => ("flag32ndUp", 0xE244),
            Flag32ndDown => ("flag32ndDown", 0xE245),
            Flag64thUp => ("flag64thUp", 0xE246),
            Flag64thDown => ("flag64thDown", 0xE247),
            Dot => ("augmentationDot", 0xE1E7),
            TimeSigDigit(d) => (
                ["timeSig0", "timeSig1", "timeSig2", "timeSig3", "timeSig4", "timeSig5", "timeSig6", "timeSig7", "timeSig8", "timeSig9"]
                    [d.min(9) as usize],
                0xE080 + d.min(9) as u32,
            ),
            TimeSigCommon => ("timeSigCommon", 0xE08A),
            TimeSigCut => ("timeSigCutCommon", 0xE08B),
            AccentAbove => ("articAccentAbove", 0xE4A0),
            AccentBelow => ("articAccentBelow", 0xE4A1),
            StaccatoAbove => ("articStaccatoAbove", 0xE4A2),
            StaccatoBelow => ("articStaccatoBelow", 0xE4A3),
            TenutoAbove => ("articTenutoAbove", 0xE4A4),
            TenutoBelow => ("articTenutoBelow", 0xE4A5),
            StaccatissimoAbove => ("articStaccatissimoAbove", 0xE4A6),
            StaccatissimoBelow => ("articStaccatissimoBelow", 0xE4A7),
            MarcatoAbove => ("articMarcatoAbove", 0xE4AC),
            MarcatoBelow => ("articMarcatoBelow", 0xE4AD),
            FermataAbove => ("fermataAbove", 0xE4C0),
            ChokeCymbal => ("pictChokeCymbal", 0xE7EC),
            FermataBelow => ("fermataBelow", 0xE4C1),
            DynamicP => ("dynamicPiano", 0xE520),
            DynamicM => ("dynamicMezzo", 0xE521),
            DynamicF => ("dynamicForte", 0xE522),
            DynamicR => ("dynamicRinforzando", 0xE523),
            DynamicS => ("dynamicSforzando", 0xE524),
            DynamicZ => ("dynamicZ", 0xE525),
            DynamicN => ("dynamicNiente", 0xE526),
            Trill => ("ornamentTrill", 0xE566),
            WiggleTrill => ("wiggleTrill", 0xEAA4),
            Mordent => ("ornamentMordent", 0xE56D),
            Turn => ("ornamentTurn", 0xE567),
            BreathMark => ("breathMarkComma", 0xE4CE),
            Caesura => ("caesura", 0xE4D1),
            FretDot => ("fretboardFilledCircle", 0xE858),
            FretX => ("fretboardX", 0xE859),
            FretO => ("fretboardO", 0xE85A),
            HarpPedalRaised => ("harpPedalRaised", 0xE680),
            HarpPedalCentered => ("harpPedalCentered", 0xE681),
            HarpPedalLowered => ("harpPedalLowered", 0xE682),
            HarpPedalDivider => ("harpPedalDivider", 0xE683),
            Repeat1Bar => ("repeat1Bar", 0xE500),
            Repeat2Bars => ("repeat2Bars", 0xE501),
            Repeat4Bars => ("repeat4Bars", 0xE502),
            NoteheadSlash => ("noteheadSlashHorizontalEnds", 0xE101),
            Tremolo1 => ("tremolo1", 0xE220),
            Tremolo2 => ("tremolo2", 0xE221),
            Tremolo3 => ("tremolo3", 0xE222),
            Tremolo4 => ("tremolo4", 0xE223),
            Arpeggiato => ("wiggleArpeggiatoUp", 0xEAA9),
            RepeatDot => ("repeatDot", 0xE044),
            MetNoteQuarterUp => ("metNoteQuarterUp", 0xECA5),
            TupletDigit(d) => (
                ["tuplet0", "tuplet1", "tuplet2", "tuplet3", "tuplet4", "tuplet5", "tuplet6", "tuplet7", "tuplet8", "tuplet9"]
                    [d.min(9) as usize],
                0xE880 + d.min(9) as u32,
            ),
            CsymSharp => ("csymAccidentalSharp", 0xED62),
            CsymFlat => ("csymAccidentalFlat", 0xED60),
            CsymNatural => ("csymAccidentalNatural", 0xED61),
            CsymDiminished => ("csymDiminished", 0xE870),
            CsymHalfDiminished => ("csymHalfDiminished", 0xE871),
            CsymMajorSeventh => ("csymMajorSeventh", 0xE873),
            BracketTop => ("bracketTop", 0xE003),
            BracketBottom => ("bracketBottom", 0xE004),
            Segno => ("segno", 0xE047),
            Coda => ("coda", 0xE048),
            Ottava => ("ottavaAlta", 0xE511),
            OttavaBassa => ("ottavaBassaVb", 0xE51C),
            Quindicesima => ("quindicesimaAlta", 0xE514),
            QuindicesimaBassa => ("quindicesimaBassaMb", 0xE51D),
            PedalPed => ("keyboardPedalPed", 0xE650),
            PedalUp => ("keyboardPedalUp", 0xE655),
            PedalDot => ("keyboardPedalDot", 0xE654),
            UpBow => ("stringsUpBow", 0xE612),
            DownBow => ("stringsDownBow", 0xE610),
            NoteheadXBlack => ("noteheadXBlack", 0xE0A9),
            NoteheadXHalf => ("noteheadXHalf", 0xE0A8),
            NoteheadXWhole => ("noteheadXWhole", 0xE0A7),
            NoteheadCircleX => ("noteheadCircleX", 0xE0B3),
            NoteheadCircleXHalf => ("noteheadCircleXHalf", 0xE0B2),
            NoteheadCircleXWhole => ("noteheadCircleXWhole", 0xE0B1),
            NoteheadDiamondBlack => ("noteheadDiamondBlack", 0xE0DB),
            NoteheadDiamondHalf => ("noteheadDiamondHalf", 0xE0D9),
            NoteheadDiamondWhole => ("noteheadDiamondWhole", 0xE0D8),
            NoteheadTriangleBlack => ("noteheadTriangleUpBlack", 0xE0BE),
            NoteheadTriangleHalf => ("noteheadTriangleUpHalf", 0xE0BD),
            NoteheadTriangleWhole => ("noteheadTriangleUpWhole", 0xE0BC),
            // Fingers 0-5 (thumb 0 or 1 to little finger 5).
            Fingering(d) => (["fingering0", "fingering1", "fingering2", "fingering3", "fingering4", "fingering5"][d.min(5) as usize], 0xED10 + d.min(5) as u32),
        }
    }
    pub fn name(self) -> &'static str {
        self.info().0
    }

    /// The glyph drawn with display-list code `code` (font flags ignored).
    pub fn of_code(code: u32) -> Option<Glyph> {
        thread_local! {
            static BY_CODE: HashMap<u32, Glyph> = Glyph::all().into_iter().map(|g| (g.codepoint(), g)).collect();
        }
        BY_CODE.with(|m| m.get(&(code & !FONT_FLAGS)).copied())
    }

    /// Every glyph the engraver can emit.
    pub fn all() -> Vec<Glyph> {
        use Glyph::*;
        let mut v = vec![
            NoteheadBlack, NoteheadHalf, NoteheadWhole, NoteheadDoubleWhole, NoteheadDoubleWholeSquare, GClef, FClef, CClef, GClef8vb, FClef8vb, GClef8va, GClef15ma, GClef15mb, FClef8va, FClef15mb, PercussionClef, TabClef6, TabClef4, Flat, Natural,
            Sharp, DoubleSharp, DoubleFlat, RestMaxima, RestLonga, RestDoubleWhole, RestWhole, RestHalf, RestQuarter, Rest8th, Rest16th, Rest32nd, Rest64th, Flag8thUp,
            Flag8thDown, Flag16thUp, Flag16thDown, Flag32ndUp, Flag32ndDown, Flag64thUp, Flag64thDown, Dot, TimeSigCommon,
            TimeSigCut, AccentAbove, AccentBelow, StaccatoAbove, StaccatoBelow, TenutoAbove, TenutoBelow, StaccatissimoAbove,
            StaccatissimoBelow, MarcatoAbove, MarcatoBelow, FermataAbove, FermataBelow, DynamicP, DynamicM, DynamicF, DynamicR, DynamicS, DynamicZ, DynamicN, Trill, WiggleTrill,
            Mordent, Turn, BreathMark, Caesura, Tremolo1, Tremolo2, Tremolo3, Tremolo4, Arpeggiato, RepeatDot, MetNoteQuarterUp, CsymSharp, CsymFlat,
            CsymNatural, CsymDiminished, CsymHalfDiminished, CsymMajorSeventh, BracketTop, BracketBottom, Segno, Coda,
            Ottava, OttavaBassa, Quindicesima, QuindicesimaBassa, PedalPed, PedalUp, PedalDot, UpBow, DownBow,
            NoteheadXBlack, NoteheadXHalf, NoteheadXWhole, NoteheadCircleX, NoteheadCircleXHalf, NoteheadCircleXWhole,
            NoteheadDiamondBlack, NoteheadDiamondHalf, NoteheadDiamondWhole, NoteheadTriangleBlack, NoteheadTriangleHalf, NoteheadTriangleWhole,
            Repeat1Bar, Repeat2Bars, Repeat4Bars, NoteheadSlash,
            FretDot, FretX, FretO, HarpPedalRaised, HarpPedalCentered, HarpPedalLowered, HarpPedalDivider,
            ChokeCymbal,
        ];
        v.extend((0..6).map(Fingering));
        v.extend((0..10).map(TimeSigDigit));
        v.extend((0..10).map(TupletDigit));
        v
    }
    pub fn codepoint(self) -> u32 {
        self.info().1
    }
}

/// Glyph box in staff spaces, y up (SMuFL convention): sw = (left, bottom), ne = (right, top).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BBox {
    pub sw: (f32, f32),
    pub ne: (f32, f32),
}
impl BBox {
    pub fn height(&self) -> f32 {
        self.ne.1 - self.sw.1
    }
    pub fn width(&self) -> f32 {
        self.ne.0 - self.sw.0
    }
}

#[derive(Deserialize, Debug, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct EngravingDefaults {
    pub staff_line_thickness: f32,
    pub stem_thickness: f32,
    pub beam_thickness: f32,
    pub beam_spacing: f32,
    pub leger_line_thickness: f32,
    pub leger_line_extension: f32,
    pub thin_barline_thickness: f32,
    pub thick_barline_thickness: f32,
    pub barline_separation: f32,
    pub tie_endpoint_thickness: f32,
    pub tie_midpoint_thickness: f32,
    pub slur_endpoint_thickness: f32,
    pub slur_midpoint_thickness: f32,
    pub hairpin_thickness: f32,
    pub repeat_barline_dot_separation: f32,
    pub repeat_ending_line_thickness: f32,
    pub tuplet_bracket_thickness: f32,
}

#[derive(Deserialize)]
struct RawBox {
    #[serde(rename = "bBoxNE")]
    b_box_ne: [f32; 2],
    #[serde(rename = "bBoxSW")]
    b_box_sw: [f32; 2],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMetadata {
    engraving_defaults: EngravingDefaults,
    glyph_b_boxes: HashMap<String, RawBox>,
    glyphs_with_anchors: HashMap<String, HashMap<String, [f32; 2]>>,
}

#[derive(Clone)]
pub struct Font {
    /// Which font, and the glyphs (codepoints) it has itself.
    pub music: MusicFont,
    own: std::collections::HashSet<u32>,
    pub defaults: EngravingDefaults,
    boxes: HashMap<String, BBox>,
    by_codepoint: HashMap<u32, BBox>,
    anchors: HashMap<String, HashMap<String, [f32; 2]>>,
    /// Each glyph's advance width (staff spaces), from the font's own
    /// metrics.
    advances: HashMap<u32, f32>,
    pub units_per_space: f32,
}

/// LilyPond's `line-thickness` in staff spaces at `space_pt` points a
/// space (`calc-line-thickness`, `scm/paper.scm`).
pub fn line_thickness(space_pt: f32) -> f32 {
    let (x1, x0, f1, f0) = (4.125f32, 5.0f32, 0.47f32, 0.50f32);
    (f0 + (space_pt - x0) * (f1 - f0) / (x1 - x0)) / space_pt
}

/// A horizontal band of a glyph: (x0, x1, y0, y1).
pub type Band = (f32, f32, f32, f32);

impl Font {
    /// The vendored Bravura, parsed once.
    pub fn bravura() -> &'static Font {
        Font::get(MusicFont::Bravura)
    }

    /// A music font, parsed once: its boxes, anchors and engraving
    /// defaults, Bravura's for what it lacks.
    pub fn get(music: MusicFont) -> &'static Font {
        static FONTS: [OnceLock<Font>; MusicFont::ALL.len()] = [const { OnceLock::new() }; MusicFont::ALL.len()];
        FONTS[music as usize].get_or_init(|| Font::load(music))
    }

    /// The font at a staff size (points per staff space; 0: the
    /// default). Emmentaler's lines follow LilyPond's `line-thickness`
    /// there (`calc-line-thickness` in `scm/paper.scm`: 0.5 pt at 5 pt a
    /// space, 0.47 pt at 4.125, linear between), and the lengths LilyPond
    /// gives in line thicknesses with it (staff lines, barlines, their
    /// kerns, stems).
    pub fn sized(music: MusicFont, space_pt: f32) -> &'static Font {
        let base = Font::get(music);
        if music != MusicFont::Emmentaler || space_pt <= 0.0 {
            return base;
        }
        let lt = line_thickness(space_pt);
        if (lt - 0.1).abs() < 1e-6 {
            return base;
        }
        static SIZED: std::sync::Mutex<Vec<(MusicFont, u32, &'static Font)>> = std::sync::Mutex::new(Vec::new());
        let mut sized = SIZED.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = sized.iter().find(|f| f.0 == music && f.1 == lt.to_bits()).map(|f| f.2) {
            return f;
        }
        let mut f = base.clone();
        f.lined(lt);
        let f: &'static Font = Box::leak(Box::new(f));
        sized.push((music, lt.to_bits(), f));
        f
    }

    /// LilyPond's lengths in line thicknesses, at line thickness `lt`
    /// (staff spaces): `hair-thickness` 1.9, `thick-thickness` 6 and
    /// `kern` 3 of BarLine; Stem `thickness` 1.3; StaffSymbol 1.
    fn lined(&mut self, lt: f32) {
        let d = &mut self.defaults;
        d.staff_line_thickness = lt;
        d.thin_barline_thickness = 1.9 * lt;
        d.thick_barline_thickness = 6.0 * lt;
        d.barline_separation = 3.0 * lt;
        d.repeat_barline_dot_separation = 3.0 * lt;
        d.stem_thickness = 1.3 * lt;
        // Beam `beam-thickness` 0.48, and the translation between beams
        // (`Beam::get_beam_translation`, under four beams).
        d.beam_thickness = 0.48;
        d.beam_spacing = (2.0 + lt - 0.48) / 2.0 - 0.48;
    }

    fn load(music: MusicFont) -> Font {
        // Its metadata over Bravura's (engraving defaults key by key).
        let base: serde_json::Value = serde_json::from_str(METADATA).expect("bravura_metadata.json");
        let face = ttf_parser::Face::parse(music.data(), 0).expect("music font");
        let ups = face.units_per_em() as f32 / 4.0;
        // Its own metadata, or boxes measured from its outlines.
        let own: serde_json::Value = match music.metadata() {
            Some(m) if music != MusicFont::Bravura => serde_json::from_str(m).expect("music font metadata"),
            Some(_) => serde_json::Value::Null,
            None => {
                let boxes: serde_json::Map<String, serde_json::Value> = Glyph::all()
                    .iter()
                    .filter_map(|g| {
                        let gid = char::from_u32(g.codepoint()).and_then(|c| face.glyph_index(c))?;
                        let b = face.glyph_bounding_box(gid)?;
                        let f = |v: i16| v as f32 / ups;
                        Some((g.name().to_string(), serde_json::json!({"bBoxSW": [f(b.x_min), f(b.y_min)], "bBoxNE": [f(b.x_max), f(b.y_max)]})))
                    })
                    .collect();
                serde_json::json!({ "glyphBBoxes": boxes })
            }
        };
        let mut meta = base.clone();
        for key in ["engravingDefaults", "glyphBBoxes", "glyphsWithAnchors"] {
            if let (Some(dst), Some(src)) = (meta[key].as_object_mut(), own[key].as_object()) {
                // (A glyph's anchors are the font's own or Bravura's, not a mix.)
                for (k, v) in src {
                    dst.insert(k.clone(), v.clone());
                }
            }
        }
        let given_advances = own["glyphAdvanceWidths"].clone();
        let own_names: std::collections::HashSet<String> = own["glyphBBoxes"].as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
        let raw: RawMetadata = serde_json::from_value(meta).expect("music font metadata");
        let boxes: HashMap<String, BBox> = raw
            .glyph_b_boxes
            .into_iter()
            .map(|(k, b)| (k, BBox { sw: (b.b_box_sw[0], b.b_box_sw[1]), ne: (b.b_box_ne[0], b.b_box_ne[1]) }))
            .collect();
        let by_codepoint = Glyph::all().iter().filter_map(|g| boxes.get(g.name()).map(|b| (g.codepoint(), *b))).collect();
        // The glyphs it draws itself (outline present too).
        let own = Glyph::all()
            .iter()
            .filter(|g| music == MusicFont::Bravura || own_names.contains(g.name()))
            .filter(|g| char::from_u32(g.codepoint()).and_then(|c| face.glyph_index(c)).is_some())
            .map(|g| g.codepoint())
            .collect();
        // Advances: the font's own metrics, where its metadata gives none
        // (SMuFL's optional `glyphAdvanceWidths`; Emmentaler's carry
        // LilyPond's own for the glyphs set as text, which MuseScore's
        // build of the font does not keep).
        let given = given_advances.as_object();
        let advances = Glyph::all()
            .iter()
            .filter_map(|g| {
                if let Some(a) = given.and_then(|o| o.get(g.name())).and_then(|v| v.as_f64()) {
                    return Some((g.codepoint(), a as f32));
                }
                let gid = char::from_u32(g.codepoint()).and_then(|c| face.glyph_index(c))?;
                Some((g.codepoint(), face.glyph_hor_advance(gid)? as f32 / ups))
            })
            .collect();
        let defaults = raw.engraving_defaults;
        // Emmentaler: LilyPond's own lines, which its font is drawn with,
        // not the metadata's (`lined`, at a tenth of a space; `sized` for
        // other staff sizes).
        let mut font = Font {
            music,
            own,
            defaults,
            advances,
            boxes,
            by_codepoint,
            anchors: raw.glyphs_with_anchors,
            units_per_space: face.units_per_em() as f32 / 4.0,
        };
        if music == MusicFont::Emmentaler {
            font.lined(0.1);
        }
        font
    }

    /// Whether this font draws the glyph itself (else Bravura does).
    pub fn has(&self, g: Glyph) -> bool {
        self.own.contains(&g.codepoint())
    }

    /// Marks the music glyphs of `items` with this font, where it has them.
    pub fn mark(&self, items: &mut [crate::display::Item]) {
        if self.music == MusicFont::Bravura {
            return;
        }
        for it in items {
            if let crate::display::Item::Glyph { glyph, .. } = it {
                if *glyph & (FONT_FLAGS | crate::byz_font::BYZ) == 0 && self.own.contains(glyph) {
                    *glyph |= self.music.flag();
                }
            }
        }
    }

    /// The glyph's advance width (staff spaces), if its font has it.
    pub fn advance(&self, g: Glyph) -> Option<f32> {
        self.advances.get(&g.codepoint()).copied()
    }

    pub fn bbox(&self, g: Glyph) -> BBox {
        self.boxes.get(g.name()).copied().unwrap_or_default()
    }

    /// Box of a glyph by its display-list code (its font named by its
    /// flag bits).
    pub fn bbox_of(&self, code: u32) -> BBox {
        let font = if code & FONT_FLAGS == 0 && self.music == MusicFont::Bravura { self } else { Font::get(MusicFont::of_code(code)) };
        font.by_codepoint.get(&(code & !FONT_FLAGS)).copied().unwrap_or_default()
    }

    /// The glyph's outline as straight segments (staff spaces, y down,
    /// origin at its reference point), cut as LilyPond cuts a glyph's
    /// outline for its skylines (`crate::shape::Flatten`).
    pub fn outline_segments(&self, g: Glyph) -> Option<Vec<crate::shape::Seg>> {
        let data = if self.has(g) { self.music.data() } else { FONT_DATA };
        let face = crate::display::parsed_face(data)?;
        let gid = char::from_u32(g.codepoint()).and_then(|c| face.glyph_index(c))?;
        let mut f = crate::shape::Flatten::new(1.0 / self.units_per_space as f64);
        face.outline_glyph(gid, &mut f)?;
        (!f.segs.is_empty()).then_some(f.segs)
    }

    /// The glyph's outline as `n` horizontal bands (x0, x1, y0, y1), staff
    /// spaces, y up: in each, how far left and right the outline reaches,
    /// as LilyPond's skylines from a glyph's stencil. Cached per glyph.
    pub fn outline_bands(&self, g: Glyph, n: usize) -> Vec<(f32, f32, f32, f32)> {
        thread_local! {
            static CACHE: std::cell::RefCell<HashMap<(u32, usize), Vec<Band>>> = Default::default();
        }
        let key = (g.codepoint() | if self.has(g) { self.music.flag() } else { 0 }, n);
        if let Some(v) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
            return v;
        }
        let v = self.compute_outline_bands(g, n.max(1));
        CACHE.with(|c| c.borrow_mut().insert(key, v.clone()));
        v
    }

    fn compute_outline_bands(&self, g: Glyph, n: usize) -> Vec<(f32, f32, f32, f32)> {
        struct Flat {
            segs: Vec<((f32, f32), (f32, f32))>,
            at: (f32, f32),
            start: (f32, f32),
        }
        impl Flat {
            fn line(&mut self, p: (f32, f32)) {
                self.segs.push((self.at, p));
                self.at = p;
            }
        }
        impl ttf_parser::OutlineBuilder for Flat {
            fn move_to(&mut self, x: f32, y: f32) {
                self.at = (x, y);
                self.start = (x, y);
            }
            fn line_to(&mut self, x: f32, y: f32) {
                self.line((x, y));
            }
            fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
                let p0 = self.at;
                for k in 1..=8 {
                    let t = k as f32 / 8.0;
                    let u = 1.0 - t;
                    self.line((u * u * p0.0 + 2.0 * u * t * x1 + t * t * x, u * u * p0.1 + 2.0 * u * t * y1 + t * t * y));
                }
            }
            fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
                let p0 = self.at;
                for k in 1..=8 {
                    let t = k as f32 / 8.0;
                    let u = 1.0 - t;
                    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                    self.line((a * p0.0 + b * x1 + c * x2 + d * x, a * p0.1 + b * y1 + c * y2 + d * y));
                }
            }
            fn close(&mut self) {
                let s = self.start;
                self.line(s);
            }
        }
        let b = self.bbox(g);
        let fallback = vec![(b.sw.0, b.ne.0, b.sw.1, b.ne.1)];
        let data = if self.has(g) { self.music.data() } else { FONT_DATA };
        let Ok(face) = ttf_parser::Face::parse(data, 0) else { return fallback };
        let Some(gid) = char::from_u32(g.codepoint()).and_then(|c| face.glyph_index(c)) else { return fallback };
        let mut flat = Flat { segs: vec![], at: (0.0, 0.0), start: (0.0, 0.0) };
        if face.outline_glyph(gid, &mut flat).is_none() || flat.segs.is_empty() {
            return fallback;
        }
        let k = 1.0 / self.units_per_space;
        let segs: Vec<((f32, f32), (f32, f32))> = flat.segs.iter().map(|&(p, q)| ((p.0 * k, p.1 * k), (q.0 * k, q.1 * k))).collect();
        let (y0, y1) = segs.iter().fold((f32::MAX, f32::MIN), |(lo, hi), (p, q)| (lo.min(p.1).min(q.1), hi.max(p.1).max(q.1)));
        let h = (y1 - y0) / n as f32;
        (0..n)
            .filter_map(|i| {
                let (a, c) = (y0 + h * i as f32, y0 + h * (i + 1) as f32);
                // Each segment's part inside the band: its x extent.
                let mut lo = f32::MAX;
                let mut hi = f32::MIN;
                for &(p, q) in &segs {
                    let (pa, pb) = if p.1 <= q.1 { (p, q) } else { (q, p) };
                    if pb.1 < a || pa.1 > c {
                        continue;
                    }
                    let x_at = |y: f32| if (pb.1 - pa.1).abs() < 1e-6 { pa.0 } else { pa.0 + (pb.0 - pa.0) * (y - pa.1) / (pb.1 - pa.1) };
                    for x in [x_at(pa.1.max(a)), x_at(pb.1.min(c))] {
                        lo = lo.min(x);
                        hi = hi.max(x);
                    }
                }
                (lo <= hi).then_some((lo, hi, a, c))
            })
            .collect()
    }

    /// The glyph's shape as horizontal bands (x0, x1, y0, y1), staff
    /// spaces, y up: its box less its SMuFL cut-outs (the empty corners
    /// an accidental's neighbour may tuck into); one band without any.
    pub fn bands(&self, g: Glyph) -> Vec<(f32, f32, f32, f32)> {
        let b = self.bbox(g);
        let cut = |name: &str| self.anchor(g, name);
        let (ne, se, nw, sw) = (cut("cutOutNE"), cut("cutOutSE"), cut("cutOutNW"), cut("cutOutSW"));
        let mut ys: Vec<f32> = vec![b.sw.1, b.ne.1];
        ys.extend([ne, se, nw, sw].iter().flatten().map(|p| p.1).filter(|y| *y > b.sw.1 && *y < b.ne.1));
        ys.sort_by(f32::total_cmp);
        ys.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        ys.windows(2)
            .map(|w| {
                let mid = (w[0] + w[1]) / 2.0;
                let mut x0 = b.sw.0;
                let mut x1 = b.ne.0;
                // Above a north cut-out's corner, its corner is empty; below a
                // south one's, likewise.
                if let Some(p) = ne.filter(|p| mid > p.1) {
                    x1 = x1.min(p.0);
                }
                if let Some(p) = se.filter(|p| mid < p.1) {
                    x1 = x1.min(p.0);
                }
                if let Some(p) = nw.filter(|p| mid > p.1) {
                    x0 = x0.max(p.0);
                }
                if let Some(p) = sw.filter(|p| mid < p.1) {
                    x0 = x0.max(p.0);
                }
                (x0, x1.max(x0), w[0], w[1])
            })
            .collect()
    }

    /// An anchor (e.g. "stemUpSE"), staff spaces, y up.
    pub fn anchor(&self, g: Glyph, name: &str) -> Option<(f32, f32)> {
        self.anchors.get(g.name()).and_then(|a| a.get(name)).map(|p| (p[0], p[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_and_outlines_agree() {
        let f = Font::bravura();
        assert_eq!(f.units_per_space, 250.0);
        assert!((f.defaults.staff_line_thickness - 0.13).abs() < 1e-6);
        let head = f.bbox(Glyph::NoteheadBlack);
        assert!((head.width() - 1.18).abs() < 0.01, "{head:?}");
        assert_eq!(f.anchor(Glyph::NoteheadBlack, "stemUpSE"), Some((1.18, 0.168)));
        // Every glyph we use exists in the font and has metadata.
        let face = ttf_parser::Face::parse(FONT_DATA, 0).unwrap();
        let all = Glyph::all();
        for g in all {
            let ch = char::from_u32(g.codepoint()).unwrap();
            assert!(face.glyph_index(ch).is_some(), "{} missing from the font", g.name());
            assert!(f.bbox(g).width() > 0.0, "{} has no bbox", g.name());
        }
    }

    #[test]
    fn a_flat_is_narrow_beside_its_stem() {
        let f = Font::bravura();
        let b = f.bbox(Glyph::Flat);
        let bands = f.bands(Glyph::Flat);
        assert!(bands.len() >= 2, "{bands:?}");
        // Its top band (the stem alone) is narrower than the bowl's.
        let top = bands.iter().max_by(|a, b| a.3.total_cmp(&b.3)).unwrap();
        assert!(top.1 < b.ne.0 - 0.1, "{top:?} vs {b:?}");
        // Its outline, in ten bands, says the same: narrow at the top.
        let ob = f.outline_bands(Glyph::Flat, 10);
        assert_eq!(ob.len(), 10);
        let (o_top, o_mid) = (ob[9], ob[3]);
        assert!(o_top.1 - o_top.0 < o_mid.1 - o_mid.0, "{ob:?}");
        // A double sharp, without cut-outs, has an outline too.
        assert!(f.outline_bands(Glyph::DoubleSharp, 10).len() >= 8);
        // The bands cover the box's height, without gaps.
        assert!((bands[0].2 - b.sw.1).abs() < 1e-4 && (bands[bands.len() - 1].3 - b.ne.1).abs() < 1e-4);
    }
}

#[cfg(test)]
mod music_font_tests {
    use super::*;
    #[test]
    fn faces_are_found_by_their_font_whatever_the_order_shown() {
        let faces = MusicFont::faces();
        for f in MusicFont::ALL {
            let face = &faces[f as usize];
            assert_eq!(face.number_of_glyphs(), ttf_parser::Face::parse(f.data(), 0).unwrap().number_of_glyphs(), "{f:?}");
            assert_eq!(MusicFont::of_code(Glyph::GClef.codepoint() | f.flag()), f);
        }
    }
}

/// The music fonts page of the docs: for each font, the glyphs the
/// engraver uses that it lacks (drawn from Bravura instead), so they can
/// be drawn and donated.
pub fn missing_glyphs_doc() -> String {
    let mut out = String::from(
        "# Music fonts and their missing glyphs\n\n\
         <!-- Generated by corinzia-layout (font::missing_glyphs_doc); \
         regenerate with CORINZIA_UPDATE_DOCS=1 cargo test -p corinzia-layout music_fonts_doc. -->\n\n\
         Corinzia engraves with any of the music fonts below (Layout → Font and text). Each follows \
         [SMuFL](https://www.smufl.org/); where a font has no glyph for a symbol the engraver uses, \
         that symbol is drawn from Bravura, so a score never misses it, but it does not match the \
         font's style.\n\n\
         These are the gaps. If you would like to draw any of them in a font's style and donate \
         them to the project, the SMuFL name and code point say exactly which glyph is meant; the \
         font's licence (in `assets/fonts/`) says what a contribution may be. Fonts with Reserved \
         Font Names keep them only unmodified, so a font with donated glyphs added ships under a \
         name of its own.\n\n",
    );
    out.push_str("| Font | Glyphs of its own (of those used) | Drawn from Bravura |\n|---|---|---|\n");
    let used = Glyph::all();
    for f in MusicFont::ALL.iter().filter(|f| **f != MusicFont::Bravura) {
        let font = Font::get(*f);
        let missing = used.iter().filter(|g| !font.has(**g)).count();
        out.push_str(&format!("| {} | {} | {} |\n", f.name(), used.len() - missing, missing));
    }
    for f in MusicFont::ALL.iter().filter(|f| **f != MusicFont::Bravura) {
        let font = Font::get(*f);
        let mut missing: Vec<Glyph> = used.iter().copied().filter(|g| !font.has(*g)).collect();
        missing.sort_by_key(|g| g.codepoint());
        out.push_str(&format!("\n## {}\n\n", f.name()));
        if missing.is_empty() {
            out.push_str("Nothing missing: every symbol the engraver uses is the font's own.\n");
            continue;
        }
        out.push_str("| SMuFL name | Code point | Used for |\n|---|---|---|\n");
        for g in missing {
            out.push_str(&format!("| `{}` | U+{:04X} | {:?} |\n", g.name(), g.codepoint(), g));
        }
    }
    out
}

#[cfg(test)]
mod music_fonts_doc_tests {
    /// docs/MUSIC-FONTS.md is what the fonts lack now.
    #[test]
    fn music_fonts_doc_is_current() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/MUSIC-FONTS.md");
        let doc = super::missing_glyphs_doc();
        if std::env::var("CORINZIA_UPDATE_DOCS").is_ok() {
            std::fs::write(path, &doc).unwrap();
        }
        let on_disk = std::fs::read_to_string(path).unwrap_or_default();
        assert!(on_disk == doc, "docs/MUSIC-FONTS.md is out of date: run CORINZIA_UPDATE_DOCS=1 cargo test -p corinzia-layout music_fonts_doc");
    }
}
