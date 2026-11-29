//! Playing along: the Explore tab's accompaniment. What the performer plays
//! on the MIDI keyboard is listened to (`corinzia_perform::harmony`: the
//! chord and the key, as they go), and the parts chosen here (each a motif
//! from the bank, on a track's instrument) play round and round in tempo,
//! each note fitted to the chord heard (`corinzia_perform::accompany`).
//! Notes are sent a little ahead, timed on the audio engine's own clock,
//! so they fall on their beat to the sample whatever the screen does.

use super::*;
use corinzia_model::Id;
use corinzia_perform::accompany::{Accompanist, Part, Pattern};
use corinzia_perform::harmony::{numeral, Key, Listener};
use iced::widget::{button, column, container, row, text};

/// One part as chosen: its motif, the track it plays on, octaves up or
/// down, and whether it takes the inversion's bass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PartChoice {
    pub(crate) motif: Id,
    pub(crate) track: Id,
    pub(crate) octave: i32,
    pub(crate) bass: bool,
}

/// The parts at most.
pub(crate) const MAX_PARTS: usize = 3;

pub(crate) struct Along {
    pub(crate) listener: Listener,
    pub(crate) parts: Vec<PartChoice>,
    pub(crate) bpm: f64,
    /// Playing along (armed until the first chord, then running).
    pub(crate) on: bool,
    engine: Option<Accompanist<(Id, i16)>>,
    /// The engine clock's sample of the first beat (once a chord is heard).
    start: Option<u64>,
    /// Notes sent: (on, off) on the engine clock, track, channel, key.
    pub(crate) sent: Vec<(u64, u64, Id, i16, u8)>,
}

impl Default for Along {
    fn default() -> Self {
        Along { listener: Listener::new(None), parts: Vec::new(), bpm: 100.0, on: false, engine: None, start: None, sent: Vec::new() }
    }
}

/// The messages of the Play along panel.
#[derive(Debug, Clone)]
pub(crate) enum AlongMsg {
    Toggle,
    Tempo(f64),
    AddPart,
    RemovePart(usize),
    Motif(usize, String),
    Track(usize, String),
    Octave(usize, i32),
    Bass(usize, bool),
}

impl Along {

    /// The chord heard, named in the key, with its numeral ("G7 · V7").
    pub(crate) fn chord_label(&self) -> Option<(String, Option<String>)> {
        let c = self.listener.chord()?;
        let key = self.listener.key();
        Some((c.name(key), key.map(|k| numeral(&c, k))))
    }
}

impl App {
    /// The key the listening starts from: the score's at the caret.
    fn score_key(&self) -> Option<Key> {
        let m = self.editor.movement()?;
        let k = m.keys.iter().rfind(|k| k.at <= self.editor.caret).or(m.keys.first())?;
        Some(Key::from_signature(k.fifths, k.minor))
    }

    /// Now, for the listening: the engine's clock in seconds (what the
    /// notes are timed by).
    fn along_now(&self) -> f64 {
        self.playback.engine_clock() as f64 / self.playback.sample_rate
    }

    /// A key played: heard (and the parts started on the first chord).
    pub(crate) fn along_key(&mut self, key: u8, velocity: Option<u8>) {
        let now = self.along_now();
        // Listening starts from the score's key.
        if self.along.listener.is_fresh() {
            self.along.listener = Listener::new(self.score_key());
        }
        match velocity {
            Some(v) => self.along.listener.note_on(key, v, now),
            None => self.along.listener.note_off(key, now),
        }
        if self.along.on && self.along.start.is_none() && self.along.listener.chord().is_some() {
            // The first beat: now (as near as the engine can).
            self.along.start = Some(self.playback.engine_clock() + self.playback.live_ahead());
            if let Some(e) = &mut self.along.engine {
                e.restart();
            }
        }
    }

    /// Sends what is due a little ahead (called every few milliseconds).
    pub(crate) fn along_tick(&mut self) {
        let now = self.along_now();
        self.along.listener.tick(now);
        let (Some(start), true) = (self.along.start, self.along.on) else { return };
        let clock = self.playback.engine_clock();
        let sr = self.playback.sample_rate;
        let horizon = clock + self.playback.live_ahead();
        let per_quarter = 60.0 / self.along.bpm.max(20.0) * sr;
        let upto = horizon.saturating_sub(start) as f64 / per_quarter;
        let chord = self.along.listener.chord();
        let key = self.along.listener.key().or_else(|| self.score_key()).unwrap_or(Key { tonic: 0, minor: false });
        let Some(engine) = &mut self.along.engine else { return };
        let due = engine.due(upto, chord, key);
        for d in due {
            let (track, channel) = engine.parts[d.part].on;
            let on = start + (d.at * per_quarter).round() as u64;
            let off = on + (d.length * per_quarter).round().max(1.0) as u64;
            if self.playback.live(track, channel, d.key, d.velocity, on) {
                self.playback.live(track, channel, d.key, -1.0, off);
                self.along.sent.push((on, off, track, channel, d.key));
            }
        }
        self.along.sent.retain(|s| s.1 > clock);
    }

    /// Starts (armed: the parts begin on the first chord played) or stops.
    fn along_toggle(&mut self) {
        if self.along.on {
            self.along_stop();
            return;
        }
        let parts: Vec<Part<(Id, i16)>> = self
            .along
            .parts
            .iter()
            .filter_map(|c| {
                let m = self.editor.project.motifs.iter().find(|m| m.id == c.motif)?;
                let channel = self.editor.project.track(c.track)?.midi_channel as i16;
                Some(Part { pattern: Pattern::from_motif(m), on: (c.track, channel), shift: 12 * c.octave, bass: c.bass, level: 1.0 })
            })
            .collect();
        if parts.is_empty() {
            self.editor.status = "Choose a part first (a motif and an instrument)".into();
            return;
        }
        // The plan's instruments, ready to play.
        self.sync();
        self.playback.tick();
        self.along.engine = Some(Accompanist::new(parts));
        self.along.on = true;
        self.along.start = None;
        let prior = self.score_key();
        if self.along.listener.chord().is_none() {
            self.along.listener = Listener::new(prior);
        }
        self.editor.status = "Playing along: play a chord to start".into();
    }

    pub(crate) fn along_stop(&mut self) {
        let sounding: Vec<(Id, i16, u8)> = self.along.sent.iter().map(|s| (s.2, s.3, s.4)).collect();
        self.playback.stop_live(&sounding);
        self.along.sent.clear();
        self.along.on = false;
        self.along.start = None;
        self.along.engine = None;
    }

    /// A part to begin with: an accompanying motif of the bank (by its
    /// roles), on the track it was written for.
    fn new_part(&self) -> Option<PartChoice> {
        use corinzia_model::motif::Role;
        let bank = &self.editor.project.motifs;
        let used: Vec<Id> = self.along.parts.iter().map(|p| p.motif).collect();
        let fits = |m: &&corinzia_model::motif::Motif| m.roles.iter().any(|r| matches!(r, Role::Accompaniment | Role::Arpeggio | Role::Bass | Role::Ostinato | Role::Pad | Role::Groove | Role::Riff));
        let m = bank.iter().filter(|m| !used.contains(&m.id)).find(fits).or_else(|| bank.iter().find(|m| !used.contains(&m.id))).or(bank.first())?;
        let track = m.source.as_ref().and_then(|s| s.instrument).and_then(|i| self.editor.project.instrument(i)).and_then(|i| i.track).or_else(|| self.editor.project.tracks.iter().find(|t| !t.audio).map(|t| t.id))?;
        Some(PartChoice { motif: m.id, track, octave: 0, bass: m.roles.contains(&Role::Bass) })
    }

    pub(crate) fn along(&mut self, msg: AlongMsg) -> Task<Message> {
        let restart = self.along.on;
        match msg {
            AlongMsg::Toggle => {
                self.along_toggle();
                return Task::none();
            }
            AlongMsg::Tempo(bpm) => {
                // In time: the beat now kept, the tempo changed from here.
                if let Some(start) = self.along.start {
                    let clock = self.playback.engine_clock() + self.playback.live_ahead();
                    let sr = self.playback.sample_rate;
                    let beat = clock.saturating_sub(start) as f64 / (60.0 / self.along.bpm * sr);
                    self.along.start = Some(clock.saturating_sub((beat * 60.0 / bpm.max(20.0) * sr) as u64));
                }
                self.along.bpm = bpm.clamp(20.0, 300.0);
                return Task::none();
            }
            AlongMsg::AddPart => {
                // The first part: the tempo from the score at the caret.
                if self.along.parts.is_empty() && !self.along.on {
                    if let Some(t) = self.editor.movement().and_then(|m| m.tempo.iter().rfind(|t| t.at <= self.editor.caret).or(m.tempo.first())) {
                        self.along.bpm = t.bpm.clamp(20.0, 300.0);
                    }
                }
                if self.along.parts.len() < MAX_PARTS {
                    if let Some(p) = self.new_part() {
                        self.along.parts.push(p);
                    } else {
                        self.editor.status = "The motif bank is empty: add motifs from the Score tab (Ctrl+M)".into();
                    }
                }
            }
            AlongMsg::RemovePart(i) => {
                if i < self.along.parts.len() {
                    self.along.parts.remove(i);
                }
            }
            AlongMsg::Motif(i, name) => {
                if let (Some(p), Some(m)) = (self.along.parts.get_mut(i), self.editor.project.motifs.iter().find(|m| m.name == name)) {
                    p.motif = m.id;
                }
            }
            AlongMsg::Track(i, name) => {
                if let (Some(p), Some(t)) = (self.along.parts.get_mut(i), self.editor.project.tracks.iter().find(|t| t.name == name)) {
                    p.track = t.id;
                }
            }
            AlongMsg::Octave(i, o) => {
                if let Some(p) = self.along.parts.get_mut(i) {
                    p.octave = o.clamp(-3, 3);
                }
            }
            AlongMsg::Bass(i, b) => {
                if let Some(p) = self.along.parts.get_mut(i) {
                    p.bass = b;
                }
            }
        }
        // A change of parts while playing: they take over at once, in time.
        if restart {
            let start = self.along.start;
            self.along_stop();
            self.along_toggle();
            self.along.start = start;
            if let (Some(e), Some(s)) = (&mut self.along.engine, start) {
                // Carry on from the beat reached (nothing already sent again).
                let sr = self.playback.sample_rate;
                let beat = (self.playback.engine_clock() + self.playback.live_ahead()).saturating_sub(s) as f64 / (60.0 / self.along.bpm * sr);
                e.skip_to(beat);
            }
        }
        Task::none()
    }

    /// The Play along panel (the top of the Explore tab).
    pub(crate) fn along_panel(&self) -> Element<'_, Message> {
        let bold = iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT };
        let a = &self.along;
        let bank = &self.editor.project.motifs;
        let msg = Message::Along;
        // What is heard.
        let (chord, num) = a.chord_label().unwrap_or(("—".into(), None));
        let key = a.listener.key().or_else(|| self.score_key()).map(|k| k.name()).unwrap_or_default();
        let held: Vec<String> = {
            let flats = a.listener.key().is_some_and(|k| k.prefers_flats());
            let mut h: Vec<u8> = a.listener.held().collect();
            h.sort_unstable();
            h.iter().map(|k| format!("{}{}", corinzia_perform::harmony::pc_name(k % 12, flats), (*k as i32) / 12 - 1)).collect()
        };
        let heard = column![
            text("Heard").size(11).style(theme::dim),
            row![text(chord).size(34).font(bold), text(num.unwrap_or_default()).size(18).style(theme::dim)].spacing(14).align_y(iced::Alignment::End),
            text(if key.is_empty() { String::new() } else { format!("in {key}") }).size(13),
            text(if held.is_empty() { "(nothing held)".to_string() } else { held.join(" ") }).size(12).style(theme::dim),
        ]
        .spacing(4)
        .width(260);
        let input = if self.midi.input.is_some() { "Play on the MIDI keyboard: the chord and key are heard as you go." } else { "Choose a MIDI keyboard in Preferences to play along." };
        let go = button(text(if a.on { if a.start.is_some() { "■ Stop" } else { "■ Stop (play a chord to start)" } } else { "▶ Play along" }).size(13)).padding([6, 12]).style(theme::tool(a.on)).on_press(msg(AlongMsg::Toggle));
        let bpm = a.bpm;
        let tempo = row![
            text("Tempo").size(12),
            button(text("−").size(12)).padding([2, 8]).style(theme::flat(false)).on_press(msg(AlongMsg::Tempo(bpm - 4.0))),
            text(format!("♩ = {bpm:.0}")).size(13),
            button(text("+").size(12)).padding([2, 8]).style(theme::flat(false)).on_press(msg(AlongMsg::Tempo(bpm + 4.0))),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        let motif_names: Vec<String> = bank.iter().map(|m| m.name.clone()).collect();
        let track_names: Vec<String> = self.editor.project.tracks.iter().filter(|t| !t.audio).map(|t| t.name.clone()).collect();
        let mut parts = column![].spacing(6);
        for (i, p) in a.parts.iter().enumerate() {
            let motif = bank.iter().find(|m| m.id == p.motif).map(|m| m.name.clone());
            let track = self.editor.project.track(p.track).map(|t| t.name.clone());
            parts = parts.push(
                row![
                    text(format!("{}.", i + 1)).size(12).width(18),
                    iced::widget::pick_list(motif_names.clone(), motif, move |n| msg(AlongMsg::Motif(i, n))).text_size(12).width(220),
                    text("on").size(12),
                    iced::widget::pick_list(track_names.clone(), track, move |n| msg(AlongMsg::Track(i, n))).text_size(12).width(160),
                    button(text("−8va").size(11)).padding([3, 6]).style(theme::flat(false)).on_press(msg(AlongMsg::Octave(i, p.octave - 1))),
                    text(match p.octave { 0 => "loco".to_string(), o => format!("{o:+} oct") }).size(11).width(44),
                    button(text("+8va").size(11)).padding([3, 6]).style(theme::flat(false)).on_press(msg(AlongMsg::Octave(i, p.octave + 1))),
                    button(text("Bass").size(11)).padding([3, 6]).style(theme::tool(p.bass)).on_press(msg(AlongMsg::Bass(i, !p.bass))),
                    button(text("✕").size(11)).padding([3, 6]).style(theme::flat(false)).on_press(msg(AlongMsg::RemovePart(i))),
                ]
                .spacing(6)
                .align_y(iced::Alignment::Center),
            );
        }
        if a.parts.len() < MAX_PARTS && !bank.is_empty() {
            parts = parts.push(button(text("+ Add a part").size(12)).padding([4, 10]).style(theme::flat(false)).on_press(msg(AlongMsg::AddPart)));
        }
        let controls = column![
            text("Play along").size(18).font(bold),
            text(input).size(12).style(theme::dim),
            row![go, tempo].spacing(16).align_y(iced::Alignment::Center),
            parts,
            text("Each part plays its motif round and round, every note fitted to the chord you play: the same chord tone, or the same steps of the chord's scale, in the motif's register. Bass: an inversion's bass in place of the root.").size(11).style(theme::dim),
        ]
        .spacing(8)
        .width(Length::Fill);
        container(row![controls, heard].spacing(24)).padding(14).style(theme::card).width(Length::Fill).into()
    }
}
