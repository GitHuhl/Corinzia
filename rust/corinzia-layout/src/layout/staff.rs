//! Staves and what stands on them: lines, clefs, keys and times, barlines,
//! bar numbers, instrument names, braces and brackets.

use super::*;

pub(super) const NAME_SIZE: f32 = super::text::lily_text_size(0.0); // InstrumentName

pub(super) const CLEF_CHANGE_SCALE: f32 = 0.8;
/// The Clef's `space-alist`: (staff-bar . (extra-space . 0.7)).
pub(super) const CLEF_BEFORE_BAR: f32 = 0.7;

/// Bar numbers at system starts (LilyPond's font-size -2).
pub(super) const BAR_NUMBER_SIZE: f32 = super::text::lily_text_size(-2.0); // BarNumber font-size -2

/// The brace before a grand staff (our own drawing, as wide as this).
pub(super) const BRACE_WIDTH: f32 = 1.3;

/// From the system's barline's centre to the brace: SystemStartBrace
/// `padding` 0.3 (`define-grobs.scm`, x-aligned-side) from the barline's
/// left edge, half its thickness (SystemStartBar `thickness` 1.6 line
/// thicknesses of 0.1) from its centre.
pub(super) const BRACE_GAP: f32 = 0.3 + 0.16 / 2.0;

/// A family's bracket: LilyPond's SystemStartBracket thickness, its gap to
/// the system's barline, and the room it takes with its serifs.
pub(super) const BRACKET_THICK: f32 = 0.45;

/// SystemStartBracket `padding` 0.8 from the system's barline (its left edge, half
/// its 0.16 left of the line's x).
pub(super) const BRACKET_GAP: f32 = 0.8 + 0.16 / 2.0;

pub(super) const BRACKET_ROOM: f32 = BRACKET_GAP + BRACKET_THICK;

/// Room left of the system's barline for braces and brackets.
pub(super) fn decoration_width(score: &Score) -> f32 {
    let brace = if score.parts.iter().any(|p| p.brace) { BRACE_WIDTH + BRACE_GAP } else { 0.0 };
    let bracket = if score.parts.iter().any(|p| p.group != 0) { BRACKET_ROOM } else { 0.0 };
    brace.max(bracket)
}

/// Barlines run on from staff `pi` to the next: a grand staff, or a family
/// under one bracket (LilyPond's StaffGroup span bars), through the words
/// under a staff with lyrics too; the spacing keeps the words clear of them
/// (`SpanBarStub`, see `Engraver::space`).
pub(super) fn joined_to_next(score: &Score, pi: usize) -> bool {
    let (Some(a), Some(b)) = (score.parts.get(pi), score.parts.get(pi + 1)) else { return false };
    a.brace || a.group != 0 && a.group == b.group
}

/// Staff `pi` has words under it that a span bar runs through.
pub(super) fn lyrics_crossed(score: &Score, pi: usize) -> bool {
    joined_to_next(score, pi) && score.parts[pi].voices.iter().any(|v| v.events.iter().any(|e| !e.lyrics.is_empty()))
}

/// A brace from `top` to `bottom` whose right edge is at `right`: two
/// filled halves meeting at a point in the middle, thickest half-way along
/// each.
pub(super) fn brace(right: f32, top: f32, bottom: f32) -> [Item; 2] {
    let (h, mid) = ((bottom - top) / 2.0, (top + bottom) / 2.0);
    let w = BRACE_WIDTH.min(0.08 * (bottom - top) + 0.4);
    let xl = right - w;
    let t = (0.09 * h).clamp(0.2, 0.55); // the stroke's thickness at its widest
    // Each half is an S: it leaves its end heading left, runs down the
    // middle, and turns left again into the point.
    let half = |y0: f32, dir: f32| Item::Crescent {
        from: pt(right, y0),
        c1: pt(xl - 0.15 * w, y0 + 0.1 * h * dir),
        c2: pt(right + 0.15 * w, mid - 0.1 * h * dir),
        to: pt(xl, mid),
        d1: pt(xl - 0.15 * w + t, y0 + 0.1 * h * dir),
        d2: pt(right + 0.15 * w + t, mid - 0.1 * h * dir),
        id: 0,
    };
    [half(top, 1.0), half(bottom, -1.0)]
}

/// What a Panorama header shows: each staff's clef and key, and the time.
type HeaderState = (Vec<String>, Vec<i32>, (i64, i64, bool));

impl<'a> Engraver<'a> {
    /// Full name on the first system, the abbreviation (if any) after it.
    pub(super) fn part_name(&self, part: usize) -> String {
        let p = &self.score.parts[part];
        // Later systems carry only the abbreviation (none if there is none).
        if self.first_system { p.name.clone() } else { p.abbr.clone() }
    }

    // ------------------------------------------------------------- drawing --
    pub(super) fn draw_staves(&mut self) {
        let t = self.font.defaults.staff_line_thickness;
        let right = self.out.width - self.opt.margin;
        for pi in 0..self.score.parts.len() {
            let top = self.top(pi);
            let audio = self.score.parts[pi].audio;
            self.out.staves.push(StaffGeom { part: pi, top, left: self.left, right, line_width: t, system: 0, single: audio, space: 1.0 });
            // Clef at the system start (the one in force; an audio staff has
            // none); the instrument name left of the staff.
            if !audio {
                let clef = self.clef_at(pi, self.range.0);
                let (g, dy) = clef_glyph(&clef);
                // (LeftEdge to clef: 0.8, as `prefatory` places it.)
                self.push(Item::glyph(g, self.left + 0.8, top + dy, 0));
            }
            // A grand staff is named once, between its staves, left of its brace.
            let braced = self.score.parts[pi].brace && pi + 1 < self.score.parts.len();
            let second = pi > 0 && self.score.parts[pi - 1].brace;
            let name = self.part_name(pi);
            if self.opt.names && !name.is_empty() && !second && !self.score.parts[pi].ossia {
                let y = if braced { (top + self.top(pi + 1) + 4.0) / 2.0 + 0.7 } else { top + 2.7 };
                // `system-start-text::calc-x-offset`: `padding` 0.3 left of
                // the leftmost delimiter (LilyPond's measured: a centred name
                // sits indent/2 + 0.3 left of the delimiters).
                let x = self.left - decoration_width(self.score) - 0.3;
                let st = self.opt.text.names;
                let size = NAME_SIZE * st.scale;
                // In the first system's indent: centred in it where it fits
                // (`system-start-text::calc-x-offset`, `self-alignment-X`
                // CENTER), else flush right.
                let w = text_width(&name, size, st.bold);
                let indent = if self.first_system { self.opt.indent } else { 0.0 };
                let (x, anchor) = if indent > 0.0 && w < indent { (x - indent / 2.0, 1) } else { (x, 2) };
                self.push(Item::Text { text: name, at: pt(x, y), size, italic: st.italic, bold: st.bold, anchor, id: 0, angle: 0.0 });
            }
            if braced {
                let bottom = self.top(pi + 1) + 4.0;
                for item in brace(self.left - BRACE_GAP, top, bottom) {
                    self.push(item);
                }
            }
        }
        // Family brackets: a thick line with serifs at both ends.
        let mut pi = 0;
        while pi < self.score.parts.len() {
            let g = self.score.parts[pi].group;
            let mut last = pi;
            while g != 0 && last + 1 < self.score.parts.len() && self.score.parts[last + 1].group == g {
                last += 1;
            }
            if g != 0 && last > pi {
                let (top, bottom) = (self.top(pi), self.top(last) + 4.0);
                let x = self.left - BRACKET_GAP - BRACKET_THICK;
                self.push(Item::line(x + BRACKET_THICK / 2.0, top - 0.25, x + BRACKET_THICK / 2.0, bottom + 0.25, BRACKET_THICK, 0));
                self.push(Item::glyph(Glyph::BracketTop, x, top - 0.25, 0));
                self.push(Item::glyph(Glyph::BracketBottom, x, bottom + 0.25, 0));
            }
            pi = last + 1;
        }
        // System barline at the left edge.
        if let Some(last) = self.score.parts.len().checked_sub(1) {
            let thin = self.font.defaults.thin_barline_thickness;
            // Over the outer staff lines' whole thickness: a clean corner.
            let h = t / 2.0;
            self.push(Item::line(self.left, self.top(0) - h, self.left, self.top(last) + 4.0 + h, thin, 0));
        }
    }

    /// A key signature's (or its cancellation's) glyphs on a staff from
    /// `x`, as `key_row` set them.
    fn draw_key_row(&mut self, pi: usize, x: f32, row: &[(f32, i32, Glyph)]) {
        for &(dx, pos, g) in row {
            let y = self.y(pi, pos);
            self.push(Item::glyph(g, x + dx, y, 0));
        }
    }

    /// A time signature on a staff from `x` (its marks carry its meter's
    /// id: selected, highlighted, right-clicked).
    fn draw_time(&mut self, pi: usize, x: f32, m: &Measure) {
        let id = m.meter.map_or(0, ids::meter);
        let top = self.top(pi);
        if m.common {
            // C or ¢ on the middle line.
            self.push(Item::glyph(if m.num == 2 { Glyph::TimeSigCut } else { Glyph::TimeSigCommon }, x, top + 2.0, id));
            return;
        }
        let w = self.time_width(m);
        for (v, y) in [(m.num, top + 1.0), (m.den, top + 3.0)] {
            let s = v.to_string();
            let dw = self.width(Glyph::TimeSigDigit(4));
            let mut dx = x + (w - s.len() as f32 * dw) / 2.0;
            for ch in s.bytes() {
                self.push(Item::glyph(Glyph::TimeSigDigit(ch - b'0'), dx, y, id));
                dx += dw;
            }
        }
    }

    /// The width a courtesy signature takes after the last barline.
    pub(super) fn courtesy_width(&self) -> f32 {
        self.courtesy.as_ref().map_or(0.0, |c| self.courtesy_layout(self.ms.len().saturating_sub(1), c).3)
    }

    /// The next system's new key or time, after this one's last barline
    /// (a courtesy signature: the players see it coming).
    pub(super) fn draw_courtesy(&mut self) {
        let (Some(c), Some(last)) = (self.courtesy.clone(), self.ms.last().cloned()) else { return };
        let (cancel_x, key_x, time_x, _) = self.courtesy_layout(self.ms.len().saturating_sub(1), &c);
        let keys = self.courtesy_keys(self.ms.len().saturating_sub(1), &c);
        for (pi, k) in keys.iter().enumerate() {
            if self.score.parts[pi].audio {
                continue;
            }
            if let Some(k) = k {
                self.draw_key_row(pi, last.x1 + cancel_x, &k.cancel.0);
                self.draw_key_row(pi, last.x1 + key_x, &k.key.0);
            }
            if c.show_time {
                self.draw_time(pi, last.x1 + time_x, &c);
            }
        }
    }

    pub(super) fn draw_measure_furniture(&mut self) {
        let d = self.font.defaults;
        for mi in 0..self.ms.len() {
            let m = self.ms[mi].clone();
            // Cancellation, key and time where the break alignment put them
            // (all staves' alike in one column).
            let bar_x = if mi == 0 { self.left } else { self.ms[mi - 1].x1 };
            let pre = self.prefatory(mi, bar_x);
            let keys = self.bar_keys(mi);
            for (pi, k) in keys.iter().enumerate() {
                if let Some(k) = k {
                    self.draw_key_row(pi, pre.cancel, &k.cancel.0);
                    self.draw_key_row(pi, pre.key, &k.key.0);
                }
            }
            for pi in 0..self.score.parts.len() {
                if self.score.parts[pi].audio {
                    continue;
                }
                let id = m.meter.map_or(0, ids::meter);
                if m.show_time {
                    self.draw_time(pi, pre.time, &m);
                } else if m.hidden_time && !self.score.parts[..pi].iter().any(|p| !p.audio) {
                    // A hidden signature: a small sign above the top staff,
                    // on screen only (it takes no room and is not printed).
                    let kx = if pre.signatures || mi == 0 { pre.end + 0.5 } else { bar_x + 1.0 };
                    let top = self.top(pi);
                    let scale = 0.5;
                    let dw = self.width(Glyph::TimeSigDigit(4)) * scale;
                    for (v, y) in [(m.num, top - 1.6), (m.den, top - 0.8)] {
                        let mut dx = kx;
                        for ch in v.to_string().bytes() {
                            self.out.signposts.push(Item::glyph_scaled(Glyph::TimeSigDigit(ch - b'0'), dx, y, scale, id));
                            dx += dw;
                        }
                    }
                }
            }
            // Closing barline (all staves): kind from the score.
            let end = m.start + m.len;
            let kind = self.score.barlines.iter().find(|b| b.at == end).map(|b| b.kind);
            let last = m.last;
            let start_repeat = self.score.barlines.iter().any(|b| b.at == m.start && matches!(b.kind, BarKind::RepeatStart | BarKind::RepeatBoth));
            for pi in 0..self.score.parts.len() {
                // Barlines run through a grand staff and a bracketed family.
                let joined = joined_to_next(self.score, pi);
                let (top, bot) = (self.top(pi), if joined { self.top(pi + 1) } else { self.top(pi) + 4.0 });
                // Across an audio staff's one line: a space each way.
                let (top, bot) = if self.score.parts[pi].audio && !joined { (top + 1.0, top + 3.0) } else { (top, bot) };
                // Over the outer staff lines' whole thickness, as LilyPond
                // draws them: no notch at the corners.
                let h = self.font.defaults.staff_line_thickness / 2.0;
                let (top, bot) = if self.score.parts[pi].audio && !joined { (top, bot) } else { (top - h, bot + h) };
                // At the system's end the barline ends with the staff.
                let line_end = mi + 1 == self.ms.len();
                let x1 = if line_end && matches!(kind, None | Some(BarKind::Double | BarKind::RepeatStart)) && !last { m.x1 - d.thin_barline_thickness / 2.0 } else { m.x1 };
                match (kind, last) {
                    (Some(BarKind::Final), _) | (None, true) => {
                        // LilyPond's `kern` is edge to edge.
                        let thin_x = x1 - d.thick_barline_thickness - d.barline_separation - d.thin_barline_thickness / 2.0;
                        self.push(Item::line(thin_x, top, thin_x, bot, d.thin_barline_thickness, 0));
                        self.push(Item::line(x1 - d.thick_barline_thickness / 2.0, top, x1 - d.thick_barline_thickness / 2.0, bot, d.thick_barline_thickness, 0));
                    }
                    (Some(BarKind::RepeatEnd), _) | (Some(BarKind::RepeatBoth), _) => {
                        let thick_x = x1 - d.thick_barline_thickness / 2.0;
                        let thin_x = x1 - d.thick_barline_thickness - d.barline_separation - d.thin_barline_thickness / 2.0;
                        self.push(Item::line(thin_x, top, thin_x, bot, d.thin_barline_thickness, 0));
                        self.push(Item::line(thick_x, top, thick_x, bot, d.thick_barline_thickness, 0));
                        let dw = self.width(Glyph::RepeatDot);
                        for y in [top + 1.5, top + 2.5] {
                            self.push(Item::glyph(Glyph::RepeatDot, thin_x - d.thin_barline_thickness / 2.0 - d.repeat_barline_dot_separation - dw, y, 0));
                        }
                    }
                    (Some(BarKind::Double), _) => {
                        let inner = x1 - d.barline_separation - d.thin_barline_thickness;
                        self.push(Item::line(inner, top, inner, bot, d.thin_barline_thickness, 0));
                        self.push(Item::line(x1, top, x1, bot, d.thin_barline_thickness, 0));
                    }
                    // A start repeat on the next bar of this system takes
                    // the barline's place (".|:", drawn with that bar).
                    (Some(BarKind::RepeatStart), _) if mi + 1 < self.ms.len() => {}
                    _ => self.push(Item::line(x1, top, x1, bot, d.thin_barline_thickness, 0)),
                }
                if start_repeat {
                    // Start repeat: thick-thin with dots after, at this bar's
                    // opening; after an end repeat (":|.|:") they share the
                    // thick line.
                    let both = mi > 0 && self.score.barlines.iter().any(|b| b.at == m.start && b.kind == BarKind::RepeatBoth);
                    let x0 = if mi == 0 { m.x0 } else { self.ms[mi - 1].x1 - d.thick_barline_thickness / 2.0 };
                    if !both {
                        self.push(Item::line(x0, top, x0, bot, d.thick_barline_thickness, 0));
                    }
                    let tx = x0 + d.thick_barline_thickness / 2.0 + d.barline_separation + d.thin_barline_thickness / 2.0;
                    self.push(Item::line(tx, top, tx, bot, d.thin_barline_thickness, 0));
                    for y in [top + 1.5, top + 2.5] {
                        self.push(Item::glyph(Glyph::RepeatDot, tx + d.thin_barline_thickness / 2.0 + d.repeat_barline_dot_separation, y, 0));
                    }
                }
            }
        }
    }

    pub(super) fn clef_at(&self, part: usize, at: Frac) -> String {
        let p = &self.score.parts[part];
        p.clefs.iter().filter(|c| c.at <= at).max_by(|a, b| a.at.cmp(&b.at)).map(|c| c.clef.clone()).unwrap_or(p.clef.clone())
    }

    /// x of a written position: its column, or interpolated between columns.
    pub(super) fn col_x(&self, t: Frac) -> f32 {
        let q = t.num as f64 / t.den as f64 * 4.0;
        let cols = &self.out.columns;
        if let Some(c) = cols.iter().find(|c| (c.quarter - q).abs() < 1e-9) {
            return c.x;
        }
        let after = cols.iter().position(|c| c.quarter > q).unwrap_or(cols.len().saturating_sub(1));
        if after == 0 || cols.is_empty() {
            return cols.first().map(|c| c.x).unwrap_or(self.left);
        }
        let (a, b) = (cols[after - 1], cols[after]);
        a.x + ((q - a.quarter) / (b.quarter - a.quarter).max(1e-9)) as f32 * (b.x - a.x)
    }

    /// x of the barline at a written position (bar starts and the end).
    pub(super) fn bar_x(&self, t: Frac) -> f32 {
        if t <= self.range.0 {
            return self.left;
        }
        for (i, m) in self.ms.iter().enumerate() {
            if m.start == t {
                return if i == 0 { self.left } else { self.ms[i - 1].x1 };
            }
        }
        self.ms.last().map(|m| m.x1).unwrap_or(self.left)
    }

    pub(super) fn draw_clef_changes(&mut self) {
        for (part, at, clef) in self.clef_changes.clone() {
            let here: Vec<&Note> = self.notes.iter().filter(|n| n.part == part && n.start == at && !n.whole_bar).collect();
            let bar = self.ms.iter().position(|m| m.start == at).filter(|&i| i > 0 && at > self.range.0 && at < self.range.1);
            let x = if let Some(i) = bar {
                // At a barline: before it, in its column.
                self.bar_x(at) - self.bar_extent(i - 1).0 - CLEF_BEFORE_BAR - self.clef_change_width()
            } else if here.is_empty() {
                // Inside a held note (no note of its own starts there): at
                // that time's column, as LilyPond places it.
                if at <= self.range.0 || at >= self.range.1 || self.ms.iter().any(|m| m.start == at) {
                    continue;
                }
                self.col_x(at) - 0.3 - self.clef_change_width()
            } else {
                let left = here.iter().map(|n| self.note_extents(n).0).fold(0.0f32, f32::max);
                here[0].x - left - 0.3 - self.clef_change_width()
            };
            let (g, dy) = clef_glyph(&clef);
            let top = self.top(part);
            self.push(Item::glyph_scaled(g, x, top + dy, CLEF_CHANGE_SCALE, 0));
        }
    }

    /// Panorama's headers: at the line's start and at every bar where a
    /// staff's clef or key, or the time, changes, the names (the
    /// abbreviations where there are any) and the clefs, keys and time in
    /// force there, set as `prefatory_at` sets a line's start, from x 0.
    /// A clef changed inside a bar shows from the next barline.
    #[allow(clippy::needless_range_loop)]
    pub(super) fn build_headers(&mut self) {
        let n = self.score.parts.len();
        if n == 0 || self.ms.is_empty() {
            return;
        }
        let st = self.opt.text.names;
        let size = NAME_SIZE * st.scale;
        let named = |pi: usize| !self.score.parts[pi].ossia && !(pi > 0 && self.score.parts[pi - 1].brace);
        let label = |pi: usize| {
            let p = &self.score.parts[pi];
            if p.abbr.is_empty() { p.name.clone() } else { p.abbr.clone() }
        };
        let names_w = if self.opt.names { (0..n).filter(|&pi| named(pi)).map(|pi| text_width(&label(pi), size, st.bold)).fold(0.0f32, f32::max) } else { 0.0 };
        // Names from 0.5, the staff lines after them.
        let left = if names_w > 0.0 { names_w + 1.5 } else { 0.5 };
        let tops: Vec<f32> = (0..n).map(|pi| self.top(pi)).collect();
        let scale: Vec<f32> = self.score.parts.iter().map(|p| p.scale.clamp(0.4, 1.0)).collect();
        let staves = self.out.staves.clone();
        let mut prev: Option<HeaderState> = None;
        let saved_left = self.left;
        let main = std::mem::take(&mut self.out.items);
        for mi in 0..self.ms.len() {
            let m = self.ms[mi].clone();
            let clefs: Vec<String> = (0..n).map(|pi| self.clef_at(pi, m.start)).collect();
            let keys: Vec<i32> = (0..n).map(|pi| part_key(self.score, pi, key_at(self.score, m.start), m.start)).collect();
            let state = (clefs, keys, (m.num, m.den, m.common));
            if prev.as_ref() == Some(&state) {
                continue;
            }
            // As a line's start: the time always shown.
            self.left = left;
            self.ms[mi].show_time = true;
            let p = self.prefatory_at(mi, left, true);
            self.ms[mi].show_time = m.show_time;
            self.left = saved_left;
            for pi in 0..n {
                if self.score.parts[pi].ossia || self.score.parts[pi].audio {
                    continue;
                }
                let (g, dy) = clef_glyph(&state.0[pi]);
                self.push(Item::glyph(g, p.clef, tops[pi] + dy, 0));
                if let Some(k) = self.key_rows(pi, state.1[pi], None, &state.0[pi]) {
                    self.draw_key_row(pi, p.key, &k.key.0);
                }
                self.draw_time(pi, p.time, &self.ms[mi].clone());
            }
            let width = p.end + 1.0;
            let mut items: Vec<Item> = std::mem::take(&mut self.out.items)
                .into_iter()
                .map(|it| {
                    // On a small staff: towards its middle line, smaller.
                    let Item::Glyph { glyph, at, scale: sc, .. } = it else { return it };
                    let Some(pi) = (0..n).find(|&pi| pi + 1 == n || at.y < (tops[pi] + 4.0 + tops[pi + 1]) / 2.0) else { return it };
                    let (s, mid) = (scale[pi], tops[pi] + 2.0);
                    Item::Glyph { glyph, at: pt(at.x, mid + (at.y - mid) * s), scale: sc * s, id: 0 }
                })
                .collect();
            if self.opt.names {
                for pi in (0..n).filter(|&pi| named(pi)) {
                    let name = label(pi);
                    if name.is_empty() {
                        continue;
                    }
                    let braced = self.score.parts[pi].brace && pi + 1 < n;
                    let y = if braced { (tops[pi] + tops[pi + 1] + 4.0) / 2.0 + 0.7 } else { tops[pi] + 2.7 };
                    items.push(Item::Text { text: name, at: pt(0.5, y), size, italic: st.italic, bold: st.bold, anchor: 0, id: 0, angle: 0.0 });
                }
            }
            let mut lines: Vec<Item> = vec![];
            for g in staves.iter().filter(|g| !self.score.parts.get(g.part).is_some_and(|p| p.ossia)) {
                for y in g.line_ys() {
                    lines.push(Item::line(left, y, width, y, g.line_width, 0));
                }
            }
            lines.append(&mut items);
            let x = if mi == 0 { self.left } else { self.ms[mi - 1].x1 };
            self.out.headers.push(crate::display::Header { x, width, items: lines });
            prev = Some(state);
        }
        self.out.items = main;
    }
}
