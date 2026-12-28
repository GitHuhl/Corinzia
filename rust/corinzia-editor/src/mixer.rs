//! The mixer: effect chains, buses, outputs, sends and the master.

use super::*;

impl Editor {
    // -------------------------------------------------------------- mixer --
    /// The effect chain of a strip: a track, a bus, or the master ([`MASTER`]).
    pub(super) fn inserts_mut(p: &mut Project, owner: Id) -> Option<&mut Vec<Id>> {
        if owner == MASTER {
            return Some(&mut p.master.inserts);
        }
        if let Some(t) = p.tracks.iter_mut().find(|t| t.id == owner) {
            return Some(&mut t.inserts);
        }
        p.buses.iter_mut().find(|b| b.id == owner).map(|b| &mut b.inserts)
    }

    /// A strip's name: the track's, the bus's, or "Master".
    pub fn strip_name(&self, owner: Id) -> String {
        if owner == MASTER {
            return "Master".into();
        }
        self.project.track(owner).map(|t| t.name.clone()).or_else(|| self.project.bus(owner).map(|b| b.name.clone())).unwrap_or_default()
    }

    /// Adds an effect (name, bundle, plugin id) at the end of a strip's chain.
    pub fn add_insert(&mut self, owner: Id, name: &str, bundle: &str, plugin_id: &str) -> Option<Id> {
        let before = self.snapshot();
        let node = self.project.allocate_id();
        Self::inserts_mut(&mut self.project, owner)?.push(node);
        self.project.nodes.push(AudioNode { id: node, kind: NodeKind::Plugin, name: name.into(), bundle: bundle.into(), plugin_id: plugin_id.into(), bypassed: false });
        self.status = format!("{name} on {}", self.strip_name(owner));
        self.commit_with(before, "Add effect", false, None);
        Some(node)
    }

    /// Takes an effect out of its strip (its node and state go).
    pub fn remove_insert(&mut self, owner: Id, node: Id) {
        let before = self.snapshot();
        let Some(list) = Self::inserts_mut(&mut self.project, owner) else { return };
        list.retain(|n| *n != node);
        let name = self.project.node(node).map(|n| n.name.clone()).unwrap_or_default();
        self.project.nodes.retain(|n| n.id != node);
        self.project.plugin_state.remove(&node);
        self.status = format!("{name} removed");
        self.commit_with(before, "Remove effect", false, None);
    }

    /// Moves an effect earlier (-1) or later (+1) in its chain.
    pub fn move_insert(&mut self, owner: Id, node: Id, by: i32) {
        let before = self.snapshot();
        let Some(list) = Self::inserts_mut(&mut self.project, owner) else { return };
        let Some(i) = list.iter().position(|n| *n == node) else { return };
        let j = (i as i32 + by).clamp(0, list.len() as i32 - 1) as usize;
        if i == j {
            return;
        }
        list.swap(i, j);
        self.commit_with(before, "Move effect", false, None);
    }

    /// Bypasses an effect, or brings it back.
    pub fn toggle_bypass(&mut self, node: Id) {
        let before = self.snapshot();
        let Some(n) = self.project.nodes.iter_mut().find(|n| n.id == node) else { return };
        n.bypassed = !n.bypassed;
        self.status = format!("{} {}", n.name, if n.bypassed { "bypassed" } else { "back on" });
        self.commit_with(before, "Bypass", false, None);
    }

    /// A new bus ("Bus 1", "Reverb"…), into the master.
    pub fn add_bus(&mut self, name: &str) -> Id {
        let before = self.snapshot();
        let id = self.project.allocate_id();
        let name = if name.is_empty() { format!("Bus {}", self.project.buses.len() + 1) } else { name.to_string() };
        self.project.buses.push(Bus { id, name: name.clone(), inserts: vec![], gain_db: 0.0, pan: 0.0, mute: false, solo: false, output: None });
        self.status = format!("{name} added");
        self.commit_with(before, "Add bus", false, None);
        id
    }

    /// The recording session every project is: a room with its three-mic
    /// tree, the tree's microphones on buses of their own (Tree L, C, R)
    /// in the mixer, every instrument's track its direct microphone. A
    /// project without one (new, or saved before) gets a chamber hall, or
    /// for more than eight instruments a concert hall; missing microphone
    /// buses are made again. Not an edit: part of opening the project.
    /// When it first gets its room, its instruments' direct microphones
    /// come down 10 dB under the tree (their balance kept).
    pub fn ensure_session(&mut self) {
        let room = match self.project.room.take() {
            Some(r) => r,
            None => {
                let instruments = self.project.tracks.iter().filter(|t| !t.audio).count();
                for t in self.project.tracks.iter_mut().filter(|t| !t.audio) {
                    t.gain_db += corinzia_model::Room::DIRECT_MIC_DB;
                }
                corinzia_model::Room::of_kind(if instruments > 8 { 2 } else { 1 })
            }
        };
        self.wire_room(room);
        // A drum kit is recorded in a drum room of its own from the start
        // (a studio live room, its standard microphones); one turned off
        // stays off.
        if self.project.drum_room.is_none() && !self.project.drum_kits().is_empty() {
            let room = self.drum_room_with_mics(corinzia_model::DrumRoom::of_kind(1));
            self.project.drum_room = Some(room);
        }
    }

    /// `room` with the standard drum microphones, each on a new channel.
    fn drum_room_with_mics(&mut self, mut room: corinzia_model::DrumRoom) -> corinzia_model::DrumRoom {
        for (mut m, pan, db) in room.standard_mics() {
            let id = self.project.allocate_id();
            self.project.buses.push(Bus { id, name: m.name.clone(), inserts: vec![], gain_db: db, pan, mute: false, solo: false, output: None });
            m.bus = id;
            room.mics.push(m);
        }
        room
    }

    /// Sets `room`, heard, with its microphones' buses (made unless there).
    fn wire_room(&mut self, mut room: corinzia_model::Room) {
        for (k, (name, pan)) in [("Tree L", -1.0), ("Tree C", 0.0), ("Tree R", 1.0)].into_iter().enumerate() {
            if !self.project.buses.iter().any(|b| b.id == room.mics[k]) {
                let id = self.project.allocate_id();
                self.project.buses.push(Bus { id, name: name.into(), inserts: vec![], gain_db: 0.0, pan, mute: false, solo: false, output: None });
                room.mics[k] = id;
            }
        }
        for m in &mut room.extra {
            if !self.project.buses.iter().any(|b| b.id == m.bus) {
                let id = self.project.allocate_id();
                self.project.buses.push(Bus { id, name: m.name.clone(), inserts: vec![], gain_db: 0.0, pan: 0.0, mute: false, solo: false, output: None });
                m.bus = id;
            }
        }
        room.on = true;
        self.project.room = Some(room);
    }

    /// The room of kind `kind` (of `Room::KINDS`). Its seats, tree and
    /// microphones are kept.
    pub fn set_room(&mut self, kind: usize) {
        let before = self.snapshot();
        let mut room = corinzia_model::Room::of_kind(kind);
        if let Some(old) = &self.project.room {
            room.seats = old.seats.iter().map(|s| corinzia_model::Seat { x: s.x.min(room.width - 0.5), y: s.y.min(room.depth - 0.5), ..*s }).collect();
            room.mics = old.mics;
            room.tree_width = old.tree_width;
            room.extra = old.extra.iter().map(|m| corinzia_model::Mic { x: m.x.min(room.width - 0.5), y: m.y.min(room.depth - 0.5), ..m.clone() }).collect();
        }
        self.wire_room(room);
        self.status = format!("{}: heard from the tree (Tree L, C, R) and each instrument's own microphone", corinzia_model::Room::KINDS[kind.min(corinzia_model::Room::KINDS.len() - 1)].0);
        self.commit_with(before, "Room", false, None);
    }

    /// Changes the room. Changes under the same label one after another
    /// (a slider dragged) are one undo step.
    pub fn edit_room(&mut self, label: &str, f: impl FnOnce(&mut corinzia_model::Room)) {
        let before = self.snapshot();
        let Some(room) = self.project.room.as_mut() else { return };
        let old = room.clone();
        f(room);
        room.width = room.width.clamp(4.0, 120.0);
        room.depth = room.depth.clamp(4.0, 120.0);
        room.height = room.height.clamp(2.5, 40.0);
        room.reverb_time = room.reverb_time.clamp(0.2, 8.0);
        room.brightness = room.brightness.clamp(0.0, 1.0);
        room.tree_width = room.tree_width.clamp(0.5, 6.0);
        room.tree = (room.tree.0.clamp(0.5, room.width - 0.5), room.tree.1.clamp(0.5, room.depth - 0.5));
        let (w, d) = (room.width, room.depth);
        for s in &mut room.seats {
            (s.x, s.y) = (s.x.clamp(0.5, w - 0.5), s.y.clamp(0.5, d - 0.5));
        }
        let h = room.height;
        for m in &mut room.extra {
            (m.x, m.y) = (m.x.clamp(0.5, w - 0.5), m.y.clamp(0.5, d - 0.5));
            m.height = m.height.clamp(0.5, h - 0.2);
            m.pattern = m.pattern.clamp(0.0, 1.0);
            m.aim = (m.aim + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        }
        if *room != old {
            self.commit_with(before, label, false, Some(1));
        }
    }

    /// Adds the microphones of `set` to the room, each on a new channel
    /// (bus) of its own, panned to its side. Returns how many were added.
    pub fn add_mics(&mut self, set: corinzia_model::MicSet) -> usize {
        let Some(room) = &self.project.room else { return 0 };
        let room_max = 32 - 3 - room.extra.len();
        let mut new = room.mic_set(&self.project, set);
        new.truncate(room_max);
        if new.is_empty() {
            self.status = format!("{}: no room for more microphones", set.name());
            return 0;
        }
        let before = self.snapshot();
        let n = new.len();
        let mut mics = vec![];
        for (mut m, pan) in new {
            let id = self.project.allocate_id();
            self.project.buses.push(Bus { id, name: m.name.clone(), inserts: vec![], gain_db: 0.0, pan, mute: false, solo: false, output: None });
            m.bus = id;
            mics.push(m);
        }
        if let Some(room) = self.project.room.as_mut() {
            room.extra.extend(mics);
        }
        self.status = format!("{} added: {n} microphone{} on channels of their own", set.name(), if n == 1 { "" } else { "s" });
        self.commit_with(before, "Add microphones", false, None);
        n
    }

    /// Takes microphone `k` (of the room's others, after the tree) away,
    /// with its channel.
    pub fn remove_mic(&mut self, k: usize) {
        if let Some(bus) = self.project.room.as_ref().and_then(|r| r.extra.get(k)).map(|m| m.bus) {
            self.remove_bus(bus);
        }
    }

    /// Changes microphone `k` (of the room's others). Changes under one
    /// label one after another are one undo step.
    pub fn edit_mic(&mut self, k: usize, label: &str, f: impl FnOnce(&mut corinzia_model::Mic)) {
        self.edit_room(label, |r| {
            if let Some(m) = r.extra.get_mut(k) {
                f(m);
            }
        });
    }

    /// The drum room of kind `kind` (of `DrumRoom::KINDS`), heard: the
    /// drum kits are recorded there, apart from the main room. The first
    /// time, with the standard drum microphones, each on a channel of its
    /// own; after that its kit and microphones are kept (moved in to fit).
    pub fn set_drum_room(&mut self, kind: usize) {
        use corinzia_model::DrumRoom;
        let before = self.snapshot();
        let mut room = DrumRoom::of_kind(kind);
        match &self.project.drum_room {
            Some(old) => {
                let (dx, dy) = (room.kit.0 - old.kit.0, room.kit.1 - old.kit.1);
                room.mics = old.mics.iter().map(|m| corinzia_model::Mic { x: (m.x + dx).clamp(0.3, room.width - 0.3), y: (m.y + dy).clamp(0.3, room.depth - 0.3), height: m.height.min(room.height - 0.2), ..m.clone() }).collect();
            }
            None => room = self.drum_room_with_mics(room),
        }
        self.project.drum_room = Some(room);
        self.status = format!("{}: the drum kits are recorded there, each microphone on a channel of its own", DrumRoom::KINDS[kind.min(DrumRoom::KINDS.len() - 1)].0);
        self.commit_with(before, "Drum room", false, None);
    }

    /// Changes the drum room. Changes under the same label one after
    /// another (a slider dragged) are one undo step.
    pub fn edit_drum_room(&mut self, label: &str, f: impl FnOnce(&mut corinzia_model::DrumRoom)) {
        let before = self.snapshot();
        let Some(room) = self.project.drum_room.as_mut() else { return };
        let old = room.clone();
        f(room);
        room.width = room.width.clamp(2.5, 30.0);
        room.depth = room.depth.clamp(2.5, 30.0);
        room.height = room.height.clamp(2.2, 12.0);
        room.reverb_time = room.reverb_time.clamp(0.1, 4.0);
        room.brightness = room.brightness.clamp(0.0, 1.0);
        let (w, d, h) = (room.width, room.depth, room.height);
        room.kit = (room.kit.0.clamp(0.6, w - 0.6), room.kit.1.clamp(0.6, d - 0.6));
        for m in &mut room.mics {
            (m.x, m.y) = (m.x.clamp(0.3, w - 0.3), m.y.clamp(0.3, d - 0.3));
            m.height = m.height.clamp(0.1, h - 0.2);
            m.pattern = m.pattern.clamp(0.0, 1.0);
            m.aim = (m.aim + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        }
        if *room != old {
            self.commit_with(before, label, false, Some(1));
        }
    }

    /// Moves the kit, its microphones with it (as a kit and its stands are
    /// moved together).
    pub fn move_kit(&mut self, x: f64, y: f64) {
        self.edit_drum_room("Move the kit", |r| {
            let (dx, dy) = (x - r.kit.0, y - r.kit.1);
            r.kit = (x, y);
            for m in &mut r.mics {
                (m.x, m.y) = (m.x + dx, m.y + dy);
            }
        });
    }

    /// Changes drum-room microphone `k`.
    pub fn edit_drum_mic(&mut self, k: usize, label: &str, f: impl FnOnce(&mut corinzia_model::Mic)) {
        self.edit_drum_room(label, |r| {
            if let Some(m) = r.mics.get_mut(k) {
                f(m);
            }
        });
    }

    /// Takes drum-room microphone `k` away, with its channel.
    pub fn remove_drum_mic(&mut self, k: usize) {
        if let Some(bus) = self.project.drum_room.as_ref().and_then(|r| r.mics.get(k)).map(|m| m.bus) {
            self.remove_bus(bus);
        }
    }

    /// Sits track `track`'s player at (`x`, `y`) in the room (metres).
    pub fn seat(&mut self, track: Id, x: f64, y: f64) {
        self.edit_room("Move player", |r| match r.seats.iter_mut().find(|s| s.track == track) {
            Some(s) => (s.x, s.y) = (x, y),
            None => r.seats.push(corinzia_model::Seat { track, x, y }),
        });
    }

    /// Several players moved together (a group dragged in the Room tab):
    /// one step to undo.
    pub fn seat_many(&mut self, moves: &[(Id, f64, f64)]) {
        let label = if moves.len() == 1 { "Move player" } else { "Move players" };
        self.edit_room(label, |r| {
            for &(track, x, y) in moves {
                match r.seats.iter_mut().find(|s| s.track == track) {
                    Some(s) => (s.x, s.y) = (x, y),
                    None => r.seats.push(corinzia_model::Seat { track, x, y }),
                }
            }
        });
    }

    /// Removes a bus: tracks routed to it go to the master, sends to it go.
    pub fn remove_bus(&mut self, bus: Id) {
        let before = self.snapshot();
        let Some(i) = self.project.buses.iter().position(|b| b.id == bus) else { return };
        let b = self.project.buses.remove(i);
        // A room microphone's channel: the microphone goes with it.
        if let Some(room) = self.project.room.as_mut() {
            room.extra.retain(|m| m.bus != bus);
        }
        if let Some(room) = self.project.drum_room.as_mut() {
            room.mics.retain(|m| m.bus != bus);
        }
        for n in &b.inserts {
            self.project.nodes.retain(|x| x.id != *n);
            self.project.plugin_state.remove(n);
        }
        for t in self.project.tracks.iter_mut() {
            if t.output_bus == Some(bus) {
                t.output_bus = None;
            }
            t.sends.retain(|s| s.bus != bus);
        }
        for x in self.project.buses.iter_mut().filter(|x| x.output == Some(bus)) {
            x.output = None;
        }
        // Its automation, and its sends'.
        for m in self.project.movements.iter_mut() {
            m.automation.retain(|l| !matches!(l.target, AutoTarget::Gain(b) | AutoTarget::Pan(b) | AutoTarget::Send { bus: b, .. } if b == bus));
        }
        self.status = format!("{} removed", b.name);
        self.commit_with(before, "Remove bus", false, None);
    }

    /// Where a track goes: a bus, or the master (`None`).
    pub fn set_output(&mut self, track: Id, bus: Option<Id>) {
        self.set_track(track, "Output", false, |t| t.output_bus = bus);
    }

    /// A send from a track to a bus (at -6 dB), or none when there is one.
    pub fn toggle_send(&mut self, track: Id, bus: Id) {
        self.set_track(track, "Send", false, |t| {
            if t.sends.iter().any(|s| s.bus == bus) {
                t.sends.retain(|s| s.bus != bus);
            } else {
                t.sends.push(SendLevel { bus, gain_db: -6.0, pre: false });
            }
        });
    }

    /// A send taken before the fader, or after it.
    pub fn toggle_send_pre(&mut self, track: Id, index: usize) {
        self.set_track(track, "Pre-fader send", false, |t| {
            if let Some(s) = t.sends.get_mut(index) {
                s.pre = !s.pre;
            }
        });
    }

    /// Where a bus goes: another bus, or the master (`None`). A bus cannot
    /// go into itself or a bus that comes back to it.
    pub fn set_bus_output(&mut self, bus: Id, to: Option<Id>) -> bool {
        if let Some(to) = to {
            if self.project.bus_chain(to).contains(&bus) {
                let name = self.project.bus(bus).map(|b| b.name.clone()).unwrap_or_default();
                self.status = format!("{name} cannot go into a bus that goes back into it");
                return false;
            }
        }
        self.set_bus(bus, "Bus output", false, |b| b.output = to);
        true
    }

    pub fn set_send(&mut self, track: Id, index: usize, db: f64) {
        self.set_track(track, "Send level", true, |t| {
            if let Some(s) = t.sends.get_mut(index) {
                s.gain_db = db;
            }
        });
    }

    pub fn set_bus(&mut self, bus: Id, label: &str, merge: bool, f: impl FnOnce(&mut Bus)) {
        let before = self.snapshot();
        let Some(b) = self.project.buses.iter_mut().find(|b| b.id == bus) else { return };
        f(b);
        self.commit_with(before, label, false, merge.then_some(bus));
    }

    /// Playback with or without the phrasing rules.
    pub fn set_phrasing(&mut self, on: bool) {
        if self.project.phrasing == on {
            return;
        }
        let before = self.snapshot();
        self.project.phrasing = on;
        self.commit_with(before, if on { "Phrasing on" } else { "Phrasing off" }, false, None);
    }

    pub fn set_master_gain(&mut self, db: f64) {
        let before = self.snapshot();
        self.project.master.gain_db = db;
        self.commit_with(before, "Master", false, Some(MASTER));
    }
}
