//! The music prepared for engraving: clefs and keys, measures, and the
//! score's events split at barlines into notatable notes.

use super::*;

// ------------------------------------------------------------- pitch & clef --
pub(super) fn diatonic(p: &Pitch) -> i32 {
    p.step as i32 + 7 * p.octave as i32
}

use corinzia_score::score::clef::spec as clef_spec;
use corinzia_score::score::Event;

/// Diatonic step (step + 7 * octave) on the clef's middle line.
pub fn clef_middle(clef: &str) -> i32 {
    corinzia_score::score::clef::middle(clef)
}

pub(super) fn clef_glyph(clef: &str) -> (Glyph, f32) {
    // (glyph, y of its origin below the top line: the line it sits on)
    let (sign, line, octave) = clef_spec(clef);
    let y = (5 - line) as f32;
    let g = match (sign, octave) {
        ('P', _) => return (Glyph::PercussionClef, 2.0),
        ('F', -1) => Glyph::FClef8vb,
        ('F', 1) => Glyph::FClef8va,
        ('F', -2) => Glyph::FClef15mb,
        ('F', _) => Glyph::FClef,
        ('C', _) => Glyph::CClef,
        (_, -1) => Glyph::GClef8vb,
        (_, 1) => Glyph::GClef8va,
        (_, -2) => Glyph::GClef15mb,
        (_, 2) => Glyph::GClef15ma,
        _ => Glyph::GClef,
    };
    (g, y)
}

/// Alteration the key signature gives a step (0 = C .. 6 = B).
pub(super) fn key_alter(fifths: i32, step: u8) -> i8 {
    const SHARPS: [u8; 7] = [3, 0, 4, 1, 5, 2, 6]; // F C G D A E B
    const FLATS: [u8; 7] = [6, 2, 5, 1, 4, 0, 3]; // B E A D G C F
    if fifths > 0 && SHARPS[..fifths.min(7) as usize].contains(&step) {
        1
    } else if fifths < 0 && FLATS[..(-fifths).min(7) as usize].contains(&step) {
        -1
    } else {
        0
    }
}

/// Staff positions (half-spaces above the middle line) of key-signature
/// accidentals in this clef.
pub(super) fn key_positions(fifths: i32, clef: &str) -> Vec<(i32, Glyph)> {
    const SHARPS_TREBLE: [i32; 7] = [4, 1, 5, 2, -1, 3, 0];
    const FLATS_TREBLE: [i32; 7] = [0, 3, -1, 2, -2, 1, -3];
    let mut shift = (clef_middle("treble") - clef_middle(clef)).rem_euclid(7);
    if shift > 3 {
        shift -= 7;
    }
    let (list, g) = if fifths >= 0 { (SHARPS_TREBLE, Glyph::Sharp) } else { (FLATS_TREBLE, Glyph::Flat) };
    list.iter().take(fifths.unsigned_abs().min(7) as usize).map(|p| (p + shift, g)).collect()
}

pub(super) fn accidental_glyph(alter: i8) -> Glyph {
    match alter {
        -2 => Glyph::DoubleFlat,
        -1 => Glyph::Flat,
        1 => Glyph::Sharp,
        2 => Glyph::DoubleSharp,
        _ => Glyph::Natural,
    }
}

/// `base-shortest-duration`: the reference never exceeds a dotted eighth.
pub(super) const BASE_SHORTEST: Frac = Frac { num: 3, den: 16 };

/// The movement's common shortest duration: the shortest note of each bar,
/// the one most bars have (the shorter on a tie), capped at
/// `BASE_SHORTEST`.
pub(super) fn common_shortest(ms: &[Measure], notes: &[Note]) -> Frac {
    let mut count: Vec<(Frac, usize)> = Vec::new();
    for mi in 0..ms.len() {
        let Some(d) = notes.iter().filter(|n| n.measure == mi && !n.whole_bar).map(|n| n.dur).min() else { continue };
        match count.iter_mut().find(|c| c.0 == d) {
            Some(c) => c.1 += 1,
            None => count.push((d, 1)),
        }
    }
    let best = count.iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0))).map(|c| c.0);
    best.map_or(BASE_SHORTEST, |d| d.min(BASE_SHORTEST))
}

pub(super) fn measures(s: &Score) -> Vec<Measure> {
    let mut meters = s.meter.clone();
    meters.sort_by_key(|a| a.at);
    let mut keys = s.keys.clone();
    keys.sort_by_key(|a| a.at);
    let mut out: Vec<Measure> = Vec::new();
    let mut at = Frac::ZERO;
    // The signature in force in the bar before, shown or hidden. A time
    // signature is written only where it changes: a hidden one hides its
    // restatements too (a 4/4 hidden at the start stays hidden through
    // later 4/4 entries), and the first different one is written.
    let mut prev_sig: Option<(i64, i64, bool)> = None;
    while at < s.length && out.len() < 100_000 {
        let m = meters.iter().rev().find(|m| m.at <= at).copied();
        let (mut num, mut den) = m.map(|m| (m.num.max(1), m.den.max(1))).unwrap_or((4, 4));
        let mut len = Frac::new(num, den);
        let mut phase = Frac::ZERO;
        let mut beams = m.map(|m| m.beams).unwrap_or([0; 8]);
        let mut hidden = m.is_some_and(|m| m.hidden);
        let mut common = m.is_some_and(|m| m.common);
        // A pickup is written with the following meter's signature, its
        // beats counted back from that bar's end.
        if let Some(pm) = m.filter(|m| m.pickup) {
            if let Some(next) = meters.iter().find(|x| x.at > pm.at && !x.pickup) {
                (num, den) = (next.num.max(1), next.den.max(1));
                beams = next.beams;
                hidden = next.hidden;
                common = next.common;
                let full = Frac::new(num, den);
                phase = if full > len { full - len } else { Frac::ZERO };
            }
        }
        if let Some(next) = meters.iter().find(|x| x.at > at && x.at < at + len) {
            len = next.at - at;
        }
        if at + len > s.length {
            len = s.length - at;
        }
        let prev = out.last();
        let show_time = !hidden && prev_sig != Some((num, den, common));
        prev_sig = Some((num, den, common));
        let meter = m.and_then(|m| s.meter.iter().position(|x| x.at == m.at));
        let hidden_time = hidden && m.is_some_and(|m| m.at == at);
        let key = keys.iter().rev().find(|k| k.at <= at).copied();
        // A staff whose key shift changes here (an instrument change) shows
        // the key again.
        let shift_changes = prev.is_some() && s.parts.iter().any(|p| p.key_shifts.iter().any(|(t, _)| *t == at));
        let key_changed = match (prev, key) {
            (None, k) => k.or(Some(Key { at: Frac::ZERO, fifths: 0, minor: false })),
            (Some(p), Some(k)) if k.at > p.start => Some(k),
            _ if shift_changes => Some(key.unwrap_or(Key { at: Frac::ZERO, fifths: 0, minor: false })),
            _ => None,
        };
        out.push(Measure { start: at, len, num, den, show_time, meter, hidden_time, common, key: key_changed, x0: 0.0, x1: 0.0, last: false, shortest: BASE_SHORTEST, stretch: 0.0, squeeze: 0.0, lead: (0.0, 0.0), phase, number: 0, multi: 1, beams });
        at = at + len;
    }
    if let Some(m) = out.last_mut() {
        m.last = true;
    }
    let first = if out.first().is_some_and(|m| !m.phase.is_zero()) { 0 } else { 1 };
    for (i, m) in out.iter_mut().enumerate() {
        m.number = i + first;
    }
    out
}

/// A bar's beam groups (in 1/den): the meter's own, else LilyPond's for
/// 5/8 (3+2), 7/8 (2+2+3) and 8/8 (3+3+2); None: by `beam_beat`.
/// Which beam window of its bar a position (from the bar's written start)
/// falls in: by the bar's groups, or windows of `uniform`.
pub(super) fn beam_window(m: &Measure, rel: Frac, uniform: Frac) -> i64 {
    corinzia_score::beams::window(m.num, m.den, &m.beams, rel, uniform)
}

/// The beat rests are split on: the dotted quarter in compound meters,
/// else the signature's unit.
pub(super) fn beat_of(num: i64, den: i64) -> Frac {
    if den >= 8 && num % 3 == 0 && num > 3 {
        Frac::new(3, den)
    } else {
        Frac::new(1, den.max(1))
    }
}

/// A staff's key: the score's, moved for a transposing instrument.
/// A staff's key at `at`: the score's, moved by the staff's key shift then.
pub(super) fn part_key(s: &Score, part: usize, fifths: i32, at: Frac) -> i32 {
    match s.parts.get(part).map(|p| p.key_shift_at(at)).unwrap_or(0) {
        0 => fifths,
        by => {
            let mut f = fifths + by;
            while f > 7 {
                f -= 12;
            }
            while f < -7 {
                f += 12;
            }
            f
        }
    }
}

pub(super) fn key_at(s: &Score, at: Frac) -> i32 {
    s.keys.iter().filter(|k| k.at <= at).max_by(|a, b| a.at.cmp(&b.at)).map(|k| k.fifths).unwrap_or(0)
}

/// A notehead in another shape (percussion), for the value's head.
pub(super) fn shaped_head(g: Glyph, shape: u8) -> Glyph {
    use Glyph::*;
    let k = match g {
        NoteheadWhole | NoteheadDoubleWhole | NoteheadDoubleWholeSquare => 2,
        NoteheadHalf => 1,
        _ => 0,
    };
    let set = match shape {
        1 => [NoteheadXBlack, NoteheadXHalf, NoteheadXWhole],
        2 => [NoteheadCircleX, NoteheadCircleXHalf, NoteheadCircleXWhole],
        3 => [NoteheadDiamondBlack, NoteheadDiamondHalf, NoteheadDiamondWhole],
        4 => [NoteheadTriangleBlack, NoteheadTriangleHalf, NoteheadTriangleWhole],
        _ => return g,
    };
    set[k]
}

/// Every voice's explicit tuplets as (part, voice index, tuplet): a note's
/// `tuplets` index this list.
pub(super) fn tuplet_list(score: &Score) -> Vec<(usize, u8, corinzia_score::score::Tuplet)> {
    let mut out = Vec::new();
    for (pi, part) in score.parts.iter().enumerate() {
        for v in &part.voices {
            let mut ts = v.tuplets.clone();
            ts.sort_by(|a, b| a.start.cmp(&b.start).then(b.length.cmp(&a.length)));
            out.extend(ts.into_iter().filter(|t| t.actual > 0 && t.normal > 0 && t.length > Frac::ZERO).map(|t| (pi, v.index, t)));
        }
    }
    out
}

/// `events` with rests in the gaps between them (and before the first and
/// after the last, to `length`); `None` when nothing is missing.
fn fill_gaps(events: &[Event], length: Frac) -> Option<Vec<Event>> {
    let mut sorted: Vec<&Event> = events.iter().collect();
    sorted.sort_by_key(|e| e.start);
    let rest = |start: Frac, dur: Frac| Event { strings: vec![], id: 0, start, dur, pitches: Vec::new(), art: 0, dynamic: None, spans: 0, lyrics: Vec::new(), graces: Vec::new(), fingering: Vec::new() };
    let mut gaps = Vec::new();
    let mut t = Frac::ZERO;
    for e in &sorted {
        if e.start > t {
            gaps.push(rest(t, e.start - t));
        }
        t = t.max(e.start + e.dur);
    }
    if t < length {
        gaps.push(rest(t, length - t));
    }
    if gaps.is_empty() {
        return None;
    }
    let mut out: Vec<Event> = events.to_vec();
    out.extend(gaps);
    out.sort_by_key(|e| e.start);
    Some(out)
}

pub(super) fn split(score: &Score, ms: &[Measure]) -> Vec<Note> {
    let tuplets = tuplet_list(score);
    let clefs_at = |part: &Part, at: Frac| -> String {
        part.clefs.iter().filter(|c| c.at <= at).max_by(|a, b| a.at.cmp(&b.at)).map(|c| c.clef.clone()).unwrap_or(part.clef.clone())
    };
    let mut out = Vec::new();
    for (pi, part) in score.parts.iter().enumerate() {
        let first_voice = part.voices.iter().map(|v| v.index).min();
        for v in &part.voices {
            // The staff's first voice is never left with an unwritten gap:
            // time no event covers is written as rests, so every bar adds
            // up (a half note alone in a 4/4 bar gets its half rest).
            let filled = (Some(v.index) == first_voice).then(|| fill_gaps(&v.events, score.length)).flatten();
            let events: &[Event] = filled.as_deref().unwrap_or(&v.events);
            // Tremolos between two notes: each written at their combined value.
            let pairs: Vec<(Frac, Frac)> = events
                .iter()
                .filter(|e| e.spans & span::TREM_PAIR != 0 && !e.pitches.is_empty())
                .filter_map(|e| events.iter().find(|o| o.start == e.start + e.dur && !o.pitches.is_empty()).map(|o| (e.start, o.start)))
                .collect();
            for e in events {
                let end = e.start + e.dur;
                let mut first = true;
                let trem = if pairs.iter().any(|p| p.0 == e.start) { 1 } else if pairs.iter().any(|p| p.1 == e.start) { 2 } else { 0 };
                for (mi, m) in ms.iter().enumerate() {
                    let (a, b) = (e.start.max(m.start), end.min(m.start + m.len));
                    if a >= b {
                        continue;
                    }
                    let rest = e.pitches.is_empty();
                    if rest && m.multi > 1 {
                        continue; // the bar's own rest stands for them
                    }
                    // Under an octave line notes are written octaves from where they sound.
                    let ottava = part.lines.iter().find_map(|l| match l.kind {
                        LineKind::Octave(k) if a >= l.from && a < l.to => Some(k as i32 * 7),
                        _ => None,
                    }).unwrap_or(0);
                    // Inside tuplets the written value is the sounding one
                    // times each tuplet's actual/normal.
                    let around: Vec<usize> = (0..tuplets.len())
                        .filter(|&k| tuplets[k].0 == pi && tuplets[k].1 == v.index && a >= tuplets[k].2.start && a < tuplets[k].2.start + tuplets[k].2.length)
                        .collect();
                    let ratio = around.iter().fold(Frac::int(1), |r, &k| r * Frac::new(tuplets[k].2.actual, tuplets[k].2.normal));
                    let whole_bar = rest && around.is_empty() && a == m.start && b == m.start + m.len && m.phase.is_zero();
                    let values = if whole_bar {
                        // A whole bar's rest: a whole rest; a bar as long as
                        // a breve or a longa takes theirs (as LilyPond).
                        let base = if m.len >= Frac::int(4) { -1 } else if m.len >= Frac::int(2) { 0 } else { 1 };
                        vec![NoteValue { base, dots: 0, triplet: false }]
                    } else if !around.is_empty() {
                        decompose((b - a) * ratio)
                    } else if rest {
                        decompose_rest(a - m.start + m.phase, b - a, beat_of(m.num, m.den))
                    } else {
                        decompose(b - a)
                    };
                    // Cross-staff: drawn on another staff of the player, in its clef.
                    let staff = part.cross.iter().find(|c| c.0 == e.id && !rest).map_or(pi, |c| (pi as i64 + c.1 as i64).clamp(0, score.parts.len() as i64 - 1) as usize);
                    let mut t = a;
                    let whole_event = values.len() == 1 && a == e.start && b == end;
                    for (k, nv) in values.iter().enumerate() {
                        let last_piece = k + 1 == values.len() && b == end;
                        let trem = if whole_event { trem } else { 0 };
                        let middle = clef_middle(&clefs_at(&score.parts[staff], t));
                        let mut heads: Vec<Head> = e
                            .pitches
                            .iter()
                            .map(|p| Head {
                                id: p.id,
                                pos: diatonic(p) - ottava - middle,
                                step: p.step,
                                alter: p.alter,
                                dia: diatonic(p) - ottava,
                                tie_out: !last_piece || p.tie,
                                tied_in: false,
                                accidental: None,
                                acc_x: 0.0,
                                shift: 0.0,
                                shape: part.head_shapes.iter().find(|s| s.0 == diatonic(p)).map_or(0, |s| s.1),
                            })
                            .collect();
                        heads.sort_by_key(|h| h.dia);
                        let graces: Vec<GraceGeom> = if first && k == 0 {
                            e.graces
                                .iter()
                                .map(|g| {
                                    let mut hs: Vec<Head> = g
                                        .pitches
                                        .iter()
                                        .map(|p| Head {
                                            id: p.id,
                                            pos: diatonic(p) - ottava - middle,
                                            step: p.step,
                                            alter: p.alter,
                                            dia: diatonic(p) - ottava,
                                            tie_out: false,
                                            tied_in: false,
                                            accidental: None,
                                            acc_x: 0.0,
                                            shift: 0.0,
                                            shape: part.head_shapes.iter().find(|s| s.0 == diatonic(p)).map_or(0, |s| s.1),
                                        })
                                        .collect();
                                    hs.sort_by_key(|h| h.dia);
                                    GraceGeom { id: g.id, heads: hs, base: g.base.max(8), slash: g.slash, slur: g.slur }
                                })
                                .collect()
                        } else {
                            vec![]
                        };
                        let dur = if whole_bar { m.len } else { nv.length() * Frac::new(ratio.den, ratio.num) };
                        out.push(Note {
                            part: staff,
                            home: pi,
                            voice: v.index,
                            measure: mi,
                            start: t,
                            dur,
                            // (A tremolo pair's notes show their combined value.)
                            value: if trem > 0 { NoteValue { base: nv.base / 2, ..*nv } } else { *nv },
                            rest,
                            whole_bar,
                            id: e.id,
                            heads,
                            first,
                            art: e.art,
                            dynamic: e.dynamic.clone(),
                            lyrics: if first { e.lyrics.clone() } else { vec![] },
                            tuplets: around.clone(),
                            graces,
                            beam: if trem > 0 { span::NO_BEAM } else if first && k == 0 { e.spans & span::BEAMS } else { 0 },
                            gliss: last_piece && e.spans & span::GLISS != 0 && !rest,
                            let_ring: last_piece && e.spans & span::LET_RING != 0 && !rest,
                            col_shift: 0.0,
                            trem,
                            strokes: span::strokes(e.spans),
                            bar_style: if rest {
                                part.lines
                                    .iter()
                                    .find_map(|l| {
                                        let kind = match l.kind {
                                            LineKind::BarRepeat(n) => n,
                                            LineKind::Slash => 8,
                                            _ => return None,
                                        };
                                        (a >= l.from && a < l.to).then(|| (kind, ms.iter().filter(|x| x.start >= l.from && x.start < m.start).count() as u16))
                                    })
                                    .unwrap_or((0, 0))
                            } else {
                                (0, 0)
                            },
                            wavy: e.spans & span::WAVY != 0,
                            stem_up: true,
                            beamed: false,
                            stem_x: 0.0,
                            stem_end: 0.0,
                            x: 0.0,
                        });
                        first = false;
                        t = t + dur;
                    }
                }
            }
        }
    }
    // Voice 1 of a part with nothing in a bar gets a whole-bar rest (not
    // an audio track's staff: nothing is written there).
    for pi in (0..score.parts.len()).filter(|&pi| !score.parts[pi].audio) {
        for (mi, m) in ms.iter().enumerate() {
            if !out.iter().any(|n| (n.part == pi || n.home == pi) && n.measure == mi && n.voice == 1) {
                out.push(Note {
                    part: pi,
                    home: pi,
                    voice: 1,
                    measure: mi,
                    start: m.start,
                    dur: m.len,
                    // (A bar as long as a breve or longa: their rest.)
                    value: NoteValue { base: if m.len >= Frac::int(4) { -1 } else if m.len >= Frac::int(2) { 0 } else { 1 }, dots: 0, triplet: false },
                    rest: true,
                    whole_bar: true,
                    id: 0,
                    heads: vec![],
                    first: true,
                    art: 0,
                    dynamic: None,
                    lyrics: vec![],
                    tuplets: vec![],
                    graces: vec![],
                    beam: 0,
                    gliss: false,
                    trem: 0,
                    strokes: 3,
                    bar_style: (0, 0),
                    wavy: false,
                    let_ring: false,
                    col_shift: 0.0,
                    stem_up: true,
                    beamed: false,
                    stem_x: 0.0,
                    stem_end: 0.0,
                    x: 0.0,
                });
            }
        }
    }
    out.sort_by_key(|a| (a.part, a.voice, a.start));
    out
}

pub(super) fn rest_glyph(base: i64) -> Glyph {
    match base {
        -1 => Glyph::RestLonga,
        0 => Glyph::RestDoubleWhole,
        1 => Glyph::RestWhole,
        2 => Glyph::RestHalf,
        4 => Glyph::RestQuarter,
        8 => Glyph::Rest8th,
        16 => Glyph::Rest16th,
        32 => Glyph::Rest32nd,
        _ => Glyph::Rest64th,
    }
}

pub(super) fn flag_glyph(base: i64, up: bool) -> Glyph {
    match (base, up) {
        (8, true) => Glyph::Flag8thUp,
        (8, false) => Glyph::Flag8thDown,
        (16, true) => Glyph::Flag16thUp,
        (16, false) => Glyph::Flag16thDown,
        (32, true) => Glyph::Flag32ndUp,
        (32, false) => Glyph::Flag32ndDown,
        (_, true) => Glyph::Flag64thUp,
        (_, false) => Glyph::Flag64thDown,
    }
}

/// Notes split and prepared (stems, accidentals) for the whole movement.
/// Runs of bars where nothing sounds and nothing changes become one bar
/// standing for them all (LilyPond's compressed multi-measure rests): a
/// run breaks at a key, time, tempo, rehearsal mark, barline, ending,
/// jump, clef change, text or line.
pub(super) fn compress_empty(score: &Score, ms: Vec<Measure>) -> Vec<Measure> {
    let empty = |m: &Measure| {
        let (a, b) = (m.start, m.start + m.len);
        let inside = |t: Frac| t >= a && t < b;
        m.phase.is_zero()
            && score.parts.iter().all(|p| {
                p.voices.iter().all(|v| v.events.iter().all(|e| e.pitches.is_empty() || e.start + e.dur <= a || e.start >= b))
                    && !p.texts.iter().any(|t| inside(t.at))
                    && !p.chords.iter().any(|c| inside(c.at))
                    && !p.clefs.iter().any(|c| inside(c.at) && c.at > Frac::ZERO)
                    && !p.lines.iter().any(|l| l.from < b && l.to > a)
            })
    };
    // Nothing may happen where bar `m` joins the one before.
    let joins = |m: &Measure| {
        let t = m.start;
        m.key.is_none()
            && !m.show_time
            && !m.hidden_time
            && !score.barlines.iter().any(|x| x.at == t)
            && !score.marks.contains(&t)
            && !score.tempo.iter().any(|x| x.at == t)
            && !score.navigation.iter().any(|x| x.at == t)
            && !score.endings.iter().any(|e| e.from <= t && e.to >= t)
            && !score.breaks.iter().any(|b| b.0 == t)
    };
    let mut out: Vec<Measure> = Vec::with_capacity(ms.len());
    for m in ms {
        if let Some(last) = out.last_mut() {
            let last_empty = last.multi > 1 || empty(last);
            if last_empty && empty(&m) && joins(&m) && !score.endings.iter().any(|e| e.from < m.start + m.len && e.to > last.start) {
                last.len = last.len + m.len;
                last.multi += 1;
                last.last = m.last;
                continue;
            }
        }
        out.push(m);
    }
    out
}

pub(super) fn prepared(score: &Score, opt: &Options) -> (Vec<Measure>, Vec<Note>) {
    let mut ms = measures(score);
    if opt.multirest {
        ms = compress_empty(score, ms);
    }
    let notes = split(score, &ms);
    let shortest = common_shortest(&ms, &notes);
    for m in ms.iter_mut() {
        m.shortest = shortest;
    }
    let mut e = Engraver::new(score, opt, ms, notes, true, None);
    e.prepare();
    (e.ms, e.notes)
}
