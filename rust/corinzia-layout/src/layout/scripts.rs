//! Articulations, ornaments, bowings, fermatas and fingering.
//!
//! Ported from GNU LilyPond (`scm/script.scm`,
//! `lily/side-position-interface.cc`), Copyright (C) 1997–2026 Han-Wen
//! Nienhuys, Jan Nieuwenhuizen and the LilyPond authors, under the GNU
//! General Public License, version 3 or later (see `THIRD-PARTY-NOTICES.md`).

use super::outside::{priority, Outside};
use super::*;

/// Glissando's `bound-details` padding at each end.
const GLISS_PADDING: f32 = 0.5;

/// Script `horizon-padding` (`define-grobs.scm`).
const SCRIPT_HORIZON_PADDING: f64 = 0.1;


/// `slur-padding` of Script (`define-grobs.scm`).
const SLUR_PADDING: f32 = 0.2;

/// How a script avoids a slur over its note (`avoid-slur`).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum AvoidSlur {
    Outside,
    Around,
}

/// `Slur::outside_slur_callback` (`slur.cc`): how far (page y, down) a
/// script with box `b` (page: x0, y0 top, x1, y1 bottom) on side `up`
/// moves off the slur `curve` (its midline, page coordinates). Only when
/// one of its sides is within the slur's span: `outside` when the slur at
/// its near edge is beyond its inner side, `around` when the slur crosses
/// its box widened by `slur-padding`; then to the slur's extreme over the
/// script's width.
pub(super) fn outside_slur_shift(curve: &crate::slur::Bezier, b: [f32; 4], up: bool, avoid: AvoidSlur) -> f32 {
    const EPS: f32 = 1.0e-5;
    let dir = if up { 1.0 } else { -1.0 };
    // y up.
    let c: Vec<(f32, f32)> = curve.0.iter().map(|p| (p.0, -p.1)).collect();
    let z = crate::slur::Bezier([c[0], c[1], c[2], c[3]]);
    let (x0, x1) = (b[0], b[2]);
    let (w0, w1) = (c[0].0, c[3].0);
    if x1 - x0 <= 0.0 || !((w0..=w1).contains(&x0) || (w0..=w1).contains(&x1)) {
        return 0.0;
    }
    let (y0, y1) = (-b[3] - SLUR_PADDING, -b[1] + SLUR_PADDING);
    let near = if up { y0 } else { y1 };
    let lo = x0.max(w0 + EPS);
    let hi = x1.min(w1 - EPS);
    let shift = match avoid {
        AvoidSlur::Outside => [lo, hi].iter().any(|&x| {
            let y = z.y_at(x);
            dir * (y - near) >= 0.0
        }),
        AvoidSlur::Around => {
            // The curve meets the box: crosses one of its sides.
            let n = 64;
            let pts: Vec<(f32, f32)> = (0..=n).map(|k| z.point(k as f32 / n as f32)).collect();
            pts.windows(2).any(|w| {
                let ((ax, ay), (bx, by)) = (w[0], w[1]);
                let inside = |x: f32, y: f32| (x0..=x1).contains(&x) && (y0..=y1).contains(&y);
                inside(ax, ay) || inside(bx, by) || [x0, x1].iter().any(|&x| (ax - x) * (bx - x) <= 0.0 && ax != bx && {
                    let y = ay + (by - ay) * (x - ax) / (bx - ax);
                    (y0..=y1).contains(&y)
                })
            })
        }
    };
    if !shift || lo > hi {
        return 0.0;
    }
    // The curve's extreme over [lo, hi] (`Bezier::minmax`).
    let n = 32;
    let ext = (0..=n).map(|k| z.y_at(lo + (hi - lo) * k as f32 / n as f32)).fold(if up { f32::NEG_INFINITY } else { f32::INFINITY }, |a, y| if up { a.max(y) } else { a.min(y) });
    let off = ext - near; // y up
    -off
}

impl<'a> Engraver<'a> {
    /// The slur over a note on staff `part`, if any.
    fn slur_over(&self, part: usize, note: u64) -> Option<crate::slur::Bezier> {
        self.slurs_drawn.iter().find(|(p, _, ids)| *p == part && ids.contains(&note)).map(|s| s.1)
    }

    /// Scripts drawn before the slurs that go around them (accents).
    pub(super) fn avoid_slurs_after(&mut self) {
        for (item, note, avoid, p) in std::mem::take(&mut self.outside_slur) {
            let part = self.notes.iter().find(|n| n.id == note).map_or(0, |n| n.part);
            let item = match self.slur_over(part, note) {
                Some(curve) => {
                    let dy = outside_slur_shift(&curve, item.bounds(self.font), true, avoid);
                    if dy != 0.0 { item.translated(0.0, dy) } else { item }
                }
                None => item,
            };
            let mut o = Outside::new(part, p, true, 0.0);
            o.items.push(item);
            self.outside(o);
        }
        for (k, note, part, up, avoid) in std::mem::take(&mut self.around_slur) {
            let Some(curve) = self.slur_over(part, note) else { continue };
            let b = self.out.items[k].bounds(self.font);
            let dy = outside_slur_shift(&curve, b, up, avoid);
            if dy != 0.0 {
                let it = std::mem::replace(&mut self.out.items[k], Item::line(0.0, 0.0, 0.0, 0.0, 0.0, 0));
                self.out.items[k] = it.translated(0.0, dy);
            }
        }
    }

    pub(super) fn draw_marks(&mut self) {
        // Each note's drawn heads, by the note (a script's support).
        let mut head_of: std::collections::HashMap<u64, u64> = Default::default();
        for n in &self.notes {
            for h in &n.heads {
                head_of.insert(h.id, n.id);
            }
        }
        // A script's support besides the stem (`script-engraver.cc`):
        // its note's heads and their accidentals (drawn under the head's
        // id), and the ties starting or ending there.
        let mut heads: std::collections::HashMap<u64, Vec<usize>> = Default::default();
        let index: std::collections::HashMap<u64, usize> = self.notes.iter().enumerate().map(|(k, n)| (n.id, k)).collect();
        for (k, it) in self.out.items.iter().enumerate() {
            let Some(&note) = head_of.get(&it.id()) else { continue };
            match it {
                Item::Glyph { .. } => heads.entry(note).or_default().push(k),
                Item::Crescent { .. } => {
                    heads.entry(note).or_default().push(k);
                    // The note the tie ends on: the voice's next.
                    let a = &self.notes[index[&note]];
                    if let Some(b) = self.notes.iter().find(|b| b.part == a.part && b.voice == a.voice && b.start == a.start + a.dur && !b.rest) {
                        heads.entry(b.id).or_default().push(k);
                    }
                }
                _ => {}
            }
        }
        for i in 0..self.notes.len() {
            let n = self.notes[i].clone();
            if !n.first || n.rest {
                continue;
            }
            let top = self.top(n.part);
            let poly = self.notes.iter().any(|o| o.part == n.part && o.measure == n.measure && o.voice != n.voice && !o.whole_bar);
            if !n.rest {
                // Close articulations as LilyPond's Script, each placed by
                // `Side_position_interface::aligned_side`
                // (`side-position-interface.cc`): direction from
                // `side-relative-direction` DOWN (away from the stem), or
                // the voice's in polyphony; in `script-priority` order
                // (`Script_column::order_grobs`), each one's support being
                // the note's heads, its stem when pointing that way
                // (`add-stem-support`: the stem's skyline raised to its tip
                // all along), and the scripts before it. The offset is the
                // skyline distance (`horizon-padding` 0.1) plus `padding`;
                // then `quantize-position` puts the script in a space when
                // it falls within the staff widened by one position (or
                // between the head and the staff), else `staff-padding`
                // keeps it off the staff, whose extent then joins the
                // support (`include_staff`).
                let below = if poly { n.voice.is_multiple_of(2) } else { n.stem_up };
                let dir = if below { 1.0f32 } else { -1.0 }; // y down
                let stem_side = n.has_stem() && n.stem_up != below;
                let mut support = crate::shape::SkyPair::default();
                for it in heads.get(&n.id).into_iter().flatten() {
                    support.merge(&crate::shape::item_pair(&self.out.items[*it], self.font));
                }
                // The stem's far end, flattened across (a beamed stem's
                // stencil reaches the beam's outer edge, `stem.cc`).
                let stem_tip = stem_side.then(|| self.notes[i].stem_end + if n.beamed { dir * self.font.defaults.beam_thickness / 2.0 } else { 0.0 });
                let staff_ext = if below { top + 4.0 + self.font.defaults.staff_line_thickness / 2.0 } else { top - self.font.defaults.staff_line_thickness / 2.0 };
                // (bit, above, below, script-priority, padding, quantized)
                let mut list = [
                    (art::STACCATO, Glyph::StaccatoAbove, Glyph::StaccatoBelow, -100, 0.2, true),
                    (art::TENUTO, Glyph::TenutoAbove, Glyph::TenutoBelow, -50, 0.2, true),
                    (art::STACCATISSIMO, Glyph::StaccatissimoAbove, Glyph::StaccatissimoBelow, 0, 0.2, true),
                    (art::ACCENT, Glyph::AccentAbove, Glyph::AccentBelow, 0, 0.2, false),
                    (art::MARCATO, Glyph::MarcatoAbove, Glyph::MarcatoBelow, 0, 0.2, true),
                    // A cymbal choke: outside the other scripts, clear of
                    // the staff (no LilyPond script; SMuFL's own glyph).
                    (art::CHOKE, Glyph::ChokeCymbal, Glyph::ChokeCymbal, 100, 0.2, false),
                ];
                list.sort_by_key(|e| e.3);
                for (bit, up_g, down_g, _, padding, quantized) in list {
                    if n.art & bit == 0 {
                        continue;
                    }
                    let g = if below { down_g } else { up_g };
                    let bb = self.font.bbox(g);
                    // `toward-stem-shift` 1.0 for the dots on the stem's side.
                    let cx = if stem_side && matches!(bit, art::STACCATO | art::STACCATISSIMO) { n.stem_x } else { self.head_mid(&n) };
                    let x = cx - (bb.sw.0 + bb.ne.0) / 2.0;
                    // Start with the glyph's near edge on the outer head's
                    // centre line (inside its support), then move it out.
                    let outer = self.y(n.part, if below { n.heads[0].pos } else { n.heads[n.heads.len() - 1].pos });
                    let start = if below { outer + bb.ne.1 } else { outer + bb.sw.1 };
                    let item = Item::glyph(g, x, start, n.id);
                    let me = crate::shape::item_pair(&item, self.font);
                    let ib = item.bounds(self.font);
                    let near = if below { ib[1] } else { ib[3] };
                    let (mine, theirs) = if below { (&me.up, &support.down) } else { (&me.down, &support.up) };
                    let mut off = mine.padded(SCRIPT_HORIZON_PADDING).distance(theirs, 0.0) as f32;
                    if !off.is_finite() {
                        off = 0.0;
                    }
                    if let Some(tip) = stem_tip {
                        off = off.max(dir * (tip - near));
                    }
                    if !quantized {
                        off = off.max(dir * (staff_ext - near));
                    }
                    off += padding;
                    let mut y = start + dir * off;
                    let centre = |y: f32| y - (bb.ne.1 + bb.sw.1) / 2.0; // y down
                    if quantized {
                        // Staff position of the script's centre (its feta
                        // reference point).
                        let position = (top + 2.0 - centre(y)) * 2.0;
                        let rounded = if below { position.floor() } else { position.ceil() };
                        // (LilyPond's `dir * position < 0`, its direction up.)
                        let between = -dir * position < 0.0;
                        if position.abs() <= 5.0 || between {
                            let mut r = rounded;
                            // On a staff or ledger line: half a space out.
                            if (r as i32) % 2 == 0 {
                                r -= dir;
                            }
                            y -= (r - position) * 0.5;
                        }
                    } else {
                        // `staff-padding` 0.25 from the staff's extent.
                        let ib = item.translated(0.0, y - start).bounds(self.font);
                        let near = if below { ib[1] } else { ib[3] };
                        let need = 0.25 - dir * (near - staff_ext);
                        if need > 0.0 {
                            y += dir * need;
                        }
                    }
                    let placed = Item::glyph(g, x, y, n.id);
                    support.merge(&crate::shape::item_pair(&placed, self.font));
                    if bit == art::ACCENT {
                        self.around_slur.push((self.out.items.len(), n.id, n.part, !below, AvoidSlur::Around));
                    }
                    self.push(placed);
                }
                if n.art & art::TREMOLO != 0 {
                    // `Stem_tremolo` (`stem-tremolo.cc`): strokes 0.48 thick,
                    // 1.5 wide (1.0, upright-ended, on flagged up stems and
                    // beamed ones), slope 0.25 (0.40 on flagged down stems),
                    // 0.81 apart (the beam's translation when beamed); the
                    // first centred `y_offset` in from the stem's end; on a
                    // stemless note 1.5 out from the head, stacked outwards.
                    let d = self.font.defaults;
                    let durlog = (n.value.base.max(1) as f32).log2().round() as i32;
                    let flag = durlog >= 3 && !n.beamed;
                    let up = if n.has_stem() { n.stem_up } else {
                        let (lo, hi) = (n.heads[0].pos, n.heads[n.heads.len() - 1].pos);
                        lo + hi < 0
                    };
                    let dir = if up { 1.0f32 } else { -1.0 };
                    let rect = (up && flag) || n.beamed;
                    let width = if rect { 1.0 } else { 1.5 };
                    let slope = if flag && !up { 0.40f32 } else { 0.25 };
                    let thick = 0.48f32;
                    let tr = if n.beamed { d.beam_thickness + d.beam_spacing } else { 0.81 };
                    let strokes = n.strokes.max(1) as i32;
                    // y up from the staff's middle line from here on.
                    let mid = self.y(n.part, 0);
                    let (cx, first, stack) = if n.has_stem() {
                        let tip = mid - self.notes[i].stem_end;
                        let bc = if n.beamed { n.beams().max(1) as f32 } else { 1.0 };
                        let mut end_y = tip - dir * bc * tr;
                        if flag {
                            end_y -= dir * (durlog - 2) as f32 * tr;
                            if up {
                                end_y -= dir * tr * 0.5;
                            }
                        }
                        (n.stem_x, end_y, dir)
                    } else {
                        let p = if up { n.heads[n.heads.len() - 1].pos } else { n.heads[0].pos };
                        (self.head_mid(&n), p as f32 * 0.5 + dir * 1.5, -dir)
                    };
                    for k in 0..strokes {
                        let cy = first - stack * k as f32 * tr;
                        let pts: Vec<(f32, f32)> = if rect {
                            // `Lookup::rotated_box`.
                            let a = slope.atan();
                            let (c, s_) = (a.cos(), a.sin());
                            let (hw, ht) = (width / 2.0, thick / 2.0);
                            [(-hw, -ht), (hw, -ht), (hw, ht), (-hw, ht)].iter().map(|&(x, y)| (x * c - y * s_, x * s_ + y * c)).collect()
                        } else {
                            // `Lookup::beam`: upright ends, thickness measured upright.
                            let (hw, ht) = (width / 2.0, thick / 2.0);
                            vec![(-hw, -hw * slope - ht), (hw, hw * slope - ht), (hw, hw * slope + ht), (-hw, -hw * slope + ht)]
                        };
                        let q: Vec<_> = pts.iter().map(|&(x, y)| pt(cx + x, mid - (cy + y))).collect();
                        self.push(Item::Quad { p: [q[0], q[1], q[2], q[3]], id: n.id });
                    }
                }
                if n.art & art::ARPEGGIO != 0 && n.heads.len() > 1 {
                    let (ylo, yhi) = (self.y(n.part, n.heads[0].pos) + 0.5, self.y(n.part, n.heads[n.heads.len() - 1].pos) - 0.5);
                    let seg = self.font.bbox(Glyph::Arpeggiato).width().max(0.5);
                    // The wiggle segment is horizontal: stack it vertically via rotated segments is renderer
                    // work; draw it as a vertical column of short strokes instead.
                    let mut yy = ylo;
                    let x = n.x - 1.0 + n.heads.iter().map(|h| h.acc_x.min(0.0)).fold(0.0f32, f32::min);
                    while yy > yhi {
                        self.push(Item::line(x, yy, x + 0.25, yy - seg / 2.0, 0.14, n.id));
                        self.push(Item::line(x + 0.25, yy - seg / 2.0, x, yy - seg, 0.14, n.id));
                        yy -= seg;
                    }
                }
                if n.art & (art::BREATH | art::CAESURA) != 0 {
                    let g = if n.art & art::BREATH != 0 { Glyph::BreathMark } else { Glyph::Caesura };
                    // As LilyPond's BreathingSign, break-aligned at the
                    // note's end: before a barline there, its left edge
                    // `minimum-space` 1.5 before the barline's; else in a
                    // column of its own, `first-note` `fixed-space` 1.0
                    // from its right edge to the next note.
                    let after = n.x + HEAD_W + 0.6 + n.value.dots as f32 * 0.5;
                    let end = n.start + n.dur;
                    let w = self.font.bbox(g).width();
                    let bar = self.ms.iter().position(|m| m.start + m.len == end);
                    let x = match bar {
                        Some(mi) => self.bar_x(end) - self.bar_extent(mi).0 - w.max(1.5),
                        None => self.col_x(end) - 1.0 - w,
                    }
                    .max(after);
                    // `offset-callback`: on the top line (its glyph's origin).
                    let y = if g == Glyph::BreathMark { top } else { top + 1.0 };
                    self.push(Item::glyph(g, x, y, n.id));
                }
            }
        }
    }

    /// Fingering just above the note (above the stem tip when the stem is
    /// up), one digit per head stacked from the bottom head's.
    pub(super) fn draw_fingering(&mut self) {
        for i in 0..self.notes.len() {
            let n = self.notes[i].clone();
            if !n.first || n.rest || n.heads.is_empty() {
                continue;
            }
            let Some(e) = self.score.parts.get(n.part).and_then(|p| p.voices.iter().find(|v| v.index == n.voice)).and_then(|v| v.events.iter().find(|e| e.id == n.id || e.pitches.first().is_some_and(|p| p.id == n.heads[0].id))) else { continue };
            let fingers: Vec<u8> = e.fingering.iter().copied().filter(|&f| f > 0).collect();
            if fingers.is_empty() {
                continue;
            }
            // Fingering (`define-grobs.scm`): above, `padding` 0.5 over its
            // support (the heads; the stem too when beamed, `add-stem-support`
            // only-if-beamed), at least `staff-padding` 0.5 over the staff;
            // a chord's stacked each 0.5 over the one before, the bottom
            // head's lowest; centred on the heads.
            let head_top = self.y(n.part, n.heads[n.heads.len() - 1].pos) - 0.5;
            let mut support = head_top;
            if n.stem_up && n.beamed {
                support = support.min(n.stem_end);
            }
            let staff = self.top(n.part) - self.font.defaults.staff_line_thickness / 2.0;
            let mut edge = (support - 0.5).min(staff - 0.5);
            for f in fingers.iter() {
                let g = Glyph::Fingering(*f);
                let b = self.font.bbox(g);
                let x = self.head_mid(&n) - b.width() / 2.0;
                // The digit's bottom on the edge (y down; glyph y its baseline).
                let y = edge + b.sw.1;
                self.place(n.part, Item::glyph(g, x, y, n.heads[0].id));
                edge = y - b.ne.1 - 0.5;
            }
        }
    }

    /// Fermatas and ornaments above the note, clear of everything there.
    pub(super) fn draw_ornaments(&mut self) {
        for i in 0..self.notes.len() {
            let n = self.notes[i].clone();
            // A rest takes its scripts too (LilyPond's Script_engraver
            // reads articulations on any rhythmic event): only the
            // fermata is written on rests, centred over the rest drawn.
            if !n.first || (n.rest && n.art & art::FERMATA == 0) {
                continue;
            }
            let rest_mid = if n.rest {
                let drawn = self.out.items.iter().filter(|it| it.id() == n.id).map(|it| it.bounds(self.font)).find(|b| b[0] <= n.x + 0.5 && b[2] >= n.x - 0.5);
                match drawn {
                    Some(b) => Some((b[0] + b[2]) / 2.0),
                    None => continue,
                }
            } else {
                None
            };
            // LilyPond's script-priority order outwards (turn and mordent
            // 0, trill 150, fermata 175, bowings 180), each `padding` above
            // what is there (0.4 for the fermata, 0.2 for the rest) and
            // staff-padding (0.25) above the staff. The fermata has an
            // `outside-staff-priority` (75, `script.scm`), so from it on
            // the scripts are stacked outside the staff with the other
            // marks, each later one just above the one before
            // (`Script_column::order_grobs`: the previous priority + 0.1).
            let mut outside: Option<f32> = None;
            for (bit, g, padding) in [
                (art::MORDENT, Glyph::Mordent, 0.2),
                (art::TURN, Glyph::Turn, 0.2),
                (art::TRILL, Glyph::Trill, 0.2),
                (art::FERMATA, Glyph::FermataAbove, 0.4),
                (art::DOWN_BOW, Glyph::DownBow, 0.2),
                (art::UP_BOW, Glyph::UpBow, 0.2),
            ] {
                if n.art & bit == 0 {
                    continue;
                }
                let b = self.font.bbox(g);
                let x = rest_mid.unwrap_or_else(|| self.head_mid(&n)) - (b.sw.0 + b.ne.0) / 2.0;
                // Side position (`side-position-interface.cc`
                // `aligned_side`): `staff-padding` above the staff, then
                // `padding` clear of the support's skylines (everything
                // already in the staff, the scripts before included),
                // measured with `horizon-padding` 0.1.
                let top = self.top(n.part);
                let item = Item::glyph(g, x, top - 0.25 + b.sw.1, n.id);
                let me = crate::shape::item_pair(&item, self.font);
                let support = self.sky[n.part].pair();
                let mut rise = me.down.padded(SCRIPT_HORIZON_PADDING).distance(&support.up, 0.0) + padding as f64;
                // `add-stem-support`: the note's own stem pointing this way
                // counts at its full height across the script's width
                // (`skyp[dir].set_minimum_height (max_height)`).
                let bottom = item.bounds(self.font)[3];
                if n.has_stem() && n.stem_up {
                    rise = rise.max((bottom - (self.notes[i].stem_end - padding)) as f64);
                }
                // The staff joins the support (`include_staff`): its extent
                // reaches half a line's thickness past the outer line.
                let staff = top - self.font.defaults.staff_line_thickness / 2.0;
                rise = rise.max((bottom - (staff - padding.max(0.25))) as f64);
                let item = if rise.is_finite() && rise > 0.0 { item.translated(0.0, -rise as f32) } else { item };
                // `avoid-slur`: the trill outside, the turn inside (the slur
                // drawn next encompasses it), the rest around; moved once
                // the slurs are drawn.
                let avoid = match bit {
                    art::TURN => None,
                    art::TRILL => Some(AvoidSlur::Outside),
                    _ => Some(AvoidSlur::Around),
                };
                outside = match outside {
                    None if bit == art::FERMATA => Some(priority::FERMATA),
                    None => None,
                    Some(p) => Some(p + 0.1),
                };
                match (outside, avoid) {
                    (Some(p), Some(a)) => self.outside_slur.push((item, n.id, a, p)),
                    (Some(p), None) => {
                        let mut o = Outside::new(n.part, p, true, 0.0);
                        o.items.push(item);
                        self.outside(o);
                    }
                    (None, a) => {
                        if let Some(a) = a {
                            self.around_slur.push((self.out.items.len(), n.id, n.part, true, a));
                        }
                        self.place(n.part, item);
                    }
                }
            }
        }
    }

    /// Tremolos between two notes: three strokes between their stems (or
    /// between the heads of whole notes), slanted as the heads go, apart
    /// from the stems; glissandi: a line from each head to the next
    /// note's (to the system's end when that note is on the next).
    pub(super) fn draw_tremolos_and_glissandi(&mut self) {
        let thick = self.font.defaults.beam_thickness;
        let gap = 0.75;
        for i in 0..self.notes.len() {
            let n = self.notes[i].clone();
            if n.rest || n.heads.is_empty() {
                continue;
            }
            let next = self.notes.iter().position(|o| o.home == n.home && o.voice == n.voice && o.start == n.start + n.dur && !o.rest && !o.heads.is_empty());
            if n.trem == 1 {
                if let Some(j) = next.filter(|&j| self.notes[j].trem == 2) {
                    let m = self.notes[j].clone();
                    let stems = n.has_stem() && m.has_stem();
                    // Between the stems, a little from each; or the heads.
                    let (x0, x1, y0, y1) = if stems {
                        let mid = |o: &Note| {
                            let head = self.y(o.part, if o.stem_up { o.heads[o.heads.len() - 1].pos } else { o.heads[0].pos });
                            (head + o.stem_end) / 2.0
                        };
                        (n.stem_x + 0.5, m.stem_x - 0.5, mid(&n), mid(&m))
                    } else {
                        let y = |o: &Note| self.y(o.part, o.heads[o.heads.len() - 1].pos) - 2.0;
                        (n.x + HEAD_W + 0.4, m.x - 0.4, y(&n), y(&m))
                    };
                    if x1 > x0 {
                        // Slant gently with the heads (at most a space).
                        let rise = (y1 - y0).clamp(-1.0, 1.0);
                        let strokes = n.strokes.clamp(1, 4);
                        for k in 0..strokes {
                            let dy = (k as f32 - (strokes as f32 - 1.0) / 2.0) * gap;
                            let (a, b) = (y0 + dy, y0 + rise + dy);
                            self.push(Item::Quad { p: [pt(x0, a - thick / 2.0), pt(x1, b - thick / 2.0), pt(x1, b + thick / 2.0), pt(x0, a + thick / 2.0)], id: n.id });
                        }
                    }
                }
            }
            if n.gliss {
                // LilyPond's Glissando `bound-details`: from the head (or
                // its dots, `start-at-dot`) to the next head (or its
                // accidental, `end-on-accidental`), `padding` 0.5 each end.
                let head_right = n.x + self.width(n.head_glyph()) + n.heads.iter().map(|h| h.shift.max(0.0)).fold(0.0f32, f32::max);
                let dots_right = if n.value.dots > 0 { head_right + 0.25 + (n.value.dots as f32 - 1.0) * 0.5 + self.width(Glyph::Dot) } else { head_right };
                let right = dots_right + GLISS_PADDING;
                match next {
                    Some(j) => {
                        let m = self.notes[j].clone();
                        let left = m.x + m.heads.iter().filter(|h| h.accidental.is_some()).map(|h| h.acc_x).fold(0.0f32, f32::min) - GLISS_PADDING;
                        for k in 0..n.heads.len().min(m.heads.len()).max(1) {
                            let (h0, h1) = (&n.heads[k.min(n.heads.len() - 1)], &m.heads[k.min(m.heads.len() - 1)]);
                            let (ya, yb) = (self.y(n.part, h0.pos), self.y(m.part, h1.pos));
                            if left > right {
                                self.gliss_line(right, ya, left, yb, n.wavy, n.id);
                                if k == 0 {
                                    self.gliss_words(right, ya, left, yb, n.id);
                                }
                            }
                        }
                    }
                    None => {
                        // On to the next system: to this one's end, level.
                        let end = self.ms.last().map(|m| m.x1).unwrap_or(right) - 0.5;
                        if end > right {
                            for h in &n.heads {
                                let y = self.y(n.part, h.pos);
                                self.gliss_line(right, y, end, y, n.wavy, n.id);
                            }
                        }
                    }
                }
            }
        }
    }

    /// "gliss." along a glissando's line, just above it, where it fits.
    fn gliss_words(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, id: u64) {
        const SIZE: f32 = 1.4;
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        let w = crate::display::text_width("gliss.", SIZE, false);
        if len < w + 1.5 {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        // Centred along the line, lifted off it (the normal pointing up).
        let lift = 0.45;
        let (cx, cy) = (x0 + dx / 2.0 + uy * lift, y0 + dy / 2.0 - ux * lift);
        self.push(Item::Text { text: "gliss.".into(), at: pt(cx, cy), size: SIZE, italic: true, bold: false, anchor: 1, id, angle: uy.atan2(ux) });
    }

    /// A glissando's line: straight, or a wave along it (a space and a
    /// half from crest to crest, a quarter-space either side).
    fn gliss_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, wavy: bool, id: u64) {
        if !wavy {
            self.push(Item::line(x0, y0, x1, y1, 0.14, id));
            return;
        }
        let (dx, dy) = (x1 - x0, y1 - y0);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.1 {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let (wave, amp) = (1.5, 0.25);
        // Whole waves only, so it ends on the line.
        let waves = (len / wave).round().max(1.0);
        let steps = (waves * 12.0) as usize;
        let at = |k: usize| {
            let t = k as f32 / steps as f32;
            let off = amp * (t * waves * std::f32::consts::TAU).sin();
            (x0 + dx * t - uy * off, y0 + dy * t + ux * off)
        };
        let mut prev = at(0);
        for k in 1..=steps {
            let p = at(k);
            self.push(Item::line(prev.0, prev.1, p.0, p.1, 0.16, id));
            prev = p;
        }
    }
}
