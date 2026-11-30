//! Voices: moving the selected notes to another voice, swapping two
//! voices over a passage, and leaving rests out of the upper voices.

use super::*;
use edit::voices as ev;

/// What a voice move takes: every head of a passage's notes, the picked
/// heads, one head, or a whole note or chord.
enum Chosen {
    Passage(Range),
    Heads(Vec<Id>),
    Event(Id),
}

impl Editor {
    /// Moves the selected notes into voice `voice` (1 to 4) of their staff:
    /// a passage's, the picked notes, or the selected note or chord (one
    /// head of a chord moves alone). Notes land where they were: over
    /// rests, or joining a chord of the same rhythm; where the voice has
    /// other notes, they stay. Notes in tuplets stay too.
    pub fn move_to_voice(&mut self, voice: u8) -> Result<(), String> {
        let voice = voice.clamp(1, 4);
        let chosen = if !self.picked.is_empty() {
            Chosen::Heads(self.picked.clone())
        } else if let Some(r) = self.range {
            Chosen::Passage(r)
        } else if let Some(id) = self.selection {
            let (_, e) = self.event_of(id).ok_or("Select notes first")?;
            if e.id == id { Chosen::Event(id) } else { Chosen::Heads(vec![id]) }
        } else {
            return Err("Select notes first".into());
        };
        let pick = |e: &Event, h: &Head| match &chosen {
            Chosen::Passage(r) => e.start >= r.from && e.start < r.to,
            Chosen::Heads(hs) => hs.contains(&h.id),
            Chosen::Event(id) => e.id == *id,
        };
        let lanes: Vec<usize> = match &chosen {
            Chosen::Passage(r) => (r.lane_from..=r.lane_to).collect(),
            _ => (0..self.movement().map_or(0, |m| m.lanes.len())).collect(),
        };
        let (mut moved, mut blocked) = (0, 0);
        self.transact(&format!("Move to voice {voice}"), |m, ids| {
            let bars = edit::bar_starts(m);
            let n = m.lanes.len();
            for &li in lanes.iter().filter(|&&li| li < n) {
                // Only staves with something to move get the voice.
                let any = m.lanes[li].voices.iter().filter(|v| v.index != voice).any(|v| v.events.iter().any(|e| !e.is_rest() && e.heads.iter().any(|h| pick(e, h))));
                if !any {
                    continue;
                }
                let Some(di) = voice_slot(m, li, voice, true, ids) else { continue };
                for si in 0..m.lanes[li].voices.len() {
                    if si == di {
                        continue;
                    }
                    let (src, dst) = (&m.lanes[li].voices[si], &m.lanes[li].voices[di]);
                    // Notes in tuplets stay (their tuplet is their voice's).
                    let tuplets = src.tuplets.clone();
                    let in_tuplet = |e: &Event| edit::tuplets::tuplet_at(&tuplets, e.start).is_some();
                    let skipped = src.events.iter().filter(|e| !e.is_rest() && in_tuplet(e) && e.heads.iter().any(|h| pick(e, h))).count();
                    let r = ev::move_to_voice(&src.events, &dst.events, |e, h| pick(e, h) && !in_tuplet(e), src.index == 1, dst.index == 1, &bars, ids);
                    blocked += r.blocked + skipped;
                    if r.moved == 0 {
                        continue;
                    }
                    moved += r.moved;
                    put(m, li, si, r.from);
                    put(m, li, di, r.to);
                }
                // A voice made for nothing goes again.
                let l = &mut m.lanes[li];
                l.voices.retain(|v| v.index == 1 || !v.events.is_empty());
            }
            moved > 0
        });
        if moved == 0 {
            return Err(if blocked > 0 { format!("Voice {voice} has other notes there") } else { "Nothing to move".into() });
        }
        self.status = match blocked {
            0 => format!("Moved to voice {voice}"),
            n => format!("Moved to voice {voice}; {n} stayed (voice {voice} has other notes there, or a tuplet)"),
        };
        Ok(())
    }

    /// Swaps voices `a` and `b` over the selected passage, on each of its
    /// staves.
    pub fn swap_voices(&mut self, a: u8, b: u8) -> Result<(), String> {
        let r = self.range.ok_or("Select a passage first")?;
        let mut refused = false;
        let ok = self.transact(&format!("Swap voices {a} and {b}"), |m, ids| {
            let bars = edit::bar_starts(m);
            let mut any = false;
            for li in r.lane_from..=r.lane_to.min(m.lanes.len().saturating_sub(1)) {
                let has = |i: u8| m.lanes[li].voices.iter().any(|v| v.index == i && v.events.iter().any(|e| e.start >= r.from && e.start < r.to && !e.is_rest()));
                if !has(a) && !has(b) {
                    continue;
                }
                let (Some(ai), Some(bi)) = (voice_slot(m, li, a, true, ids), voice_slot(m, li, b, true, ids)) else { continue };
                let (va, vb) = (&m.lanes[li].voices[ai], &m.lanes[li].voices[bi]);
                let Some((na, nb)) = ev::swap_passage(&va.events, &vb.events, r.from, r.to, a == 1, b == 1, &bars, ids) else {
                    refused = true;
                    continue;
                };
                // Their tuplets in the passage go with them.
                let inside = |t: &Tuplet| t.start >= r.from && t.start < r.to;
                let (ta, tb) = (va.tuplets.clone(), vb.tuplets.clone());
                let mix = |keep: &[Tuplet], take: &[Tuplet]| keep.iter().filter(|t| !inside(t)).chain(take.iter().filter(|t| inside(t))).cloned().collect::<Vec<_>>();
                m.lanes[li].voices[ai].tuplets = mix(&ta, &tb);
                m.lanes[li].voices[bi].tuplets = mix(&tb, &ta);
                put(m, li, ai, na);
                put(m, li, bi, nb);
                m.lanes[li].voices.retain(|v| v.index == 1 || !v.events.is_empty());
                any = true;
            }
            any
        });
        if !ok {
            return Err(if refused { "A note crosses the passage's edge: select whole notes".into() } else { format!("No music in voices {a} or {b} there") });
        }
        self.status = format!("Swapped voices {a} and {b}");
        Ok(())
    }

    /// Leaves the rests of voices 2 to 4 in the selected passage unwritten:
    /// where those voices are silent, nothing is shown.
    pub fn remove_voice_rests(&mut self) -> Result<(), String> {
        let r = self.range.ok_or("Select a passage first")?;
        let ok = self.edit_range_voices("Remove rests", |evs, index, _| {
            if index == 1 {
                return None;
            }
            let events = ev::remove_rests(evs, r.from, r.to)?;
            Some(EditResult { events, focus: None, from: r.from, to: r.to, caret: r.from })
        });
        if !ok {
            return Err("No rests in voices 2 to 4 there".into());
        }
        self.status = "Rests of voices 2–4 removed".into();
        Ok(())
    }
}

/// A voice's new events, its tuplets kept to those still whole.
fn put(m: &mut Movement, lane: usize, voice: usize, events: Vec<Event>) {
    let v = &mut m.lanes[lane].voices[voice];
    v.events = Arc::new(events);
    v.tuplets = edit::tuplets::sanitize(&v.events, &v.tuplets);
}
