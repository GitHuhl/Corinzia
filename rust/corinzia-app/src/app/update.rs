//! update(): every message, and clicks and keys on the score.

use super::*;

impl App {
    pub(crate) fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::SetView(v) => {
                self.score.view = v;
                self.score.pan = Vector::new(24.0, 24.0);
                self.score.engraved = None;
            }
            Message::SetPanel(p) => self.score.panel = p,
            Message::Mix(mix::MixMsg::AddAudio(t)) => return self.pick_file_for(browser::Purpose::Audio(t), false),
            Message::Mix(mix::MixMsg::Wheel(d)) => return iced::widget::operation::scroll_by(mix::MIXER_STRIPS, iced::widget::scrollable::AbsoluteOffset { x: -d, y: 0.0 }),
            Message::Mix(m) => self.mix(m),
            Message::Roll(RollMsg::Event(e)) => self.roll_event(e),
            Message::Roll(RollMsg::Close) => self.mix.roll = None,
            Message::Roll(RollMsg::Reset) => self.roll_reset(),
            Message::Arrange(e) => self.arrange_event(e),
            Message::SplitMixer(Some(d)) => {
                // Dragged down: the mixer gets smaller.
                let l = &mut self.prefs.layout;
                l.mixer_height = (l.mixer_height - d).clamp(crate::prefs::Layout::MIXER.0, crate::prefs::Layout::MIXER.1);
            }
            Message::SplitMixer(None) => self.save_prefs(),
            Message::SplitPanel(Some(d)) => {
                // Dragged right: the panel gets wider.
                let l = &mut self.prefs.layout;
                l.notes_width = (l.notes_width + d).clamp(crate::prefs::Layout::NOTES.0, crate::prefs::Layout::NOTES.1);
            }
            Message::SplitPanel(None) => self.save_prefs(),
            Message::OpenRecent(path) => {
                self.dialogs.recent_menu = false;
                self.open(path)
            }
            Message::OpenDemo(n) => {
                self.dialogs.demo_menu = false;
                self.open_demo(n)
            }
            Message::ZoomBy(f) => self.score.zoom = (self.score.zoom * f).clamp(0.25, 8.0),
            Message::Resized(size) => self.window = size,
            Message::ExportMenu(open) => self.dialogs.export_menu = open,
            Message::DemoMenu(open) => self.dialogs.demo_menu = open,
            Message::RecentMenu(open) => self.dialogs.recent_menu = open,
            Message::SetPart(p) => {
                self.score.part = p;
                self.score.engraved = None;
            }
            Message::Dropped(path) if is_sound(&path) => {
                // A sound file: onto the selected audio track, else a new one.
                let track = self.mix.strip.filter(|t| self.editor.project.track(*t).is_some_and(|t| t.audio));
                self.add_audio_file(track, &path, None);
            }
            Message::NativeWindow(handles) => {
                #[cfg(target_os = "linux")]
                if let Some((display, surface)) = handles {
                    if let Err(e) = super::listen_for_drops(display, surface) {
                        eprintln!("corinzia: files dropped on the window will not be taken: {e}");
                    }
                }
                #[cfg(not(target_os = "linux"))]
                let _ = handles;
            }
            Message::DragOver(p) => {
                self.drag_over = p;
                self.editor.status = match p.map(|p| self.drop_target(p)) {
                    Some(Some((Some(t), _))) => format!("Drop to add the sound to {}", self.editor.project.track(t).map(|t| t.name.as_str()).unwrap_or("the track")),
                    Some(Some((None, _))) => "Drop to add the sound on a new audio track, there".into(),
                    Some(None) => "Drop sounds (on a new audio track, at the caret) or a score (to open it)".into(),
                    None => String::new(),
                };
            }
            Message::DroppedAt(paths, p) => {
                self.drag_over = None;
                self.editor.status.clear();
                return self.drop_files(paths, Some(p));
            }
            Message::Dropped(path) => {
                if path.extension().is_some_and(|e| e == "project") || files::is_importable(&path) {
                    return Task::done(Message::Guarded(Box::new(Message::Opened(Some(path)))));
                }
                self.editor.status = format!("Cannot open {}: drop a .project, MusicXML or LilyPond file", path.display());
            }
            Message::Menu(msg) => return self.menu(msg),
            Message::Keypad(msg) => self.keypad(msg),
            Message::Carry(msg) => return self.carry(msg),
            Message::Navigator(msg) => self.navigator(msg),
            Message::TextBox(msg) => self.text_box(msg),
            Message::Room(msg) => self.room(msg),
            Message::DrumRoom(msg) => self.drum_room(msg),
            Message::Along(msg) => return self.along(msg),
            Message::Canvas(e) => {
                // Anything done on the page closes the menu.
                self.score.menu = None;
                if let Some(t) = self.canvas_event(e) {
                    return t;
                }
            }
            Message::Key(iced::keyboard::Event::KeyPressed { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), .. }) if self.exports.bounce.is_some() => {
                self.exports.bounce = None;
                self.exports.stems.clear();
                self.exports.stems_done = None;
                self.editor.status = "Audio export stopped".into();
            }
            Message::Key(iced::keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                // Typing into a text box: the keys are its (Escape: done).
                if self.score.text_edit.is_some() {
                    if matches!(key, iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape)) {
                        self.text_box(TextBoxMsg::Done);
                    }
                    return Task::none();
                }
                if self.score.popover.is_some() || self.dialogs.new_score.is_some() || self.dialogs.players.is_some() || self.dialogs.layout.is_some() || self.dialogs.prefs.is_some() || self.dialogs.motif.is_some() || self.dialogs.confirm.is_some() || self.dialogs.browser.is_some() {
                    if matches!(key, iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape))
                        && self.dialogs.confirm.take().is_none() && self.dialogs.browser.take().is_none() {
                            self.score.popover = None;
                            self.dialogs.new_score = None;
                            self.dialogs.players = None;
                            self.dialogs.layout = None;
                            self.dialogs.prefs = None;
                            self.dialogs.motif = None;
                        }
                } else if let Some(t) = self.press(&key, modifiers) {
                    return t;
                }
            }
            Message::Key(_) => return Task::none(),
            Message::Act(a) => return self.act(a),
            Message::Popover(PopoverMsg::Input(s)) => {
                self.popover_input(s);
                return Task::none();
            }
            Message::Popover(PopoverMsg::Submit) => self.popover_submit(),
            Message::Popover(PopoverMsg::Close) => self.score.popover = None,
            Message::New(NewMsg::Input(field, v)) => {
                if let Some(n) = self.dialogs.new_score.as_mut() {
                    n.set(field, v);
                }
                return Task::none();
            }
            Message::New(NewMsg::Cancel) => self.dialogs.new_score = None,
            Message::Players(m) => self.players_msg(m),
            Message::Layout(m) => self.layout_msg(m),
            Message::Prefs(m) => self.prefs_msg(m),
            Message::Motif(m) => self.motif_msg(m),
            Message::MidiPoll => self.midi_poll(),
            Message::SingersPoll => {
                if !self.playback.singers_ready() {
                    return Task::none();
                }
            }
            Message::New(NewMsg::Create) => return Task::done(Message::Guarded(Box::new(Message::Proceed(Box::new(Message::New(NewMsg::Create)))))),
            Message::Guarded(next) => {
                if !self.editor.modified {
                    return Task::done(Message::Proceed(next));
                }
                // Asked in the window (no system dialog needed).
                self.dialogs.confirm = Some(next);
            }
            Message::ConfirmDiscard(yes) => {
                if let (Some(next), true) = (self.dialogs.confirm.take(), yes) {
                    return Task::done(Message::Proceed(next));
                }
            }
            Message::Proceed(next) => match *next {
                Message::Open => return self.pick_file(false),
                Message::Import => return self.pick_file(true),
                Message::New(NewMsg::Create) => self.create_new(),
                other => return Task::done(other),
            },
            Message::Open => return Task::done(Message::Guarded(Box::new(Message::Open))),
            Message::Import => return Task::done(Message::Guarded(Box::new(Message::Import))),
            Message::Picked { purpose, path, failed } => {
                if failed {
                    // No system dialog here (no xdg-desktop-portal file
                    // chooser): Corinzia's own browser instead.
                    return self.open_browser(purpose);
                }
                return Task::done(chosen(purpose, path));
            }
            Message::Browser(msg) => {
                let Some(b) = self.dialogs.browser.as_mut() else { return Task::none() };
                let purpose = b.purpose;
                match b.update(msg) {
                    browser::Outcome::Stay => {}
                    browser::Outcome::Cancel => self.dialogs.browser = None,
                    browser::Outcome::Chosen(path) => {
                        self.dialogs.browser = None;
                        return Task::done(chosen(purpose, Some(path)));
                    }
                }
            }
            Message::Opened(None) | Message::SaveTo(None) | Message::ExportTo(_, None) | Message::AudioChosen(_, None) | Message::PictureChosen(None) => return Task::none(),
            Message::PictureChosen(Some(path)) => {
                match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|data| self.editor.add_picture_frame(data, 40.0)) {
                    Ok(_) => {}
                    Err(e) => self.editor.status = format!("Could not add {}: {e}", path.display()),
                }
            }
            Message::AudioChosen(track, Some(path)) => {
                self.add_audio_file(Some(track), &path, None);
            }
            Message::Opened(Some(path)) => self.open(path),
            Message::SaveTo(Some(path)) => {
                let path = if path.extension().is_none() { path.with_extension("project") } else { path };
                self.save(path);
            }
            Message::Export(format) => {
                self.dialogs.export_menu = false;
                return self.pick_file_for(browser::Purpose::Export(format), false);
            }
            Message::ExportTo(format @ (files::Format::Audio | files::Format::AudioWavPack | files::Format::AudioMp3), Some(path)) => {
                // (The name chosen without an extension gets the format's.)
                let path = if path.extension().is_none() { path.with_extension(format.extension()) } else { path };
                self.start_bounce(path);
            }
            Message::ExportTo(files::Format::Stems, Some(path)) => {
                let path = if path.extension().is_none() { path.with_extension("wav") } else { path };
                self.start_stems(path);
            }
            Message::ExportTo(format, Some(path)) => self.export_to(format, path),
            Message::PluginTick => {
                self.playback.tick();
                return Task::none();
            }
            Message::PitchDragFlush => self.flush_pitch_drag(),
            Message::Frame => {
                self.poll_engraving();
                self.playback.tick();
                if self.playback.singers_ready() {
                    self.sync();
                }
                self.watch_selection_play();
                if let Some(report) = self.playback.overload.take() {
                    self.editor.status = report;
                }
                if self.editor.chant.is_some() && self.playback.is_playing() {
                    self.follow_chant();
                }
                // The score view stays put while playing: following the
                // playhead proved more annoying than useful.
                if self.playback.is_playing() && self.tab == Tab::Mix {
                    self.follow_arrange();
                }
                self.bounce_step();
                if let Some(t) = self.autosave() {
                    return t;
                }
                self.frames += 1;
                if self.frames == 3 && self.screenshot.is_some() {
                    return iced::window::oldest().and_then(iced::window::screenshot).map(Message::Shot);
                }
                return Task::none();
            }
            Message::Autosaved(rev, result) => {
                self.doc.saving = false;
                match result {
                    Ok(()) => {
                        self.doc.saved_revision = rev;
                        if self.editor.revision == rev {
                            self.editor.saved();
                        }
                    }
                    Err(e) => self.editor.status = format!("Autosave failed: {e}"),
                }
            }
            Message::Shot(shot) => {
                if let Some(path) = self.screenshot.take() {
                    match save_png(&path, &shot) {
                        Ok(()) => println!("screenshot {} ({}x{})", path.display(), shot.size.width, shot.size.height),
                        Err(e) => eprintln!("screenshot failed: {e}"),
                    }
                }
                return iced::exit();
            }
        }
        self.sync();
        Task::none()
    }

    /// The lane (of the movement's) engraved on staff `staff`; none for
    /// another staff (an audio track's).
    pub(crate) fn lane_of_staff(&self, staff: usize) -> Option<usize> {
        let lanes = self.editor.movement()?.lanes.len();
        self.score.staff_lanes.get(staff).copied().filter(|&l| l < lanes)
    }

    /// A click on the score: select, or (input mode, empty paper) enter a note.
    pub(crate) fn click(&mut self, hit: Option<u64>, at: Option<StaffPoint>, shift: bool) {
        let lane_at = at.and_then(|p| self.lane_of_staff(p.part));
        let ed = &mut self.editor;
        // In note input a click on empty staff, or on a rest, writes a note
        // there (Shift: added to the chord).
        if ed.input_mode && (hit.is_none() || shift || hit.is_some_and(|id| ed.is_rest(id))) {
            if let (Some(p), Some(m), Some(lane)) = (at, ed.movement(), lane_at) {
                let pos = Frac::new((p.quarter * 1024.0).round() as i64, 4096);
                let diatonic = top_line(&clef_at(&ed.project, m, lane, pos)) - p.step_below_top;
                ed.place_note_at(lane, p.quarter, diatonic, shift);
                self.audition();
                return;
            }
        }
        // A slur's curve selects the slur.
        if let Some(id) = hit.filter(|_| !ed.input_mode) {
            if ed.select_slur(id) {
                return;
            }
        }
        match (hit, shift) {
            (Some(id), true) => ed.select_elements(&[id], true),
            (Some(id), false) => ed.select(Some(id)),
            (None, _) => {
                if let Some(lane) = lane_at.filter(|_| ed.input_mode) {
                    ed.caret_lane = lane;
                }
                // Empty space inside a bar's staff selects the bar (Shift
                // extends the passage); the paper around it deselects.
                if let (Some(p), Some(lane)) = (at.filter(|p| !ed.input_mode && (-1..=9).contains(&p.step_below_top)), lane_at) {
                    let pos = Frac::new((p.quarter * 1024.0).round() as i64, 4096);
                    ed.select_bar(lane, pos, shift);
                    return;
                }
                ed.clear_selection()
            }
        }
    }

    /// A key press from the score keyboard.
    pub(crate) fn press(&mut self, key: &iced::keyboard::Key, mods: iced::keyboard::Modifiers) -> Option<Task<Message>> {
        use iced::keyboard::{key::Named, Key};
        // The piano roll: Escape closes it, R resets the selected notes.
        if let (Tab::Mix, true) = (self.tab, self.mix.roll.is_some()) {
            match key {
                Key::Named(Named::Escape) => return Some(Task::done(Message::Roll(RollMsg::Close))),
                Key::Character(c) if c.as_str() == "r" && !mods.control() => return Some(Task::done(Message::Roll(RollMsg::Reset))),
                _ => {}
            }
        }
        // The Mix tab's own keys (see `mix_key`).
        if self.tab == Tab::Mix && self.mix.roll.is_none() {
            if let Some(t) = self.mix_key(key, mods) {
                return Some(t);
            }
        }
        // The selected clip in the arrange view: S splits it at the playhead.
        if let (Tab::Mix, Some((track, clip)), Key::Character(c)) = (self.tab, self.mix.selected_clip, key) {
            if c.as_str().eq_ignore_ascii_case("s") && !mods.control() && !mods.alt() && !mods.logo() && self.mix.roll.is_none() {
                let q = self.split_point();
                self.split_clip_at(track, clip, q);
                return Some(Task::none());
            }
        }
        // The selected clip in the arrange view: Delete removes it.
        if let (Tab::Mix, Some((track, clip)), Key::Named(Named::Delete | Named::Backspace)) = (self.tab, self.mix.selected_clip, key) {
            self.editor.delete_clip(track, clip);
            self.mix.selected_clip = None;
            return Some(Task::none());
        }
        if self.tab == Tab::Score && self.editor.chant.is_some() {
            if let Some(t) = self.chant_key(key, mods) {
                return Some(t);
            }
        }
        let action = keys::map(key, mods, self.editor.input_mode)?;
        Some(self.act(action))
    }

    /// Events on the score canvas. A task to return ends the update there
    /// (without the usual sync).
    pub(crate) fn canvas_event(&mut self, e: ViewEvent) -> Option<Task<Message>> {
        // The Score is not edited while it plays: dragging, dropping and
        // note input wait for the stop.
        if self.playback.is_playing()
            && (matches!(e, ViewEvent::BoxDrag { .. } | ViewEvent::MarkDrop { .. } | ViewEvent::SlurDrag { .. } | ViewEvent::PitchDrag { .. } | ViewEvent::DoubleClick { .. }) || (self.editor.input_mode && matches!(e, ViewEvent::Click { .. })))
        {
            self.editor.status = "Stop playback to edit".into();
            return None;
        }
        match e {
            ViewEvent::Pan(d) => self.score.pan += d,
            ViewEvent::Zoom { factor, around } => {
                let z = (self.score.zoom * factor).clamp(0.25, 8.0);
                let k = z / self.score.zoom;
                // Keep the point under the cursor fixed.
                self.score.pan = Vector::new(around.x - (around.x - self.score.pan.x) * k, around.y - (around.y - self.score.pan.y) * k);
                self.score.zoom = z;
            }
            ViewEvent::Click { hit, .. } if self.editor.chant.is_some() => self.chant_click(hit),
            // A text box: selected (nothing else is).
            ViewEvent::Click { hit: Some(id), .. } if self.editor.annotation(id).is_some() => {
                self.dialogs.export_menu = false;
                self.editor.clear_selection();
                self.score.text_box = Some(id);
                self.sync();
            }
            ViewEvent::DoubleClick { hit: Some(id) } if self.editor.annotation(id).is_some() => return Some(self.open_text_box(id)),
            ViewEvent::BoxDrag { id, resize, by } => {
                let (dx, dy) = (by.x as f64, by.y as f64);
                if resize {
                    self.editor.edit_annotation(id, "Resize text box", |a| a.width += dx);
                } else {
                    self.editor.edit_annotation(id, "Move text box", |a| {
                        a.x += dx;
                        a.y += dy;
                    });
                }
                self.score.text_box = Some(id);
                self.sync();
            }
            ViewEvent::BoxDragEnd => self.editor.end_gesture(),
            // A dynamic or lyric dropped: onto the note nearest there on that
            // staff (they swap if it had one).
            ViewEvent::MarkDrop { id, at } => {
                use corinzia_score::score::ids;
                let (from, verse) = match (ids::as_dynamic(id), ids::as_lyric(id)) {
                    (Some(ev), _) => (ev, None),
                    (None, Some((ev, verse))) => (ev, Some(verse)),
                    _ => return Some(Task::none()),
                };
                let lane = self.lane_of_staff(at.part);
                // A dynamic stays on its staff.
                if verse.is_none() && lane.is_some() && lane != self.editor.locate(from).map(|l| l.lane) {
                    self.editor.status = "A dynamic stays on its staff".into();
                    return Some(Task::none());
                }
                let target = lane.and_then(|lane| self.editor.note_near(lane, at.quarter));
                match target {
                    Some(to) if self.editor.move_mark(from, to, verse) => self.sync(),
                    Some(_) => {}
                    None => self.editor.status = "Drop it on a note".into(),
                }
            }
            ViewEvent::Click { hit, at, shift } => {
                self.dialogs.export_menu = false;
                self.editor.status.clear();
                self.score.text_box = None;
                // Another movement's page: it becomes the one edited.
                let clicked = at.map(|p| self.score.page_movements.get(p.page).copied()).unwrap_or_else(|| hit.and_then(|id| self.editor.movement_of(id)));
                if let Some(mi) = clicked.filter(|mi| *mi != self.editor.movement) {
                    self.editor.switch_movement(mi);
                    self.sync();
                }
                self.click(hit, at, shift);
            }
            // In a chant: a double click types the syllables from that neume on.
            ViewEvent::DoubleClick { hit: Some(id) } if self.editor.chant.is_some() && id > 0 => {
                self.editor.chant_caret = id as usize - 1;
                self.editor.revision += 1;
                self.sync();
                return Some(self.open_popover(PopoverKind::ChantLyric));
            }
            ViewEvent::Marquee { .. } | ViewEvent::SlurDrag { .. } | ViewEvent::PitchDrag { .. } | ViewEvent::Context { .. } | ViewEvent::DoubleClick { .. } if self.editor.chant.is_some() => {}
            // A band around one note (or one chord's heads) selects that
            // note, as a click on it does; around more, the passage.
            ViewEvent::Marquee { ids, shift } => {
                let one = !shift && !ids.is_empty() && ids.iter().all(|id| self.editor.event_of_id(*id) == self.editor.event_of_id(ids[0]));
                if one {
                    self.editor.select(Some(ids[0]));
                } else {
                    self.editor.select_elements(&ids, shift)
                }
            }
            ViewEvent::SlurDrag { handle, at } => {
                let at = Frac::new((at.quarter * 1024.0).round() as i64, 4096);
                if self.editor.selected_hairpin().is_some() {
                    self.editor.drag_hairpin(handle, at);
                } else {
                    self.editor.drag_slur(handle, at);
                }
            }
            ViewEvent::SlurDragEnd => self.editor.end_gesture(),
            // A notehead dragged: its new pitch, heard as it changes.
            // Engraving waits for the steps already queued: a fast drag
            // engraves once for them all, not once each (which lagged
            // further behind the pointer the bigger the score).
            ViewEvent::PitchDrag { id, steps } => {
                if self.editor.drag_pitch(id, steps) && !std::mem::replace(&mut self.score.pitch_flush, true) {
                    return Some(Task::done(Message::PitchDragFlush));
                }
                return Some(Task::none());
            }
            ViewEvent::PitchDragEnd => {
                self.editor.end_gesture();
                self.flush_pitch_drag();
            }
            ViewEvent::Context { target, at, screen } => {
                self.dialogs.export_menu = false;
                self.editor.status.clear();
                let Some(p) = at else { return Some(Task::none()) };
                if let Some(mi) = self.score.page_movements.get(p.page).copied().filter(|mi| *mi != self.editor.movement) {
                    self.editor.switch_movement(mi);
                    self.sync();
                }
                let kind = match target {
                    score_view::ContextTarget::Clef => PopoverKind::Clef,
                    score_view::ContextTarget::Key => PopoverKind::Key,
                    score_view::ContextTarget::Time(_) => PopoverKind::Time,
                    score_view::ContextTarget::Tempo(_) => PopoverKind::Tempo,
                    score_view::ContextTarget::Barline => PopoverKind::Barline,
                };
                let lane = self.lane_of_staff(p.part)?;
                // A time signature: selected (highlighted), with its menu.
                // A time signature or a tempo mark: selected (highlighted),
                // with its menu.
                let marked = match target {
                    score_view::ContextTarget::Time(Some(meter)) => {
                        let hidden = self.editor.movement().and_then(|m| m.meter.get(meter)).is_some_and(|x| x.hidden);
                        Some((Marked::Time(meter), hidden, corinzia_score::score::ids::meter(meter)))
                    }
                    score_view::ContextTarget::Tempo(i) => {
                        let hidden = self.editor.movement().and_then(|m| m.tempo.get(i)).is_some_and(|x| x.mark_hidden);
                        Some((Marked::Tempo(i), hidden, corinzia_score::score::ids::tempo(i)))
                    }
                    _ => None,
                };
                if let Some((what, hidden, id)) = marked {
                    self.score.popover = None;
                    self.editor.select(Some(id));
                    self.sync();
                    self.score.menu = Some(TimeMenu { what, hidden, lane, at: Frac::new((p.quarter * 1024.0).round() as i64, 4096), screen });
                    return Some(Task::none());
                }
                self.editor.target_mark(lane, Frac::new((p.quarter * 1024.0).round() as i64, 4096), kind);
                self.sync();
                self.score.popover = Some(Popover { kind, input: String::new(), error: None, target: None, anchor: Some(screen) });
                return Some(iced::widget::operation::focus(POPOVER_INPUT));
            }
            ViewEvent::DoubleClick { hit } => {
                if let Some(id) = hit.filter(|_| !self.editor.input_mode) {
                    return Some(self.edit_on_page(id));
                }
            }
        }
        None
    }
}

/// A file audio tracks take (by its extension).
pub(crate) fn is_sound(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| browser::AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}
