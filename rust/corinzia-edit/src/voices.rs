//! Moving music between the voices of a staff: notes to another voice,
//! two voices' passages swapped, rests left out of the upper voices.
//!
//! Voice 1 runs without gaps (rests fill it, `fill`); voices 2 to 4 may
//! have gaps where they are silent and not written.

use crate::note_input::{insert_event, make_event, merge_rests};
use crate::Ids;
use corinzia_model::{Event, EventKind};
use corinzia_score::Frac;

/// The two voices after a move, and how many notes moved or could not
/// (the other voice had different notes there).
#[derive(Debug, Clone)]
pub struct VoiceMove {
    pub from: Vec<Event>,
    pub to: Vec<Event>,
    pub moved: usize,
    pub blocked: usize,
}

/// Moves the notes of `src` that `pick` chooses (by event and head) into
/// `dst`; a chord with only some heads chosen sends just those, the rest
/// staying.
/// Each lands where it was: over rests or nothing; onto a note or chord
/// of the same start and length it joins as a chord; where other notes
/// sound it stays (`blocked`). What it leaves becomes a rest; in voices
/// 2 to 4, a bar left with only rests loses them. `bars`: the bar starts.
pub fn move_to_voice(src: &[Event], dst: &[Event], pick: impl Fn(&Event, &corinzia_model::Head) -> bool, src_fill: bool, dst_fill: bool, bars: &[Frac], ids: &mut Ids) -> VoiceMove {
    let mut from = src.to_vec();
    let mut to = dst.to_vec();
    let (mut moved, mut blocked) = (0, 0);
    let (mut lo, mut hi) = (None::<Frac>, Frac::ZERO);
    for whole in src.iter().filter(|e| !e.is_rest()) {
        let chosen: Vec<corinzia_model::Head> = whole.heads.iter().filter(|h| pick(whole, h)).cloned().collect();
        if chosen.is_empty() {
            continue;
        }
        let partial = chosen.len() < whole.heads.len();
        let mut part = whole.clone();
        if partial {
            // Just these heads, as a note of their own (the graces stay).
            part.id = ids.next();
            part.heads = chosen;
            part.graces.clear();
            part.kind = if part.heads.len() > 1 { EventKind::Chord } else { EventKind::Note };
        }
        let e = &part;
        let (s, t) = (e.start, e.end());
        let sounding: Vec<usize> = (0..to.len()).filter(|&i| !to[i].is_rest() && to[i].start < t && to[i].end() > s).collect();
        match sounding.as_slice() {
            [] => to = insert_event(&to, e.clone(), dst_fill, ids).events,
            [i] if to[*i].start == s && to[*i].duration == e.duration => {
                let d = &mut to[*i];
                for h in &e.heads {
                    if !d.heads.iter().any(|x| x.pitch.midi_key() == h.pitch.midi_key()) {
                        d.heads.push(h.clone());
                    }
                }
                d.heads.sort_by_key(|h| h.pitch.midi_key());
                d.kind = if d.heads.len() > 1 { EventKind::Chord } else { EventKind::Note };
                d.articulations |= e.articulations;
                d.graces.extend(e.graces.iter().cloned());
            }
            _ => {
                blocked += 1;
                continue;
            }
        }
        // What it leaves: the other heads, or a rest.
        if let Some(k) = from.iter().position(|x| x.id == whole.id) {
            if partial {
                let x = &mut from[k];
                x.heads.retain(|h| !e.heads.iter().any(|m| m.id == h.id));
                x.kind = if x.heads.len() > 1 { EventKind::Chord } else { EventKind::Note };
            } else {
                from[k] = make_event(ids, s, e.duration, &[], 0);
            }
        }
        moved += 1;
        lo = Some(lo.map_or(s, |l: Frac| l.min(s)));
        hi = hi.max(t);
    }
    if let Some(lo) = lo {
        let (a, b) = (bar_of(bars, lo), bar_after(bars, hi));
        if !src_fill {
            drop_silent_bars(&mut from, bars, a, b);
        }
        merge_rests(&mut from, a, b, bars);
        merge_rests(&mut to, a, b, bars);
    }
    VoiceMove { from, to, moved, blocked }
}

/// Swaps two voices' music starting in `[from, to)`; `None` if a note
/// of either crosses into the passage from before it or out past its end
/// (the passage would not swap cleanly), or both are empty there.
/// Voice 1's side gets rests where the other voice was silent.
#[allow(clippy::too_many_arguments)]
pub fn swap_passage(a: &[Event], b: &[Event], from: Frac, to: Frac, a_fill: bool, b_fill: bool, bars: &[Frac], ids: &mut Ids) -> Option<(Vec<Event>, Vec<Event>)> {
    let crosses = |v: &[Event]| v.iter().any(|e| !e.is_rest() && ((e.start < from && e.end() > from) || (e.start < to && e.end() > to)));
    if crosses(a) || crosses(b) {
        return None;
    }
    let inside = |e: &Event| e.start >= from && e.start < to;
    let (a_in, a_out): (Vec<Event>, Vec<Event>) = a.iter().cloned().partition(inside);
    let (b_in, b_out): (Vec<Event>, Vec<Event>) = b.iter().cloned().partition(inside);
    if a_in.iter().chain(&b_in).all(|e| e.is_rest()) {
        return None;
    }
    let build = |mut keep: Vec<Event>, moved: Vec<Event>, fill: bool, ids: &mut Ids| {
        // Rests crossing in from before the passage are cut at its start.
        for e in keep.iter_mut().filter(|e| e.is_rest() && e.start < from && e.end() > from) {
            e.duration = from - e.start;
        }
        keep.extend(moved);
        keep.sort_by_key(|e| e.start);
        if fill {
            fill_between(&mut keep, from, to, ids);
        } else {
            drop_silent_bars(&mut keep, bars, bar_of(bars, from), bar_after(bars, to));
        }
        merge_rests(&mut keep, from, to, bars);
        keep
    };
    let new_a = build(a_out, b_in, a_fill, ids);
    let new_b = build(b_out, a_in, b_fill, ids);
    Some((new_a, new_b))
}

/// Takes out the rests starting in `[from, to)`: in voices 2 to 4, where
/// the voice is silent it is then not written at all. `None` if none.
pub fn remove_rests(list: &[Event], from: Frac, to: Frac) -> Option<Vec<Event>> {
    let out: Vec<Event> = list.iter().filter(|e| !(e.is_rest() && e.start >= from && e.start < to)).cloned().collect();
    (out.len() < list.len()).then_some(out)
}

/// The start of the bar holding `at`.
fn bar_of(bars: &[Frac], at: Frac) -> Frac {
    bars.iter().copied().filter(|b| *b <= at).max().unwrap_or(Frac::ZERO)
}

/// The first bar start at or after `at` (`at` itself past the last).
fn bar_after(bars: &[Frac], at: Frac) -> Frac {
    bars.iter().copied().find(|b| *b >= at).unwrap_or(at)
}

/// Bars in `[from, to)` holding only rests lose them.
fn drop_silent_bars(v: &mut Vec<Event>, bars: &[Frac], from: Frac, to: Frac) {
    let mut starts: Vec<Frac> = bars.iter().copied().filter(|b| *b >= from && *b < to).collect();
    if starts.first() != Some(&from) {
        starts.insert(0, from);
    }
    for (k, &s) in starts.iter().enumerate() {
        let e = starts.get(k + 1).copied().unwrap_or(to);
        let in_bar = |x: &Event| x.start >= s && x.start < e;
        if v.iter().filter(|x| in_bar(x)).all(|x| x.is_rest()) {
            v.retain(|x| !in_bar(x));
        }
    }
}

/// Rests in the gaps of `[from, to)`.
fn fill_between(v: &mut Vec<Event>, from: Frac, to: Frac, ids: &mut Ids) {
    v.sort_by_key(|e| e.start);
    let mut cur = from;
    let mut gaps = Vec::new();
    for e in v.iter().filter(|e| e.end() > from && e.start < to) {
        if e.start > cur {
            gaps.push(make_event(ids, cur, e.start - cur, &[], 0));
        }
        cur = cur.max(e.end());
    }
    if cur < to {
        gaps.push(make_event(ids, cur, to - cur, &[], 0));
    }
    v.extend(gaps);
    v.sort_by_key(|e| e.start);
}
