//! Fretboard diagrams, figured bass, Roman numerals and harp pedal
//! diagrams: what they are made of (from the text typed), and their
//! engraving.

use super::*;

/// A fretboard diagram's width and height (staff spaces): six strings
/// half a space apart, four frets 0.65 apart.
pub const FRET_W: f32 = 2.5;
pub const FRET_H: f32 = 2.6;
const STRING_GAP: f32 = 0.5;
const FRET_GAP: f32 = 0.65;

pub use corinzia_score::symbols::{chord_name, figures, fret_shape, harp_pedals, roman};

impl<'a> Engraver<'a> {
    /// A fret diagram with its top at `top`, starting at `x`: strings
    /// and frets, the nut (or the first fret's number), dots, x and o.
    pub(super) fn draw_fret_diagram(&mut self, pi: usize, x: f32, top: f32, frets: &[i8; 6], id: u64) {
        let played: Vec<i8> = frets.iter().copied().filter(|f| *f > 0).collect();
        let hi = played.iter().copied().max().unwrap_or(1);
        let first = if hi <= 4 { 1 } else { played.iter().copied().min().unwrap_or(1) };
        let w = 5.0 * STRING_GAP;
        let bottom = top + 4.0 * FRET_GAP;
        let thin = 0.1;
        for s in 0..6 {
            let sx = x + s as f32 * STRING_GAP;
            self.place(pi, Item::line(sx, top, sx, bottom, thin, id));
        }
        for f in 0..=4 {
            let fy = top + f as f32 * FRET_GAP;
            let width = if f == 0 && first == 1 { 0.35 } else { thin };
            self.place(pi, Item::line(x - thin / 2.0, fy, x + w + thin / 2.0, fy, width, id));
        }
        if first > 1 {
            self.place(pi, Item::Text { text: format!("{first}fr"), at: pt(x + w + 0.35, top + FRET_GAP * 0.8), size: 1.3, italic: false, bold: false, anchor: 0, id, angle: 0.0 });
        }
        for (s, &f) in frets.iter().enumerate() {
            let sx = x + s as f32 * STRING_GAP;
            let (g, y) = match f {
                -1 => (Glyph::FretX, top - 0.45),
                0 => (Glyph::FretO, top - 0.45),
                f => (Glyph::FretDot, top + (f - first) as f32 * FRET_GAP + FRET_GAP / 2.0),
            };
            let b = self.font.bbox(g);
            let k = 0.75;
            self.place(pi, Item::glyph_scaled(g, sx - (b.sw.0 + b.ne.0) / 2.0 * k, y + (b.sw.1 + b.ne.1) / 2.0 * k, k, id));
        }
    }

    /// Figured bass and Roman numerals on common lines under each staff
    /// (figures nearer, numerals under them); harp pedal diagrams under
    /// the staff they belong to.
    pub(super) fn draw_symbols_below(&mut self) {
        for pi in 0..self.score.parts.len() {
            let syms: Vec<_> = self.score.parts[pi].chords.iter().filter(|c| c.at >= self.range.0 && c.at < self.range.1 && !c.kind.is_chord()).cloned().collect();
            if syms.is_empty() {
                continue;
            }
            let (x0, x1) = (self.left, self.ms.last().map(|m| m.x1).unwrap_or(self.left));
            let mut base = self.sky[pi].bottom_over(x0, x1).max(self.top(pi) + 4.0) + 0.6;
            const FIG: f32 = 1.7;
            // Figures, top down.
            let figs: Vec<_> = syms.iter().filter(|c| c.kind == SymbolKind::Figures).collect();
            if !figs.is_empty() {
                let depth = figs.iter().map(|c| figures(&c.text).len()).max().unwrap_or(1) as f32;
                for c in &figs {
                    let x = self.col_x(c.at) + HEAD_W / 2.0;
                    for (k, f) in figures(&c.text).iter().enumerate() {
                        let y = base + 0.72 * FIG + k as f32 * FIG * 1.05;
                        self.place(pi, Item::Text { text: f.clone(), at: pt(x, y), size: FIG, italic: false, bold: false, anchor: 1, id: c.id, angle: 0.0 });
                    }
                }
                base += depth * FIG * 1.05 + 0.5;
            }
            // Roman numerals: the numeral, its figures stacked after it.
            let romans: Vec<_> = syms.iter().filter(|c| c.kind == SymbolKind::Roman).collect();
            if !romans.is_empty() {
                const R: f32 = 2.1;
                let y = base + 0.72 * R;
                for c in &romans {
                    let (numeral, figs) = roman(&c.text);
                    let w = text_width(&numeral, R, false);
                    let x = self.col_x(c.at) + HEAD_W / 2.0 - w / 2.0;
                    self.place(pi, Item::Text { text: numeral, at: pt(x, y), size: R, italic: false, bold: false, anchor: 0, id: c.id, angle: 0.0 });
                    let n = figs.len() as f32;
                    for (k, f) in figs.iter().enumerate() {
                        // Stacked about the numeral's middle.
                        let fy = y - 0.72 * R / 2.0 - (n - 1.0) * 0.55 + k as f32 * 1.1 + 0.4;
                        self.place(pi, Item::Text { text: f.clone(), at: pt(x + w + 0.1, fy), size: 1.25, italic: false, bold: false, anchor: 0, id: c.id, angle: 0.0 });
                    }
                }
                base = y + 0.5;
            }
            // Harp pedals: D C B | E F G A.
            for c in syms.iter().filter(|c| c.kind == SymbolKind::Harp) {
                let Some(p) = harp_pedals(&c.text) else {
                    self.place(pi, Item::Text { text: c.text.clone(), at: pt(self.col_x(c.at), base + 1.6), size: 1.8, italic: false, bold: false, anchor: 0, id: c.id, angle: 0.0 });
                    continue;
                };
                let k = 0.8;
                let mut x = self.col_x(c.at);
                let y = base + 3.0 * k;
                for (i, s) in p.iter().enumerate() {
                    if i == 3 {
                        self.place(pi, Item::glyph_scaled(Glyph::HarpPedalDivider, x, y, k, c.id));
                        x += self.width(Glyph::HarpPedalDivider) * k;
                    }
                    let g = match s {
                        -1 => Glyph::HarpPedalRaised,
                        0 => Glyph::HarpPedalCentered,
                        _ => Glyph::HarpPedalLowered,
                    };
                    self.place(pi, Item::glyph_scaled(g, x, y, k, c.id));
                    x += self.width(g) * k;
                }
            }
        }
    }
}

