//! Copy, cut, paste, cues and repeats.

use super::*;

impl Editor {
    // ---------------------------------------------------------- clipboard --
    pub fn has_clip(&self) -> bool {
        self.clip.is_some()
    }

    pub fn copy(&mut self) {
        if self.range.is_none() {
            if let Some(s) = self.selection {
                self.select_elements(&[s], false); // a single note copies as a passage
            }
        }
        let (Some(r), Some(m)) = (self.range, self.movement()) else { return };
        let lanes: Vec<crate::StaffClip> = (r.lane_from..=r.lane_to)
            .filter_map(|li| m.lanes.get(li))
            .map(|l| l.voices.iter().map(|v| (v.index, edit::slice_range(&v.events, r.from, r.to), edit::tuplets::slice(&v.tuplets, r.from, r.to))).collect())
            .collect();
        let length = r.to - r.from;
        let places = m.note_places();
        let inside = |id: &Id| {
            let &(li, vi, at) = places.get(id)?;
            (li >= r.lane_from && li <= r.lane_to && at >= r.from && at < r.to).then(|| (li - r.lane_from, m.lanes[li].voices[vi].index, at - r.from))
        };
        let slurs = m.slurs.iter().filter_map(|s| Some(([inside(&s.from)?, inside(&s.to)?], s.dir))).collect();
        let source = m.lanes.get(r.lane_from).and_then(|l| l.instrument_at(r.from)).and_then(|i| self.project.instrument(i)).map(|i| i.name.clone()).unwrap_or_default();
        self.status = format!("Copied {} {}, {} beats", lanes.len(), if lanes.len() == 1 { "staff" } else { "staves" }, quarters(length));
        self.clip = Some(Clip { lanes, length, slurs, source });
    }

    pub fn cut(&mut self) {
        self.copy();
        self.delete_selection();
    }

    pub fn paste(&mut self) {
        let Some(clip) = self.clip.clone() else { return };
        let Some(m) = self.movement() else { return };
        if m.lanes.is_empty() {
            return;
        }
        // Target: the passage, else the selected note, else the caret.
        let (mut lane0, mut at) = match self.range {
            Some(r) => (r.lane_from, r.from),
            None => (self.caret_lane.min(m.lanes.len() - 1), self.caret),
        };
        if self.range.is_none() {
            if let Some((loc, e)) = self.selection.and_then(|s| self.event_of(s)) {
                lane0 = loc.lane;
                at = e.start;
            }
        }
        let end = at + clip.length;
        let mut last_lane = lane0;
        self.transact("Paste", |m, ids| {
            extend_to(m, end);
            for (i, lane_clip) in clip.lanes.iter().enumerate() {
                let li = lane0 + i;
                if li >= m.lanes.len() {
                    break;
                }
                last_lane = li;
                for (index, events, tuplets) in lane_clip {
                    let Some(vi) = voice_slot(m, li, *index, !events.is_empty(), ids) else { continue };
                    let evs = m.lanes[li].voices[vi].events.clone();
                    let r = edit::paste_events(&evs, events, at, clip.length, *index == 1, ids);
                    let v = &mut m.lanes[li].voices[vi];
                    v.tuplets = edit::tuplets::paste(&v.tuplets, tuplets, at, clip.length);
                    set_events(m, li, vi, &r);
                }
            }
            // The passage's slurs, onto the pasted notes.
            for (ends, dir) in &clip.slurs {
                let note = |m: &Movement, (off, index, t): (usize, u8, Frac)| {
                    let v = m.lanes.get(lane0 + off)?.voices.iter().find(|v| v.index == index)?;
                    v.events.iter().find(|e| !e.is_rest() && e.start == at + t).map(|e| e.id)
                };
                if let (Some(from), Some(to)) = (note(m, ends[0]), note(m, ends[1])) {
                    m.slurs.retain(|s| (s.from, s.to) != (from, to));
                    m.slurs.push(Slur { id: ids.next(), from, to, dir: *dir });
                }
            }
            true
        });
        self.set_range(Range { lane_from: lane0, lane_to: last_lane, from: at, to: end });
    }

    /// The LilyPond popover: music typed as LilyPond (`c4 d8 e f2`), read
    /// relative to middle C (to the C below in bass clefs) unless it says
    /// otherwise (`\relative`, `\fixed`, a whole `\score`), written over
    /// the selection or at the caret as a paste is. Voices (`<< { … } \\
    /// { … } >>`), chords, rests, ties, slurs, tuplets, graces, marks,
    /// dynamics and hairpins come in; the first staff's music only. In a
    /// transposed score the pitches are written ones.
    pub fn enter_lilypond(&mut self, text: &str) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Type music as LilyPond: c4 d8 e f2".into());
        }
        let m = self.movement().ok_or("No movement")?;
        if m.lanes.is_empty() {
            return Err("Add a staff first".into());
        }
        // Where: the passage, else the selected note, else the caret.
        let (mut lane, mut at) = match self.range {
            Some(r) => (r.lane_from, r.from),
            None => (self.caret_lane.min(m.lanes.len() - 1), self.caret),
        };
        if self.range.is_none() {
            if let Some((loc, e)) = self.selection.and_then(|s| self.event_of(s)) {
                lane = loc.lane;
                at = e.start;
            }
        }
        let inst = m.lanes[lane].instrument_at(at).and_then(|i| self.project.instrument(i));
        let clef = m.lanes[lane].clefs.iter().filter(|c| c.at <= at).max_by_key(|c| c.at).map(|c| c.clef.clone()).or_else(|| inst.map(|i| i.clef.clone())).unwrap_or_default();
        let by = if self.transposed { inst.map(|i| i.transposition).unwrap_or_default() } else { Interval::default() };
        let whole = ["\\relative", "\\fixed", "\\score", "\\new", "\\version"].iter().any(|w| text.contains(w));
        let source = if whole {
            text.to_string()
        } else {
            let low = ["bass", "subbass", "baritone", "varbaritone"].iter().any(|c| clef.starts_with(c));
            format!("\\relative {} {{ {text} }}", if low { "c" } else { "c'" })
        };
        let typed = corinzia_import::lilypond_str(&source).map_err(|e| format!("LilyPond not understood: {e}"))?;
        let tm = typed.movements.first().ok_or("LilyPond not understood")?;
        let first = tm.lanes.first().ok_or("No music in that")?;
        let length = tm.length;
        if length <= Frac::ZERO || first.voices.iter().all(|v| v.events.is_empty()) {
            return Err("No music in that".into());
        }
        // At concert pitch.
        let concert = |p: Pitch| if by == Interval::default() { p } else { p.transposed(by.inverse()) };
        let voices: crate::StaffClip = first
            .voices
            .iter()
            .map(|v| {
                let events = v
                    .events
                    .iter()
                    .map(|e| {
                        let mut e = e.clone();
                        e.heads.iter_mut().for_each(|h| h.pitch = concert(h.pitch));
                        e.graces.iter_mut().flat_map(|g| g.heads.iter_mut()).for_each(|h| h.pitch = concert(h.pitch));
                        e
                    })
                    .collect();
                (v.index, events, v.tuplets.clone())
            })
            .collect();
        let places = tm.note_places();
        let note = |id: &Id| places.get(id).filter(|p| p.0 == 0).map(|&(_, vi, t)| (0usize, first.voices[vi].index, t));
        let slurs = tm.slurs.iter().filter_map(|s| Some(([note(&s.from)?, note(&s.to)?], s.dir))).collect();
        let held = self.clip.replace(Clip { lanes: vec![voices], length, slurs, source: String::new() });
        let (range, selection) = (self.range, self.selection);
        self.range = Some(Range { lane_from: lane, lane_to: lane, from: at, to: at + length });
        self.selection = None;
        self.paste();
        self.clip = held;
        if self.range.is_none() {
            (self.range, self.selection) = (range, selection);
        }
        if self.input_mode {
            self.caret = at + length;
        }
        self.status = format!("Wrote {} beats of LilyPond", quarters(length));
        Ok(())
    }

    /// Ctrl+Shift+V: the clipboard's first staff as a cue: small notes in
    /// voice 2 of the target staff, silent, under the source instrument's name.
    pub fn paste_cue(&mut self) {
        let Some(clip) = self.clip.clone() else { return };
        let Some(m) = self.movement() else { return };
        if m.lanes.is_empty() {
            return;
        }
        let (lane, at) = match (self.range, self.selection.and_then(|s| self.event_of(s))) {
            (Some(r), _) => (r.lane_from, r.from),
            (None, Some((loc, e))) => (loc.lane, e.start),
            _ => (self.caret_lane.min(m.lanes.len() - 1), self.caret),
        };
        let Some(voice) = clip.lanes.first().and_then(|l| l.iter().find(|(_, evs, _)| evs.iter().any(|e| !e.is_rest()))).cloned() else {
            self.status = "Nothing to cue: copy some notes first".into();
            return;
        };
        let end = at + clip.length;
        let player = m.lanes[lane].player;
        let source = clip.source.clone();
        self.transact("Cue", |m, ids| {
            extend_to(m, end);
            let cue: Vec<Event> = voice
                .1
                .iter()
                .map(|e| Event { articulations: e.articulations | art::CUE, dynamic: None, lyrics: vec![], graces: vec![], ..e.clone() })
                .collect();
            let Some(vi) = voice_slot(m, lane, 2, true, ids) else { return false };
            let evs = m.lanes[lane].voices[vi].events.clone();
            let r = edit::paste_events(&evs, &cue, at, clip.length, false, ids);
            let v = &mut m.lanes[lane].voices[vi];
            v.tuplets = edit::tuplets::paste(&v.tuplets, &voice.2, at, clip.length);
            set_events(m, lane, vi, &r);
            if !source.is_empty() {
                edit::add_text(m, player, at, &source, TextKind::Technique, ids);
            }
            true
        });
        self.set_range(Range { lane_from: lane, lane_to: lane, from: at, to: end });
        self.status = format!("Cue from {}", if source.is_empty() { "the clipboard" } else { &source });
    }

    /// R: the selection again, right after itself; the clipboard is kept.
    pub fn repeat_selection(&mut self) {
        if self.range.is_none() {
            if let Some(s) = self.selection {
                self.select_elements(&[s], false);
            }
        }
        let Some(r) = self.range else { return };
        let saved = self.clip.take();
        let status = self.status.clone();
        self.copy();
        self.range = Some(Range { from: r.to, to: r.to + (r.to - r.from), ..r });
        self.paste();
        if saved.is_some() {
            self.clip = saved;
        }
        self.status = status;
    }
}
