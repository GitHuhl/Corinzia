//! The MIDI keyboard: opening a port, reading it, sounding keys.

use super::*;

/// Ticks to read the MIDI keyboard (every 8 ms) while one is open.
pub(crate) fn midi_clock() -> impl iced::futures::Stream<Item = Message> {
    let (mut tx, rx) = iced::futures::channel::mpsc::channel(1);
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(8));
        // Only when keys came in, or playing along needs the time: every
        // message rebuilds the interface.
        let due = crate::midi_in::PENDING.load(std::sync::atomic::Ordering::Acquire) > 0 || crate::midi_in::TICKING.load(std::sync::atomic::Ordering::Relaxed);
        if !due {
            continue;
        }
        if let Err(e) = tx.try_send(Message::MidiPoll) {
            if e.is_disconnected() {
                break;
            }
        }
    });
    rx
}

impl App {
    /// Opens a MIDI input port (none for an empty id).
    pub(crate) fn open_midi(&mut self, id: &str) {
        self.midi.input = None;
        self.midi.held.clear();
        if id.is_empty() {
            return;
        }
        match midi_in::Input::open(id) {
            Ok(i) => self.midi.input = Some(i),
            Err(e) => self.editor.status = format!("MIDI input: {e}"),
        }
    }

    /// Keys from the MIDI keyboard: in note input they are entered (keys
    /// held together make a chord); they always sound on the staff's track.
    pub(crate) fn midi_poll(&mut self) {
        midi_in::PENDING.store(0, std::sync::atomic::Ordering::Release);
        let msgs: Vec<midi_in::MidiMsg> = self.midi.input.as_ref().map(|i| i.rx.try_iter().collect()).unwrap_or_default();
        for m in msgs {
            match m {
                midi_in::MidiMsg::On { key, velocity } => {
                    if self.editor.input_mode && self.tab == Tab::Score {
                        let chord = !self.midi.held.is_empty();
                        self.editor.enter_midi_key(key, chord);
                    }
                    self.midi.held.push(key);
                    self.sound_key(key);
                    // Heard for playing along (the chord and key, as they go).
                    self.along_key(key, Some(velocity));
                }
                midi_in::MidiMsg::Off { key } => {
                    self.midi.held.retain(|k| *k != key);
                    self.along_key(key, None);
                }
            }
        }
        self.along_tick();
    }

    /// Plays a key on the instrument of the caret's staff.
    pub(crate) fn sound_key(&mut self, key: u8) {
        let ed = &self.editor;
        let Some(m) = ed.movement() else { return };
        let Some(inst) = m.lanes.get(ed.caret_lane).and_then(|l| l.instrument_at(ed.caret)) else { return };
        let Some(track) = ed.project.instrument(inst).and_then(|i| i.track) else { return };
        let channel = ed.project.track(track).map(|t| t.midi_channel as i16).unwrap_or(0);
        self.sync();
        self.playback.preview(track, channel, &[key as i32]);
    }
}
