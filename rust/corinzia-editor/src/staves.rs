//! Small staves, ossias and divisi.

use super::*;

impl Editor {
    /// The staff being worked on: the selected passage's first, the
    /// selected note's, else the caret's.
    fn staff_here(&self) -> Option<usize> {
        let m = self.movement()?;
        let li = self.range.map(|r| r.lane_from).or_else(|| self.selection.and_then(|id| self.locate(id)).map(|l| l.lane)).unwrap_or(self.caret_lane);
        (li < m.lanes.len()).then_some(li)
    }

    /// The staff here made small (three quarters), or full size again.
    pub fn toggle_small_staff(&mut self) -> Result<(), String> {
        let li = self.staff_here().ok_or("No staff")?;
        let small = self.movement().is_some_and(|m| m.lanes[li].size < 1.0);
        self.transact(if small { "Full-size staff" } else { "Small staff" }, |m, _| {
            m.lanes[li].size = if small { 1.0 } else { 0.75 };
            true
        });
        self.status = if small { "Full-size staff" } else { "Small staff" }.into();
        Ok(())
    }

    /// An ossia staff over the staff here: small, the same instrument and
    /// clef, shown only over the bars it has notes in and not played.
    /// With a passage selected, its music is copied in to start from.
    pub fn add_ossia(&mut self) -> Result<(), String> {
        let li = self.staff_here().ok_or("No staff")?;
        let m = self.movement().ok_or("No movement")?;
        if m.lanes[li].ossia {
            return Err("This is an ossia already".into());
        }
        let range = self.range.filter(|r| r.lane_from == li || r.lane_to == li);
        self.transact("Ossia", |m, ids| {
            let src = &m.lanes[li];
            let mut voices = Vec::new();
            if let Some(r) = range {
                if let Some(v) = src.voices.iter().find(|v| v.index == 1) {
                    let clip = edit::slice_range(&v.events, r.from, r.to);
                    let res = edit::paste_events(&[], &clip, r.from, r.to - r.from, true, ids);
                    voices.push(Voice { id: ids.next(), index: 1, events: Arc::new(res.events), tuplets: vec![] });
                }
            }
            let ossia = Lane {
                player: src.player,
                // (Copies with ids of their own.)
                changes: src.changes.iter().map(|c| InstrumentChange { id: ids.next(), ..c.clone() }).collect(),
                clefs: src.clefs.iter().map(|c| ClefChange { id: ids.next(), ..c.clone() }).collect(),
                texts: vec![],
                chords: vec![],
                lines: vec![],
                voices,
                size: 0.75,
                ossia: true, division: 0, divisi: vec![],
            };
            m.lanes.insert(li, ossia);
            true
        });
        self.caret_lane = li;
        self.clear_selection();
        self.status = "Ossia: write in it the bars it shows (it is not played)".into();
        Ok(())
    }

    /// The ossia here removed.
    pub fn remove_ossia(&mut self) -> Result<(), String> {
        let li = self.staff_here().ok_or("No staff")?;
        if !self.movement().is_some_and(|m| m.lanes[li].ossia) {
            return Err("Not an ossia".into());
        }
        self.transact("Remove ossia", |m, _| {
            m.lanes.remove(li);
            true
        });
        self.clear_selection();
        self.caret_lane = li.min(self.movement().map_or(1, |m| m.lanes.len()).saturating_sub(1));
        self.status = "Ossia removed".into();
        Ok(())
    }

    /// The section here divided into `parts` over the selected passage,
    /// from and to any beat (the caret's bar with none): "div." to "unis.", each division beyond the
    /// first on a staff of its own under the main one (its music copied
    /// in to start from), or (`one_staff`) all on the main staff as voices.
    pub fn divide(&mut self, parts: u8, one_staff: bool) -> Result<(), String> {
        if !(2..=8).contains(&parts) {
            return Err("Divide into 2 to 8".into());
        }
        let here = self.staff_here().ok_or("No staff")?;
        let m = self.movement().ok_or("No movement")?;
        // The main staff: the one over a division's staff.
        let li = (0..=here).rev().find(|&k| m.lanes[k].division == 0).ok_or("No staff")?;
        if m.lanes[li].ossia {
            return Err("An ossia isn't divided".into());
        }
        let starts = edit::bar_starts(m);
        let bar = |t: Frac| starts.iter().rev().find(|&&b| b <= t).copied().unwrap_or(Frac::ZERO);
        let end = |t: Frac| starts.iter().find(|&&b| b >= t).copied().unwrap_or(m.length);
        // From and to where the selection starts and ends, at any beat.
        let (from, to) = match self.range {
            Some(r) => (r.from, r.to.min(m.length)),
            None => {
                let b = bar(self.caret);
                (b, end(b + Frac::new(1, 64)))
            }
        };
        if from >= to {
            return Err("No bars".into());
        }
        self.transact("Divisi", |m, ids| {
            let player = m.lanes[li].player;
            let mut under: Vec<usize> = (li + 1..m.lanes.len()).take_while(|&k| m.lanes[k].division >= 2 && m.lanes[k].player == player).collect();
            // The staves of divisions not yet written.
            for k in under.len() as u8 + 2..=parts {
                let src = &m.lanes[li];
                let lane = Lane {
                    player,
                    changes: src.changes.iter().map(|c| InstrumentChange { id: ids.next(), ..c.clone() }).collect(),
                    clefs: src.clefs.iter().map(|c| ClefChange { id: ids.next(), ..c.clone() }).collect(),
                    texts: vec![],
                    chords: vec![],
                    lines: vec![],
                    voices: vec![],
                    size: src.size,
                    ossia: false,
                    division: k,
                    divisi: vec![],
                };
                let at = li + 1 + under.len();
                m.lanes.insert(at, lane);
                under.push(at);
            }
            // The main staff's music copied to each division to start from.
            let main = m.lanes[li].voices.iter().find(|v| v.index == 1).map(|v| edit::slice_range(&v.events, from, to)).unwrap_or_default();
            for &k in under.iter().take(parts as usize - 1) {
                let lane = &mut m.lanes[k];
                if lane.voices.is_empty() {
                    lane.voices.push(Voice { id: ids.next(), index: 1, events: Arc::new(Vec::new()), tuplets: vec![] });
                }
                let v = &mut lane.voices[0];
                let res = edit::paste_events(&v.events, &main, from, to - from, true, ids);
                v.events = Arc::new(res.events);
            }
            let spans = &mut m.lanes[li].divisi;
            spans.retain(|d| d.to <= from || d.from >= to);
            spans.push(DivisiSpan { id: ids.next(), from, to, parts, one_staff });
            spans.sort_by_key(|d| d.from);
            true
        });
        self.status = format!("div. a {parts}{}", if one_staff { " (one staff)" } else { "" });
        Ok(())
    }

    /// The divisi over the selected bars (or the caret's) undone: the
    /// section plays as one again ("unis."), the divisions' music there
    /// gone; a division staff no longer used is removed.
    pub fn unite(&mut self) -> Result<(), String> {
        let here = self.staff_here().ok_or("No staff")?;
        let m = self.movement().ok_or("No movement")?;
        let li = (0..=here).rev().find(|&k| m.lanes[k].division == 0).ok_or("No staff")?;
        let (from, to) = self.range.map_or((self.caret, self.caret + Frac::new(1, 1024)), |r| (r.from, r.to));
        if !m.lanes[li].divisi.iter().any(|d| d.from < to && d.to > from) {
            return Err("Not divided here".into());
        }
        self.transact("Unis.", |m, ids| {
            let player = m.lanes[li].player;
            let gone: Vec<DivisiSpan> = m.lanes[li].divisi.iter().filter(|d| d.from < to && d.to > from).cloned().collect();
            m.lanes[li].divisi.retain(|d| !(d.from < to && d.to > from));
            let under: Vec<usize> = (li + 1..m.lanes.len()).take_while(|&k| m.lanes[k].division >= 2 && m.lanes[k].player == player).collect();
            for &k in &under {
                for v in m.lanes[k].voices.iter_mut() {
                    let mut events = (*v.events).clone();
                    for d in &gone {
                        events = edit::erase_range(&events, d.from, d.to, true, ids).events;
                    }
                    v.events = Arc::new(events);
                }
            }
            // Division staves past the most any divisi still needs.
            let most = m.lanes[li].divisi.iter().map(|d| d.parts).max().unwrap_or(1);
            for &k in under.iter().rev() {
                if m.lanes[k].division > most {
                    m.lanes.remove(k);
                }
            }
            true
        });
        self.clear_selection();
        self.caret_lane = li;
        self.status = "unis.".into();
        Ok(())
    }
}
