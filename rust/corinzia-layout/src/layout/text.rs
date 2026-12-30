//! Lines (octave, pedal, cues), text, chord symbols, lyrics, tempo marks and
//! endings.

use super::*;
use super::outside::{priority, Outside};

/// LilyPond's text size for a grob's `font-size` (in staff spaces per em):
/// `text-font-size` 11 pt over a 20 pt staff's 5 pt staff space, times
/// 2^(font-size/6) (`font-interface`). Exact powers for the steps used.
pub(super) const fn lily_text_size(font_size: f32) -> f32 {
    let em = 11.0 / 5.0;
    if font_size == 1.0 {
        em * 1.122_462_1
    } else if font_size == 1.5 {
        em * 1.189_207_1
    } else if font_size == 2.0 {
        em * 1.259_921
    } else if font_size == -2.0 {
        em * 0.793_700_5
    } else {
        em
    }
}

pub(super) const TEXT_SIZE: f32 = lily_text_size(0.0); // TextScript

pub(super) const TEMPO_SIZE: f32 = lily_text_size(0.0); // MetronomeMark

pub(super) const LYRIC_SIZE: f32 = lily_text_size(1.0); // LyricText font-size 1

pub(super) const CHORD_SIZE: f32 = lily_text_size(1.5); // ChordName font-size 1.5

/// Least space between two words of a verse: LyricSpace `minimum-distance`.
pub(super) const WORD_GAP: f32 = 0.45;
/// Least space between two syllables of a word: LyricHyphen `minimum-distance`.
pub(super) const HYPHEN_GAP: f32 = 0.1;
/// LyricHyphen (`define-grobs.scm`): dash `length`, `padding`, `minimum-length`,
/// `dash-period`, `height` over the baseline, `thickness` in line thicknesses.
const HYPHEN_LENGTH: f32 = 0.66;
const HYPHEN_PADDING: f32 = 0.07;
const HYPHEN_MIN_LENGTH: f32 = 0.3;
const HYPHEN_PERIOD: f32 = 10.0;
const HYPHEN_HEIGHT: f32 = 0.42;
const HYPHEN_THICKNESS: f32 = 1.3;

pub(super) const CHORD_GLYPH_SCALE: f32 = 0.55;

pub(super) fn chord_runs(text: &str) -> Vec<ChordRun> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<ChordRun> = Vec::new();
    let mut buf = String::new();
    let flush = |buf: &mut String, out: &mut Vec<ChordRun>| {
        if !buf.is_empty() {
            out.push(ChordRun::Text(std::mem::take(buf)));
        }
    };
    for (i, &c) in chars.iter().enumerate() {
        let prev = if i > 0 { Some(chars[i - 1]) } else { None };
        let next = chars.get(i + 1).copied();
        let after_letter = prev.is_some_and(|p| ('A'..='G').contains(&p));
        let before_digit = next.is_some_and(|n| n.is_ascii_digit());
        let glyph = match c {
            // Accidentals centred on the capitals; qualities raised like exponents.
            '♯' => Some((Glyph::CsymSharp, 1.0)),
            '♭' => Some((Glyph::CsymFlat, 0.9)),
            '♮' => Some((Glyph::CsymNatural, 1.0)),
            '#' if after_letter || before_digit => Some((Glyph::CsymSharp, 1.0)),
            'b' if after_letter || before_digit => Some((Glyph::CsymFlat, 0.9)),
            '°' => Some((Glyph::CsymDiminished, 1.35)),
            'ø' => Some((Glyph::CsymHalfDiminished, 1.35)),
            'Δ' => Some((Glyph::CsymMajorSeventh, 1.2)),
            _ => None,
        };
        match glyph {
            Some((g, raise)) => {
                flush(&mut buf, &mut out);
                out.push(ChordRun::Glyph(g, raise));
            }
            None => buf.push(c),
        }
    }
    flush(&mut buf, &mut out);
    out
}

impl<'a> Engraver<'a> {
    /// Octave lines (`pedal` false) or pedal marks over this system: an
    /// octave line is its sign and a dashed line to the last note, with a
    /// hook where it ends (above for 8va/15ma, below for 8vb/15mb); a pedal
    /// is Ped. under its first note and the release sign at its end.
    pub(super) fn draw_lines(&mut self, pedal: bool) {
        let (r0, r1) = self.range;
        for (pi, part) in self.score.parts.iter().enumerate() {
            // (A pedal released at the system's first moment draws its "*" there.)
            for l in part.lines.iter().filter(|l| (l.kind == LineKind::Pedal) == pedal && l.from < r1 && (l.to > r0 || (l.kind == LineKind::Pedal && l.to == r0 && r0 > Frac::ZERO))) {
                let notes: Vec<&Note> = self.notes.iter().filter(|n| n.part == pi && n.start >= l.from && n.start < l.to && !n.whole_bar).collect();
                let starts = l.from >= r0;
                let ends = l.to <= r1;
                let x0 = if starts { self.col_x(l.from) } else { self.ms.first().map(|m| m.x0).unwrap_or(self.left) };
                let last_note = notes.iter().map(|n| n.x + HEAD_W).fold(x0 + HEAD_W, f32::max);
                let x1 = if ends { last_note } else { self.ms.last().map(|m| m.x1).unwrap_or(x0) };
                let id = l.id;
                match l.kind {
                    // Drawn in place of the bars' rests (see `draw_notes`).
                    LineKind::BarRepeat(_) | LineKind::Slash => {}
                    LineKind::Pedal => {
                        // LilyPond's SustainPedal: each event's sign ("Ped."
                        // as `pedal.Ped` and `pedal..`, "*", or "*Ped." where
                        // one pedal ends as the next starts), its glyphs
                        // joined edge to edge (`Sustain_pedal::print`) and
                        // centred on its moment's column (`self-alignment-X`
                        // CENTER, `aligned-on-x-parent`). Each pedal's signs
                        // are a SustainPedalLineSpanner of their own: one
                        // height for its "Ped." (or "*Ped.") and its "*".
                        let pedals = || part.lines.iter().filter(|o| o.kind == LineKind::Pedal);
                        let last_system = self.ms.last().is_some_and(|m| m.last);
                        let base = self.font.bbox(Glyph::PedalPed).ne.1;
                        let mut items = Vec::new();
                        let mut sign = |glyphs: &[Glyph], at: f32| {
                            let w: f32 = glyphs.iter().map(|&g| self.font.bbox(g).ne.0).sum();
                            let mut x = at - w / 2.0;
                            for &g in glyphs {
                                items.push(Item::glyph(g, x, base, id));
                                x += self.font.bbox(g).ne.0;
                            }
                        };
                        if starts {
                            let glyphs: &[Glyph] = if pedals().any(|o| o.to == l.from) { &[Glyph::PedalUp, Glyph::PedalPed, Glyph::PedalDot] } else { &[Glyph::PedalPed, Glyph::PedalDot] };
                            sign(glyphs, self.col_x(l.from));
                        }
                        // Released here, by a "*" of its own unless the next
                        // pedal's "*Ped." takes its place.
                        let here = l.to < r1 || (l.to == r1 && last_system);
                        if here && !(l.to < r1 && pedals().any(|o| o.from == l.to)) {
                            let at = if l.to >= r1 { self.bar_x(l.to) } else { self.col_x(l.to) };
                            sign(&[Glyph::PedalUp], at);
                        }
                        let _ = last_note;
                        // SustainPedalLineSpanner: `staff-padding` 1.2 below
                        // the staff, `padding` 1.2 below its support (the
                        // music under the whole spanner, here as far as
                        // this system takes it).
                        let span_end = if l.to < r1 { self.col_x(l.to) } else { x1 };
                        let below = {
                            let down = &self.sky[pi].pair().down;
                            let mut lo = f32::NEG_INFINITY;
                            let mut x = x0;
                            while x <= span_end {
                                lo = lo.max(down.height(x as f64) as f32);
                                x += 0.25;
                            }
                            lo
                        };
                        let gap = 1.2 + (below - (self.top(pi) + 4.0)).max(0.0);
                        let mut o = Outside::new(pi, priority::PEDAL, false, 0.0);
                        o.items = self.side(pi, false, gap, items);
                        self.outside(o);
                    }
                    LineKind::Cue if part.audio => {
                        // An audio clip: its file's name in bold in a box
                        // above the line, then a heavy line along the
                        // staff's line to where it ends, with a stroke there.
                        let Some(t) = part.texts.iter().find(|t| t.id == id) else { continue };
                        let x0 = if starts { self.col_x(l.from) } else { x0 };
                        let x1 = if ends { self.col_x(l.to.min(r1)).max(x0 + 1.0) } else { self.ms.last().map(|m| m.x1).unwrap_or(x0) };
                        let mid = self.top(pi) + 2.0;
                        if starts {
                            let w = text_width(&t.text, TEXT_SIZE, true);
                            let (pad, h) = (0.5, 0.72 * TEXT_SIZE);
                            let (bx0, bx1, by1) = (x0, x0 + w + 2.0 * pad, mid - 0.5);
                            let by0 = by1 - h - 2.0 * pad;
                            let base = by1 - pad - 0.12 * TEXT_SIZE;
                            self.place(pi, Item::Text { text: t.text.clone(), at: pt(bx0 + pad, base), size: TEXT_SIZE, italic: false, bold: true, anchor: 0, id, angle: 0.0 });
                            let bw = 0.12;
                            for (a, b, c, d) in [(bx0, by0, bx1, by0), (bx1, by0, bx1, by1), (bx1, by1, bx0, by1), (bx0, by1, bx0, by0)] {
                                self.place(pi, Item::line(a, b, c, d, bw, id));
                            }
                            self.place(pi, Item::line(x0, by1, x0, mid + 1.0, bw, id));
                        }
                        self.place(pi, Item::line(x0, mid, x1, mid, 0.4, id));
                        if ends {
                            self.place(pi, Item::line(x1, mid - 1.0, x1, mid + 1.0, 0.12, id));
                        }
                    }
                    LineKind::Cue => {
                        // The clip's name, then a line to its end, hooked down.
                        let Some(t) = part.texts.iter().find(|t| t.id == id) else { continue };
                        let x0 = if starts { self.col_x(l.from) } else { x0 };
                        let x1 = if ends { self.col_x(l.to.min(r1)).max(x0 + 1.0) } else { x1 };
                        let w = if starts { text_width(&t.text, TEXT_SIZE, false) } else { 0.0 };
                        // A TextSpanner: staff-padding 0.8 above the staff.
                        let base = 0.0;
                        let mut items = Vec::new();
                        if starts {
                            items.push(Item::Text { text: t.text.clone(), at: pt(x0, base), size: TEXT_SIZE, italic: false, bold: false, anchor: 0, id, angle: 0.0 });
                        }
                        let ly = base - 0.3 * TEXT_SIZE;
                        let from = x0 + w + if starts { 0.4 } else { 0.0 };
                        if from < x1 {
                            items.push(Item::line(from, ly, x1, ly, 0.12, id));
                        }
                        if ends {
                            items.push(Item::line(x1, ly, x1, ly + 0.9, 0.12, id));
                        }
                        let mut o = Outside::new(pi, priority::TEXT_SPANNER, true, 0.0);
                        o.items = self.side(pi, true, 0.8, items);
                        self.outside(o);
                    }
                    LineKind::Trill => {
                        // "tr" over its first note, then a wavy line to the
                        // last (before the next note when it ends).
                        let b = self.font.bbox(Glyph::Trill);
                        let wb = self.font.bbox(Glyph::WiggleTrill);
                        let end = if ends { self.col_x(l.to.min(r1)) - 0.6 } else { x1 };
                        let x1 = end.max(last_note);
                        // TrillSpanner: staff-padding 1.0 above the staff.
                        let y = b.sw.1;
                        let sx = x0 + HEAD_W / 2.0 - b.width() / 2.0;
                        let mut items = Vec::new();
                        if starts {
                            items.push(Item::glyph(Glyph::Trill, sx, y, id));
                        }
                        let w = wb.width().max(0.3);
                        let mut x = if starts { sx + b.width() + 0.2 } else { x0 };
                        let wy = y - b.ne.1 / 2.0;
                        while x + w <= x1 + 1e-3 {
                            items.push(Item::glyph(Glyph::WiggleTrill, x, wy, id));
                            x += w;
                        }
                        let mut o = Outside::new(pi, priority::TRILL, true, 0.0);
                        o.items = self.side(pi, true, 1.0, items);
                        self.outside(o);
                    }
                    LineKind::Octave(k) => {
                        let above = k > 0;
                        let g = match k {
                            1 => Glyph::Ottava,
                            -1 => Glyph::OttavaBassa,
                            2 => Glyph::Quindicesima,
                            _ => Glyph::QuindicesimaBassa,
                        };
                        let b = self.font.bbox(g);
                        // `Ottava_bracket::print`: from the heads' left edge
                        // less `shorten-pair` (−0.8 . −0.6) to the last heads'
                        // right edge; the sign, then the bracket from 0.3 past
                        // it, on the sign's middle; `edge-height` (0 . 0.8)
                        // towards the staff; dashed (`dash-fraction` 0.3,
                        // `dash-period` 1), line-thickness 0.1.
                        let y = 0.0;
                        let left = if starts { x0 - 0.8 } else { x0 };
                        let right = if ends { x1 + 0.6 } else { x1 };
                        let text = if starts { b.width() + 0.3 } else { 0.0 };
                        let left = left.min(right - text - 0.3); // minimum-length
                        let mut items = Vec::new();
                        if starts {
                            items.push(Item::glyph(g, left, y, id));
                        }
                        let ly = y - (b.ne.1 + b.sw.1) / 2.0;
                        let t = self.font.defaults.staff_line_thickness;
                        // `Line_interface::line`: dashes begin and end the line.
                        let dashed = |items: &mut Vec<Item>, (ax, ay): (f32, f32), (bx, by): (f32, f32)| {
                            let len = ((bx - ax).powi(2) + (by - ay).powi(2)).sqrt();
                            if len <= 0.0 {
                                return;
                            }
                            let (fraction, mut period) = (0.3f32, 1.0f32);
                            let n = ((len - period * fraction) / period).round_ties_even().max(0.0);
                            if n > 0.0 {
                                period = len / (fraction + n);
                            }
                            let on = fraction * period;
                            let mut d = 0.0;
                            while d < len - 1e-4 {
                                let e = (d + on).min(len);
                                let (u, v) = (d / len, e / len);
                                items.push(Item::line(ax + (bx - ax) * u, ay + (by - ay) * u, ax + (bx - ax) * v, ay + (by - ay) * v, t, id));
                                d += period;
                            }
                        };
                        let bl = left + text;
                        if right > bl + 0.001 {
                            dashed(&mut items, (bl, ly), (right, ly));
                            if ends {
                                let hook = if above { 0.8 } else { -0.8 };
                                dashed(&mut items, (right, ly), (right, ly + hook));
                            }
                        }
                        let mut o = Outside::new(pi, priority::OTTAVA, above, 0.0);
                        o.items = self.side(pi, above, 2.0, items);
                        self.outside(o);
                    }
                }
            }
        }
    }

    /// Technique text above (`above`), expression text below, in italics.
    pub(super) fn draw_texts(&mut self, above: bool) {
        for (pi, part) in self.score.parts.iter().enumerate() {
            // A cue's text is drawn with its line.
            let cued = |id: u64| part.lines.iter().any(|l| l.kind == LineKind::Cue && l.id == id);
            let (r0, r1) = self.range;
            for t in part.texts.iter().filter(|t| t.technique == above && t.at >= r0 && t.at < r1 && !cued(t.id)) {
                let x = self.col_x(t.at);
                let st = if above { self.opt.text.technique } else { self.opt.text.expression };
                let size = TEXT_SIZE * st.scale;
                let w = text_width(&t.text, size, st.bold);
                let _ = w;
                // TextScript: staff-padding 0.5 from the staff, then
                // stacked (outside-staff-horizontal-padding 0.2).
                let item = Item::Text { text: t.text.clone(), at: pt(x, 0.0), size, italic: st.italic, bold: st.bold, anchor: 0, id: t.id, angle: 0.0 };
                let mut o = Outside::new(pi, priority::TEXT, above, 0.2);
                o.items = self.side(pi, above, 0.5, vec![item]);
                self.outside(o);
            }
        }
    }

    /// Chord symbols: text with Bravura's chord-symbol accidentals and
    /// qualities, on a common baseline above each staff of the system.
    pub(super) fn draw_chord_symbols(&mut self) {
        for pi in 0..self.score.parts.len() {
            let chords: Vec<_> = self.score.parts[pi].chords.iter().filter(|c| c.at >= self.range.0 && c.at < self.range.1 && c.kind.is_chord()).cloned().collect();
            if chords.is_empty() {
                continue;
            }
            // Fret diagrams (from the chord's name) stand between the
            // names and the staff.
            let shapes: Vec<Option<[i8; 6]>> = chords.iter().map(|c| if c.kind == SymbolKind::Fret { symbols::fret_shape(&c.text) } else { None }).collect();
            let diagram = shapes.iter().any(Option::is_some);
            let runs: Vec<(f32, Vec<ChordRun>, u64)> = chords.iter().map(|c| (self.col_x(c.at), chord_runs(&symbols::chord_name(&c.text)), c.id)).collect();
            let width = |r: &[ChordRun]| r.iter().map(|x| self.chord_run_width(x)).sum::<f32>();
            let reach = |x: f32, w: f32| if diagram { (x - 0.6, x + w.max(symbols::FRET_W) + 0.6) } else { (x, x + w) };
            let top = runs.iter().map(|(x, r, _)| {
                let (a, b) = reach(*x, width(r));
                self.sky[pi].top_over(a, b)
            }).fold(self.top(pi), f32::min);
            let y = if diagram { top - 1.0 - symbols::FRET_H - 1.1 } else { top - 0.8 };
            for ((x, _, id), shape) in runs.iter().zip(&shapes) {
                if let Some(s) = shape {
                    self.draw_fret_diagram(pi, *x, top - 1.0 - symbols::FRET_H, s, *id);
                }
            }
            for (x0, r, id) in runs {
                let mut x = x0;
                for run in r {
                    let w = self.chord_run_width(&run);
                    let item = match run {
                        ChordRun::Text(t) => Item::Text { text: t, at: pt(x, y), size: CHORD_SIZE * self.opt.text.chords.scale, italic: self.opt.text.chords.italic, bold: self.opt.text.chords.bold, anchor: 0, id, angle: 0.0 },
                        ChordRun::Glyph(g, centre) => {
                            // The glyph's box centred `centre` above the baseline.
                            let b = self.font.bbox(g);
                            let cy = (b.sw.1 + b.ne.1) / 2.0 * CHORD_GLYPH_SCALE;
                            Item::Glyph { glyph: g.codepoint(), at: pt(x + 0.05 - b.sw.0 * CHORD_GLYPH_SCALE, y - centre + cy), scale: CHORD_GLYPH_SCALE, id }
                        }
                    };
                    self.place(pi, item);
                    x += w;
                }
            }
        }
    }

    pub(super) fn chord_run_width(&self, r: &ChordRun) -> f32 {
        match r {
            ChordRun::Text(t) => text_width(t, CHORD_SIZE, false),
            ChordRun::Glyph(g, _) => self.width(*g) * CHORD_GLYPH_SCALE + 0.15,
        }
    }

    /// Lyrics: one line per verse under each staff, below everything drawn
    /// so far in the system; syllables centred under their notes, hyphens
    /// centred between the syllables of a word, extenders through melismas.
    pub(super) fn draw_lyrics(&mut self) {
        for pi in 0..self.score.parts.len() {
            let idx: Vec<usize> = (0..self.notes.len()).filter(|&i| self.notes[i].part == pi && !self.notes[i].lyrics.is_empty()).collect();
            let Some(verses) = idx.iter().flat_map(|&i| self.notes[i].lyrics.iter().map(|l| l.verse)).max() else { continue };
            // Each verse a line of its own below the staff, as LilyPond's
            // Lyrics VerticalAxisGroup: its baseline `basic-distance` 5.5
            // below the staff's centre, or lower to keep `padding` 0.5
            // between the staff's skyline and its glyphs
            // (nonstaff-relatedstaff-spacing); each next verse at least
            // `minimum-distance` 2.8 lower and `padding` 0.2 clear of the
            // one above (nonstaff-nonstaff-spacing). Skylines from the
            // glyphs' outlines, `skyline-horizontal-padding` 0.1.
            let st = self.opt.text.lyrics;
            let size = LYRIC_SIZE * st.scale;
            // A verse's skylines with its baseline at y 0.
            let line = |v: u8| -> crate::shape::SkyPair {
                let pairs = idx
                    .iter()
                    .filter_map(|&i| self.notes[i].lyrics.iter().find(|l| l.verse == v).map(|l| (i, l)))
                    .map(|(i, l)| {
                        let w = text_width(&l.text, size, st.bold);
                        let left = self.lyric_left(&self.notes[i], l, w);
                        let item = Item::Text { text: l.text.clone(), at: pt(left, 0.0), size, italic: st.italic, bold: st.bold, anchor: 0, id: 0, angle: 0.0 };
                        crate::shape::item_pair(&item, self.font)
                    })
                    .collect();
                crate::shape::SkyPair::merge_all(pairs)
            };
            let staff = self.sky[pi].pair();
            let mut ys: Vec<f32> = Vec::new();
            let mut above: Option<crate::shape::SkyPair> = None;
            for v in 1..=verses {
                let mut g = line(v);
                let y = match &above {
                    None => (g.up.distance(&staff.down, 0.1) + 0.5).max((self.top(pi) + 2.0 + 5.5) as f64) as f32,
                    Some(a) => {
                        let prev = *ys.last().unwrap_or(&0.0) as f64;
                        (g.up.distance(&a.down, 0.1) + 0.2).max(prev + 2.8) as f32
                    }
                };
                ys.push(y);
                g.translate(0.0, y as f64);
                above = Some(g);
            }
            let mut boxes = Vec::new();
            for v in 1..=verses {
                let y = ys[v as usize - 1];
                let mut syl: Vec<(usize, corinzia_score::score::Lyric)> = idx.iter().filter_map(|&i| self.notes[i].lyrics.iter().find(|l| l.verse == v).map(|l| (i, l.clone()))).collect();
                syl.sort_by(|a, b| (self.notes[a.0].voice, self.notes[a.0].start).cmp(&(self.notes[b.0].voice, self.notes[b.0].start)));
                for (k, (i, l)) in syl.iter().enumerate() {
                    let n = &self.notes[*i];
                    let st = self.opt.text.lyrics;
                    let w = text_width(&l.text, LYRIC_SIZE * st.scale, st.bold);
                    let left = self.lyric_left(n, l, w);
                    let right = left + w;
                    let item = Item::Text { text: l.text.clone(), at: pt(left + w / 2.0, y), size: LYRIC_SIZE * st.scale, italic: st.italic, bold: st.bold, anchor: 1, id: ids::lyric(n.id, l.verse), angle: 0.0 };
                    boxes.push(item.bounds(self.font));
                    let pair = crate::shape::item_pair(&item, self.font);
                    match &mut self.sky[pi].lyrics {
                        Some(l) => l.merge(&pair),
                        None => self.sky[pi].lyrics = Some(pair.clone()),
                    }
                    self.sky[pi].add_pair(pair);
                    self.out.items.push(item);
                    let next = syl.get(k + 1).filter(|(j, _)| self.notes[*j].voice == n.voice);
                    let next_left = next.map(|(j, nl)| self.lyric_left(&self.notes[*j], nl, text_width(&nl.text, LYRIC_SIZE * self.opt.text.lyrics.scale, self.opt.text.lyrics.bold)));
                    if l.hyphen {
                        // LilyPond's `Lyric_hyphen::print`: dashes every
                        // dash-period, centred in the gap; shortened down to
                        // minimum-length in a narrow gap, left out where even
                        // that does not fit, except at the end of the system
                        // (the word goes on in the next one).
                        // Broken over the system's end only when the word goes on
                        // (LilyPond draws no hyphen without a next syllable).
                        let broken = next_left.is_none();
                        let goes_on = self.score.parts[pi].voices.iter().filter(|vo| vo.index == n.voice).flat_map(|vo| &vo.events).any(|e| e.start >= self.range.1 && e.lyrics.iter().any(|x| x.verse == l.verse));
                        if broken && !goes_on {
                            continue;
                        }
                        let end = next_left.unwrap_or_else(|| self.ms.last().map_or(right + 1.0, |m| m.x1));
                        let len = end - right;
                        let count = ((len / HYPHEN_PERIOD - 0.5).ceil() as i32).max(1);
                        let mut dash = HYPHEN_LENGTH;
                        if len < dash + 2.0 * HYPHEN_PADDING && !broken {
                            dash = (len - 2.0 * HYPHEN_PADDING).max(HYPHEN_MIN_LENGTH);
                        }
                        let left = len - dash - (count - 1) as f32 * HYPHEN_PERIOD;
                        if left < 0.0 && !broken {
                            continue;
                        }
                        let th = HYPHEN_THICKNESS * self.font.defaults.staff_line_thickness;
                        // `height` scaled by the hyphen's font-size 1 (2^(1/6)).
                        let hy = y - HYPHEN_HEIGHT * 2f32.powf(1.0 / 6.0) - th / 2.0;
                        for i in 0..count {
                            let x = right + i as f32 * HYPHEN_PERIOD + left.max(0.0) / 2.0;
                            self.out.items.push(Item::line(x, hy, x + dash, hy, th, ids::lyric(n.id, l.verse)));
                        }
                    } else if l.extend {
                        // Through the following notes of the voice up to the next syllable.
                        let until = next.map(|(j, _)| self.notes[*j].start).unwrap_or(self.range.1);
                        let last = self.notes.iter().filter(|o| o.part == pi && o.voice == n.voice && !o.rest && o.start > n.start && o.start < until).map(|o| o.x + HEAD_W).fold(n.x + HEAD_W, f32::max);
                        if last > right + 0.5 {
                            self.out.items.push(Item::line(right + 0.25, y + 0.15, last, y + 0.15, 0.12, 0));
                        }
                    }
                }
            }
            for b in boxes {
                self.sky[pi].add(b);
            }
        }
    }

    /// Above the top staff: volta brackets, rehearsal marks, tempo marks.
    pub(super) fn draw_tempo_marks_endings(&mut self) {
        if self.sky.is_empty() {
            return;
        }
        let d = self.font.defaults;
        // Endings.
        let (r0, r1) = self.range;
        let mut spanner: Option<(_, Vec<Item>)> = None;
        let mut endings = self.score.endings.clone();
        endings.sort_by_key(|e| e.from);
        for e in endings {
            if e.to <= r0 || e.from >= r1 {
                continue;
            }
            let starts_here = e.from >= r0;
            // `ly:volta-bracket::calc-shorten-pair`: the bracket's outer
            // edges flush with the barlines' facing edges (half its 1.6
            // line-thickness in from them); after a line's prefatory matter
            // its start as LilyPond's ad-hoc 1 further out; ends at the line's end
            // as the bar's.
            let half = d.repeat_ending_line_thickness / 2.0;
            let bar_index = |t: Frac| self.ms.iter().position(|m| m.start == t).filter(|&i| i > 0);
            let x0 = match bar_index(e.from).filter(|_| starts_here) {
                Some(i) => self.bar_x(e.from) + self.bar_extent(i - 1).1 + half,
                // At a line's start: from the end of the prefatory matter.
                None => self.ms.first().map_or(self.left, |m| m.x0),
            };
            let x1 = match bar_index(e.to).filter(|_| e.to < r1) {
                Some(i) => self.bar_x(e.to) - self.bar_extent(i - 1).0 + half,
                None => self.bar_x(e.to.min(r1)) - half,
            };
            if x1 <= x0 {
                continue;
            }
            let label: Vec<String> = e.numbers.iter().map(|n| format!("{n}.")).collect();
            let label = label.join(", ");
            let lw = text_width(&label, lily_text_size(-2.0), false);
            // The line clears everything under it; the label (hanging below the
            // line at the start) clears what is under the label.
            let _ = lw;
            // VoltaBracketSpanner: padding 1 above the staff, then stacked.
            let y = 0.0;
            let mut items = Vec::new();
            let w = d.repeat_ending_line_thickness;
            let closed = e.to <= r1 && self.score.barlines.iter().any(|b| b.at == e.to && matches!(b.kind, BarKind::RepeatEnd | BarKind::RepeatBoth));
            if starts_here {
                items.push(Item::line(x0, y + 2.0, x0, y, w, 0));
            }
            items.push(Item::line(x0, y, x1, y, w, 0));
            if closed {
                items.push(Item::line(x1, y, x1, y + 2.0, w, 0));
            }
            if starts_here {
                // `volta-number-offset` (1.0 . −0.5): the number's top half a
                // space under the line, 1 in from the bracket's left edge.
                let t = Item::Text { text: label, at: pt(x0 - half + 1.0, y), size: lily_text_size(-2.0), italic: false, bold: false, anchor: 0, id: 0, angle: 0.0 };
                let top = t.bounds(self.font)[1];
                items.push(t.translated(0.0, y + 0.5 - top));
            }
            // Consecutive brackets share one VoltaBracketSpanner
            // (`volta-engraver.cc`), placed as a whole.
            match spanner.as_mut() {
                Some((end, its)) if *end == e.from => {
                    its.extend(items);
                    *end = e.to;
                }
                _ => {
                    if let Some((_, its)) = spanner.take() {
                        let mut o = Outside::new(0, priority::VOLTA, true, 0.0);
                        o.items = self.side(0, true, 1.0, its);
                        self.outside(o);
                    }
                    spanner = Some((e.to, items));
                }
            }
        }
        if let Some((_, its)) = spanner.take() {
            let mut o = Outside::new(0, priority::VOLTA, true, 0.0);
            o.items = self.side(0, true, 1.0, its);
            self.outside(o);
        }
        // Rehearsal marks: boxed letters at their barline.
        let mut marks = self.score.marks.clone();
        marks.sort();
        self.draw_bar_numbers();
        for (k, at) in marks.iter().enumerate().filter(|(_, at)| **at >= r0 && **at < r1) {
            let letter: String = std::iter::repeat_n((b'A' + (k % 26) as u8) as char, k / 26 + 1).collect();
            let size = lily_text_size(2.0); // RehearsalMark font-size 2
            let w = text_width(&letter, size, true);
            // (Opening a line: after the key signature, as LilyPond sets it.)
            let x = if *at == r0 { self.line_start_mark_x() + w / 2.0 + 0.4 } else { self.bar_x(*at) };
            // LilyPond's `format-mark-box-letters` (`\box`, `box-stencil`):
            // `box-padding` 0.2 (scaled by the font size) round the
            // letters, then a frame a line thickness wide outside it.
            let pad = 0.2 * 2f32.powf(2.0 / 6.0);
            let t = self.font.defaults.staff_line_thickness;
            let (bx0, bx1) = (x - w / 2.0 - pad - t, x + w / 2.0 + pad + t);
            // RehearsalMark: padding 0.8 above the staff, then stacked
            // (outside-staff-horizontal-padding 0.2).
            let base = 0.0;
            let (bottom, top) = (base + pad + t, base - 0.72 * size - pad - t);
            let mut items = Vec::new();
            let h = t / 2.0;
            for (a, b) in [((bx0, top + h), (bx1, top + h)), ((bx1 - h, top), (bx1 - h, bottom)), ((bx1, bottom - h), (bx0, bottom - h)), ((bx0 + h, bottom), (bx0 + h, top))] {
                items.push(Item::line(a.0, a.1, b.0, b.1, t, 0));
            }
            items.push(Item::Text { text: letter, at: pt(x, base), size, italic: false, bold: true, anchor: 1, id: 0, angle: 0.0 });
            let mut o = Outside::new(0, priority::REHEARSAL, true, 0.2);
            o.items = self.side(0, true, 0.8, items);
            self.outside(o);
        }
        // Navigation: the segno and coda signs over their barline; Fine,
        // "To Coda" and the jumps in italics, ending at their barline.
        for n in self.score.navigation.clone() {
            let here = if n.kind.at_bar_start() { n.at >= r0 && n.at < r1 } else { n.at > r0 && n.at <= r1 };
            if !here {
                continue;
            }
            let x = self.bar_x(n.at);
            match n.kind {
                Nav::Segno | Nav::Coda => {
                    // The font's own sign, centred on the barline, or on
                    // the middle of ":|.|:".
                    let g = if n.kind == Nav::Segno { Glyph::Segno } else { Glyph::Coda };
                    let b = self.font.bbox(g);
                    let (w, sw) = (b.width(), b.sw.1);
                    let d = self.font.defaults;
                    let repeat = self.score.barlines.iter().any(|b| b.at == n.at && b.kind == BarKind::RepeatBoth) && n.at > r0;
                    let centre = if repeat { x + (d.barline_separation + d.repeat_barline_dot_separation + self.font.bbox(Glyph::RepeatDot).width()) / 2.0 } else { x };
                    let x0 = centre - w / 2.0;
                    // SegnoMark: padding 0.8; CodaMark: padding 0.4,
                    // outside-staff-padding 0.4; both horizontal padding 0.2.
                    let coda = n.kind == Nav::Coda;
                    let mut o = Outside::new(0, priority::SEGNO_CODA, true, 0.2);
                    if coda {
                        o = o.with_padding(0.4);
                    }
                    o.items = self.side(0, true, if coda { 0.4 } else { 0.8 }, vec![Item::glyph(g, x0, sw, n.id)]);
                    self.outside(o);
                }
                k => {
                    let text = k.text();
                    let w = text_width(text, TEXT_SIZE, false);
                    // `\markup { "To Coda" \musicglyph "scripts.coda" }`:
                    // the sign at the music font's size (TextMark font-size 0),
                    // `word-space` 0.6 after the words, on their baseline.
                    const SIGN: f32 = 1.0;
                    let coda = if k == Nav::ToCoda { self.font.bbox(Glyph::Coda) } else { Default::default() };
                    let cw = if k == Nav::ToCoda { coda.width() * SIGN + 0.6 } else { 0.0 };
                    let x1 = x - 0.2;
                    let x0 = x1 - w - cw;
                    // JumpScript: padding 0.8, horizontal padding 0.2 (above,
                    // where LilyPond's default is below).
                    let y = 0.0;
                    let mut items = vec![Item::Text { text: text.into(), at: pt(x0, y), size: TEXT_SIZE, italic: true, bold: false, anchor: 0, id: n.id, angle: 0.0 }];
                    if k == Nav::ToCoda {
                        let yg = y;
                        items.push(Item::glyph_scaled(Glyph::Coda, x1 - coda.width() * SIGN, yg, SIGN, n.id));
                    }
                    let mut o = Outside::new(0, priority::JUMP, true, 0.2);
                    o.items = self.side(0, true, 0.8, items);
                    self.outside(o);
                }
            }
        }
        // Tempo marks: words (bold) and a metronome mark.
        let mut tempo = self.score.tempo.clone();
        tempo.sort_by_key(|a| a.at);
        for (k, t) in tempo.clone().into_iter().enumerate() {
            // A gradual change in words (rit., accel.): the words in
            // italics, then a dashed line to where it arrives (the next
            // mark), carried on over systems.
            if t.ramp && gradual_words(&t.text) {
                let to = tempo.get(k + 1).map_or(r1, |n| n.at);
                if to > r0 && t.at < r1 && !t.hidden {
                    self.draw_gradual(&t, to);
                }
                continue;
            }
            if t.at < r0 || t.at >= r1 {
                continue;
            }
            if t.hidden {
                // Hidden by hand: a small sign on screen only (found again
                // by it), no room taken.
                let x = if t.at == Frac::ZERO { self.left + 1.0 } else { self.col_x(t.at) - 0.5 };
                self.out.signposts.push(Item::glyph_scaled(Glyph::MetNoteQuarterUp, x, self.top(0) - 1.2, 0.45, t.id));
                continue;
            }
            // Every tempo event is printed, as LilyPond's
            // Metronome_mark_engraver prints each `\tempo`.
            let bpm = t.bpm.round() as i64;
            // Where it stands (Metronome_mark_engraver,
            // self-aligned-on-breakable, self-alignment-X LEFT): its left
            // edge over a time signature's at this moment (Gardner Read),
            // else over the moment's musical column.
            let mut x = self.metronome_x(t.at);
            // The markup (metronome-markup, translation-functions.scm):
            // concat of the words in bold, " (", the note \smaller (font
            // size -1) aligned by its bottom on the baseline, " = ", the
            // count and ")"; without words just note, " = " and count.
            let words = t.text.clone();
            let open = if words.is_empty() { String::new() } else { " (".to_string() };
            let tail = format!(" = {bpm}{}", if words.is_empty() { "" } else { ")" });
            let y = 0.0;
            let mut items = Vec::new();
            if !words.is_empty() {
                let st = self.opt.text.tempo;
                let item = Item::Text { text: words.clone(), at: pt(x, y), size: TEMPO_SIZE * st.scale, italic: st.italic, bold: st.bold, anchor: 0, id: t.id, angle: 0.0 };
                x += text_width(&words, TEMPO_SIZE * st.scale, st.bold);
                items.push(item);
                let item = Item::Text { text: open.clone(), at: pt(x, y), size: TEMPO_SIZE, italic: false, bold: false, anchor: 0, id: t.id, angle: 0.0 };
                x += text_width(&open, TEMPO_SIZE, false);
                items.push(item);
            }
            x += self.metronome_note(x, y, t.id, &mut items);
            items.push(Item::Text { text: tail, at: pt(x, y), size: TEMPO_SIZE, italic: false, bold: false, anchor: 0, id: t.id, angle: 0.0 });
            let mut o = Outside::new(0, priority::METRONOME, true, 0.2);
            o.items = self.side(0, true, 0.8, items);
            self.outside(o);
        }
    }

    /// A metronome mark's x: the left edge of the time signature shown at
    /// `at`, if any (its break alignment), else the musical column at `at`
    /// (Metronome_mark_engraver::stop_translation_timestep).
    fn metronome_x(&self, at: Frac) -> f32 {
        if let Some(mi) = self.ms.iter().position(|m| m.start == at && m.show_time) {
            let bar_x = if mi == 0 { self.left } else { self.ms[mi - 1].x1 };
            return self.prefatory(mi, bar_x).time;
        }
        self.col_x(at)
    }

    /// The quarter note of a metronome mark (note-by-number, log 2, UP, at
    /// font size -1): a black head, a stem 3 sizes long of thickness 0.13
    /// on its stem-attachment point, the whole aligned by its bottom on the
    /// baseline `y` (general-align Y DOWN). Returns its width.
    fn metronome_note(&self, x: f32, y: f32, id: u64, items: &mut Vec<Item>) -> f32 {
        let s = 2f32.powf(-1.0 / 6.0); // magstep -1
        let head = self.font.bbox(Glyph::NoteheadBlack);
        let cy = y + head.sw.1 * s; // head centre: its bottom on the baseline
        let hx = x - head.sw.0 * s;
        let a = self.font.anchor(Glyph::NoteheadBlack, "stemUpSE").unwrap_or((HEAD_W, 0.168));
        let st = 0.13 * s;
        let sx = hx + a.0 * s - st / 2.0;
        items.push(Item::glyph_scaled(Glyph::NoteheadBlack, hx, cy, s, id));
        items.push(Item::line(sx, cy - a.1 * s, sx, cy - 3.0 * s, st, id));
        (head.ne.0 - head.sw.0) * s
    }

    /// A syllable's left edge (LyricText, aligned-on-x-parent): centred
    /// on its note's heads (self-alignment-X CENTER, parent-alignment-X
    /// following it), but flush with their left edge when a melisma
    /// follows (Lyric_engraver: lyricMelismaAlignment LEFT).
    fn lyric_left(&self, n: &Note, l: &corinzia_score::score::Lyric, w: f32) -> f32 {
        if l.extend {
            let b = self.font.bbox(n.head_glyph());
            let s = if n.art & art::CUE != 0 { CUE_SCALE } else { 1.0 };
            n.x + b.sw.0 * s
        } else {
            self.head_mid(n) - w / 2.0
        }
    }

    /// A gradual tempo change in words over this system: "rit." (in
    /// italics, where it starts) and a dashed line to where it arrives.
    fn draw_gradual(&mut self, t: &corinzia_score::score::Tempo, to: Frac) {
        let (r0, r1) = self.range;
        let starts = t.at >= r0;
        let ends = to <= r1;
        let x0 = if starts { if t.at == Frac::ZERO { self.left + 1.0 } else { self.col_x(t.at) - 0.5 } } else { self.ms.first().map(|m| m.x0).unwrap_or(self.left) };
        let x1 = if ends { self.col_x(to) - 0.8 } else { self.ms.last().map(|m| m.x1).unwrap_or(x0) };
        let w = if starts { text_width(&t.text, TEMPO_SIZE, false) } else { 0.0 };
        // A TextSpanner: staff-padding 0.8 above the staff, then stacked.
        let y = 0.0;
        let mut items = Vec::new();
        if starts {
            items.push(Item::Text { text: t.text.clone(), at: pt(x0, y), size: TEMPO_SIZE, italic: true, bold: false, anchor: 0, id: t.id, angle: 0.0 });
        }
        dashes(&mut items, x0 + w + if starts { 0.4 } else { 0.0 }, x1, y - 0.5, t.id);
        let mut o = Outside::new(0, priority::TEXT_SPANNER, true, 0.0);
        o.items = self.side(0, true, 0.8, items);
        self.outside(o);
    }
}

/// Words for a gradual change of tempo, drawn as a dashed line.
pub(super) fn gradual_words(text: &str) -> bool {
    let t = text.trim().to_lowercase();
    ["rit", "ritard", "ritardando", "rall", "rallentando", "accel", "accelerando", "allarg", "allargando", "string", "stringendo", "poco rit", "poco accel", "molto rit"].iter().any(|w| t.trim_end_matches('.') == *w)
}

/// A dashed line (dashes of 0.6, gaps of 0.4) from x0 to x1 at y.
pub(super) fn dashes(items: &mut Vec<Item>, x0: f32, x1: f32, y: f32, id: u64) {
    let mut x = x0;
    while x < x1 {
        let end = (x + 0.6).min(x1);
        items.push(Item::line(x, y, end, y, 0.12, id));
        x += 1.0;
    }
}

impl<'a> Engraver<'a> {
    /// LilyPond's side position against the staff alone: `items` moved
    /// as one so that their edge toward the staff is `gap` from it.
    pub(super) fn side(&self, part: usize, up: bool, gap: f32, items: Vec<Item>) -> Vec<Item> {
        let b: Vec<[f32; 4]> = items.iter().map(|i| i.bounds(self.font)).filter(|r| r.iter().all(|v| v.is_finite())).collect();
        if b.is_empty() {
            return items;
        }
        let dy = if up {
            self.top(part) - gap - b.iter().map(|r| r[3]).fold(f32::MIN, f32::max)
        } else {
            self.top(part) + 4.0 + gap - b.iter().map(|r| r[1]).fold(f32::MAX, f32::min)
        };
        items.into_iter().map(|i| i.translated(0.0, dy)).collect()
    }

    /// Bar numbers as the options ask: at a system's start ending at its
    /// left edge (or under the bottom staff), elsewhere from the barline;
    /// in a box if asked.
    fn draw_bar_numbers(&mut self) {
        let style = self.opt.bar_numbers;
        let bottom = self.score.parts.len().saturating_sub(1);
        for i in 0..self.ms.len() {
            let (n, x0) = (self.ms[i].number, self.ms[i].x0);
            let starts_system = i == 0;
            let shown = match style.show {
                BarNumbers::None => false,
                BarNumbers::Systems => starts_system && !self.first_system,
                BarNumbers::Every(k) => k > 0 && n > 1 && n % k as usize == 0,
                BarNumbers::All => n > 1,
            };
            if !shown {
                continue;
            }
            let text = n.to_string();
            let w = text_width(&text, BAR_NUMBER_SIZE, false);
            // `self-alignment-X` (break-alignment-list LEFT LEFT RIGHT)
            // on the left edge or the barline: a system's ends at the
            // line's left edge, the others start at their barline.
            let x = if starts_system { self.left - w } else if i > 0 { self.ms[i - 1].x1 } else { x0 };
            let pad = if style.boxed { 0.35 } else { 0.0 };
            let (part, y) = if style.below {
                let under = self.sky[bottom].bottom_over(x - pad, x + w + pad);
                (bottom, (under + 0.6 + pad + 0.72 * BAR_NUMBER_SIZE).max(self.top(bottom) + 5.5))
            } else {
                (0, 0.0)
            };
            let mut items = Vec::new();
            if style.boxed {
                let (a, b) = (x - pad, x + w + pad);
                let (t, u) = (y - 0.72 * BAR_NUMBER_SIZE - pad, y + 0.22 * BAR_NUMBER_SIZE + pad);
                for (x0, y0, x1, y1) in [(a, t, b, t), (b, t, b, u), (b, u, a, u), (a, u, a, t)] {
                    items.push(Item::line(x0, y0, x1, y1, 0.12, 0));
                }
            }
            items.push(Item::Text { text, at: pt(x, y), size: BAR_NUMBER_SIZE, italic: false, bold: false, anchor: 0, id: 0, angle: 0.0 });
            if style.below {
                for it in items {
                    self.place(part, it);
                }
            } else {
                // BarNumber: padding 1.0 above the staff, then stacked.
                let mut o = Outside::new(0, priority::BAR_NUMBER, true, 0.0);
                o.items = self.side(0, true, 1.0, items);
                self.outside(o);
            }
        }
    }
}
