//! Small staves and ossias.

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
                ossia: true,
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
}
