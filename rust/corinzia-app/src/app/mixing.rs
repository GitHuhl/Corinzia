//! The Mix tab: mixer messages, presets, plugin editors, audio clips and automation curves.

use super::*;

impl App {
    /// The automation curve shown on a track's arrange lane.
    pub(crate) fn curve(&self, track: corinzia_model::Id) -> Option<arrange::Curve> {
        let target = *self.mix.auto_shown.get(&track)?;
        let (label, min, max) = mix::auto_options(&self.editor.project, &self.playback, track).into_iter().find(|o| o.1 == Some(target)).map(|o| (o.0, o.2, o.3))?;
        let q = |f: Frac| f.num as f64 * 4.0 / f.den as f64;
        let lane = self.editor.auto_lane(target);
        let points = lane.map(|l| l.points.iter().map(|p| (q(p.at), p.value)).collect()).unwrap_or_default();
        let holds = lane.map(|l| l.points.iter().map(|p| p.hold).collect()).unwrap_or_default();
        Some(arrange::Curve { label, min, max, points, holds })
    }

    pub(crate) fn mix(&mut self, m: mix::MixMsg) {
        self.mix_msg(m);
        self.refresh_presets();
    }

    pub(crate) fn mix_msg(&mut self, m: mix::MixMsg) {
        use mix::MixMsg::*;
        match m {
            Wheel(_) => {} // (in `update`: it scrolls the strips)
            SplitSide(..) | Select(..) | Editor(..) | AddBus | AddAudioTrack | RemoveTrack(..) | RemoveBus(..) | Output(..) | BusOutput(..) | ToggleSend(..) | SendPre(..) | Color(..) | Folder(..) | Assign(..) | Rescan | Share(..) | AddAudio(..) => self.mix_strips(m),
            Gain(..) | Pan(..) | Mute(..) | Solo(..) | SendLevel(..) | Released => self.mix_levels(m),
            AddEffect(..) | SelectEffect(..) | EffectEditor(..) | RemoveEffect(..) | MoveEffect(..) | Bypass(..) | Param(..) => self.mix_effects(m),
            ClipName(..) | ClipGain(..) | ClipMute | ClipCue(..) | ClipCueLine | ClearClip(..) | FollowClip | FadeInShape(..) | FadeOutShape(..) | StripSilence | StretchToBeats | ClearStretch | WarpMode(..) | FollowUnit(..) | FollowBars(..) | ForgetFollowed | ClipSplit | ClipRemove => self.mix_clips(m),
            PresetName(..) | SavePreset(..) | LoadPreset(..) | DeletePreset(..) => self.mix_presets(m),
            AutoShow(..) | DynamicsCc(..) | TechAdd(..) | TechRemove(..) | TechEdit(..) | Program(..) => self.mix_midi(m),
        }
    }

    /// Strips, buses and routing: selection, adding and removing, outputs, sends, colour, folder, the instrument plugin.
    fn mix_strips(&mut self, m: mix::MixMsg) {
        use mix::MixMsg::*;
        match m {
            SplitSide(Some(d)) => {
                // Dragged left: the side panel gets wider.
                let l = &mut self.prefs.layout;
                l.side_width = (l.side_width - d).clamp(crate::prefs::Layout::SIDE.0, crate::prefs::Layout::SIDE.1);
            }
            SplitSide(None) => self.save_prefs(),
            Select(t) => self.mix.strip = Some(t),
            Editor(t) => {
                self.mix.strip = Some(t);
                self.toggle_editor(t);
            }
            AddBus => {
                let id = self.editor.add_bus("");
                self.mix.strip = Some(id);
            }
            AddAudioTrack => self.new_audio_track(),
            RemoveTrack(t) => {
                self.editor.remove_audio_track(t);
                if self.mix.strip == Some(t) {
                    self.mix.strip = None;
                }
            }
            AddAudio(_) => {} // a file picker: in `update`
            Share(t, host) => {
                self.editor.share_instrument(t, host);
            }
            RemoveBus(b) => self.editor.remove_bus(b),
            Output(t, label) => {
                let bus = self.editor.project.buses.iter().find(|b| b.name == label).map(|b| b.id);
                self.editor.set_output(t, bus);
            }
            ToggleSend(t, b) => self.editor.toggle_send(t, b),
            SendPre(t, i) => self.editor.toggle_send_pre(t, i),
            BusOutput(b, label) => {
                let to = self.editor.project.buses.iter().find(|x| x.name == label && x.id != b).map(|x| x.id);
                self.editor.set_bus_output(b, to);
            }
            Color(t, c) => self.editor.set_track(t, "Track colour", false, |x| x.color = c),
            Folder(t, f) => self.editor.set_track(t, "Folder", true, |x| x.folder = f.trim_start().to_string()),
            Assign(t, i) => {
                let Some(info) = self.playback.plugins.get(i).cloned() else { return };
                if info.bundle.as_os_str() == corinzia_audio::host::BUILTIN {
                    self.editor.set_track_plugin(t, None);
                } else {
                    let bundle = info.bundle.to_string_lossy().into_owned();
                    self.editor.set_track_plugin(t, Some((&info.name, &bundle, &info.id)));
                }
            }
            Rescan => self.playback.rescan(),

            _ => {}
        }
    }

    /// Faders, pans, mute, solo and send levels (heard at once), and the end of a gesture.
    // The guards pick the kind of strip and the inner tests whether anything
    // changed: merged, an unchanged bus would fall through to the track arms.
    #[allow(clippy::collapsible_match)]
    fn mix_levels(&mut self, m: mix::MixMsg) {
        use mix::MixMsg::*;
        match m {
            Gain(t, db) if t == editor::MASTER => {
                if self.editor.project.master.gain_db != db {
                    self.editor.set_master_gain(db);
                    self.playback.live_levels(&self.editor.project);
                }
            }
            Gain(b, db) if self.editor.project.bus(b).is_some() => {
                if self.editor.project.bus(b).is_some_and(|x| x.gain_db != db) {
                    self.editor.set_bus(b, "Bus gain", true, |x| x.gain_db = db);
                    self.playback.live_levels(&self.editor.project);
                }
            }
            Pan(b, pan) if self.editor.project.bus(b).is_some() => {
                if self.editor.project.bus(b).is_some_and(|x| x.pan != pan) {
                    self.editor.set_bus(b, "Bus pan", true, |x| x.pan = pan);
                    self.playback.live_levels(&self.editor.project);
                }
            }
            Mute(b) if self.editor.project.bus(b).is_some() => self.editor.set_bus(b, "Mute", false, |x| x.mute = !x.mute),
            Gain(t, db) => {
                if self.editor.project.track(t).is_some_and(|x| x.gain_db != db) {
                    self.editor.set_track(t, "Gain", true, |x| x.gain_db = db);
                    self.playback.live_mix(&self.editor.project, t);
                }
            }
            Pan(t, pan) => {
                if self.editor.project.track(t).is_some_and(|x| x.pan != pan) {
                    self.editor.set_track(t, "Pan", true, |x| x.pan = pan);
                    self.playback.live_mix(&self.editor.project, t);
                }
            }
            SendLevel(t, i, db) => {
                if self.editor.project.track(t).and_then(|x| x.sends.get(i)).is_some_and(|s| s.gain_db != db) {
                    self.editor.set_send(t, i, db);
                    self.playback.live_levels(&self.editor.project);
                }
            }
            // The gesture is over: the next one is its own undo step.
            Released => {
                self.editor.end_gesture();
                // A clip's gain or name changed live: playback catches up.
                if std::mem::take(&mut self.mix.clip_dragged) {
                    self.editor.music_changed();
                }
            }
            Solo(t) if self.editor.project.bus(t).is_some() => self.editor.set_bus(t, "Solo", false, |b| b.solo = !b.solo),
            Mute(t) => self.editor.set_track(t, "Mute", false, |x| x.mute = !x.mute),
            Solo(t) => self.editor.set_track(t, "Solo", false, |x| x.solo = !x.solo),
            _ => {}
        }
    }

    /// Insert effects: adding, choosing, their editors, order, bypass and parameters.
    fn mix_effects(&mut self, m: mix::MixMsg) {
        use mix::MixMsg::*;
        match m {
            AddEffect(owner, i) => {
                let Some(info) = self.playback.plugins.get(i).cloned() else { return };
                let bundle = info.bundle.to_string_lossy().into_owned();
                self.mix.fx = self.editor.add_insert(owner, &info.name, &bundle, &info.id);
            }
            SelectEffect(n) => self.mix.fx = Some(n),
            EffectEditor(n) => {
                self.mix.fx = Some(n);
                if let Some(pl) = self.playback.pool.effect(n) {
                    if pl.editor_is_open() {
                        pl.close_editor();
                    } else {
                        let title = self.editor.project.node(n).map(|x| x.name.clone()).unwrap_or_default();
                        if let Err(e) = pl.open_editor(&title) {
                            self.editor.status = e;
                        }
                    }
                }
            }
            RemoveEffect(owner, n) => {
                if let Some(pl) = self.playback.pool.effect(n) {
                    pl.close_editor();
                }
                self.editor.remove_insert(owner, n);
                if self.mix.fx == Some(n) {
                    self.mix.fx = None;
                }
            }
            MoveEffect(owner, n, by) => self.editor.move_insert(owner, n, by),
            Bypass(n) => self.editor.toggle_bypass(n),
            Param(n, id, v) => {
                if let Some(pl) = self.playback.pool.effect(n) {
                    pl.set_param(id, v);
                    // Kept with the project (saved, and restored on the next load).
                    if let Some(state) = pl.save_state().filter(|_| !pl.is_processing()) {
                        self.editor.project.plugin_state.insert(n, std::sync::Arc::new(state));
                    }
                    self.editor.modified = true;
                }
            }
            _ => {}
        }
    }

    /// The selected audio clip, and following a recording's tempo.
    fn mix_clips(&mut self, m: mix::MixMsg) {
        use mix::MixMsg::*;
        match m {
            ClipName(n) => self.edit_selected_clip("Rename audio", true, move |c| c.name = n),
            ClipGain(db) => self.edit_selected_clip("Audio gain", true, move |c| c.gain_db = db),
            ClipMute => self.edit_selected_clip("Mute audio", false, |c| c.mute = !c.mute),
            ClipCue(label) => {
                let player = self.editor.project.players.iter().find(|p| p.name == label).map(|p| p.id);
                self.edit_selected_clip("Audio cue", false, move |c| c.cue = player);
            }
            ClipCueLine => self.edit_selected_clip("Audio cue line", false, |c| c.cue_line = !c.cue_line),
            ClearClip(id) => self.playback.clear_clip(id),
            FollowClip => self.follow_clip(),
            FadeInShape(n) => {
                let s = corinzia_model::FadeShape::ALL.into_iter().find(|s| s.name() == n).unwrap_or_default();
                self.edit_selected_clip("Fade shape", false, move |c| c.fade_in_shape = s);
            }
            FadeOutShape(n) => {
                let s = corinzia_model::FadeShape::ALL.into_iter().find(|s| s.name() == n).unwrap_or_default();
                self.edit_selected_clip("Fade shape", false, move |c| c.fade_out_shape = s);
            }
            StripSilence => self.strip_silence(),
            StretchToBeats => self.stretch_to_beats(),
            ClearStretch => self.edit_selected_clip("Clear stretch markers", false, |c| c.warp.clear()),
            WarpMode(n) => {
                let m = corinzia_model::WarpMode::ALL.into_iter().find(|m| m.name() == n).unwrap_or_default();
                self.edit_selected_clip("Stretch mode", false, move |c| c.warp_mode = m);
            }
            FollowUnit(label) => self.mix.follow.unit = mix::FOLLOW_UNITS.iter().find(|u| u.0 == label).and_then(|u| u.1),
            FollowBars(b) => self.mix.follow.bars = b,
            ForgetFollowed => self.editor.forget_followed_tempo(),
            ClipSplit => {
                if let Some((t, c)) = self.mix.selected_clip {
                    let q = self.split_point();
                    self.split_clip_at(t, c, q);
                }
            }
            ClipRemove => {
                if let Some((t, c)) = self.mix.selected_clip.take() {
                    self.editor.delete_clip(t, c);
                }
            }
            _ => {}
        }
    }

    /// Plugin presets: naming, saving, loading and deleting.
    fn mix_presets(&mut self, m: mix::MixMsg) {
        use mix::MixMsg::*;
        match m {
            PresetName(n) => self.mix.preset_name = n,
            SavePreset(target) => {
                let (Some((pl, _)), Some(base)) = (self.preset_plugin(target), Self::preset_base()) else { return };
                let Some(state) = pl.save_state() else {
                    self.editor.status = format!("{} cannot save its state", pl.info.name);
                    return;
                };
                match presets::save(&base, &pl.info.id, &self.mix.preset_name, &state) {
                    Ok(name) => {
                        self.editor.status = format!("Preset {name} saved for {}", pl.info.name);
                        self.mix.preset_name.clear();
                    }
                    Err(e) => self.editor.status = e,
                }
            }
            LoadPreset(target, name) => {
                let (Some((pl, node)), Some(base)) = (self.preset_plugin(target), Self::preset_base()) else { return };
                match presets::load(&base, &pl.info.id, &name) {
                    Ok(state) if pl.load_state(&state) => {
                        if let Some(n) = node {
                            self.editor.project.plugin_state.insert(n, std::sync::Arc::new(state));
                            self.editor.modified = true;
                        }
                        self.editor.status = format!("{}: {name}", pl.info.name);
                    }
                    Ok(_) => self.editor.status = format!("{} did not accept the preset {name}", pl.info.name),
                    Err(e) => self.editor.status = e,
                }
            }
            DeletePreset(target, name) => {
                let (Some((pl, _)), Some(base)) = (self.preset_plugin(target), Self::preset_base()) else { return };
                if let Err(e) = presets::delete(&base, &pl.info.id, &name) {
                    self.editor.status = e;
                }
            }
            _ => {}
        }
    }

    /// What a track sends its instrument (dynamics controller, program, playing techniques) and the automation shown on its lane.
    fn mix_midi(&mut self, m: mix::MixMsg) {
        use mix::MixMsg::*;
        match m {
            AutoShow(t, label) => {
                match mix::auto_options(&self.editor.project, &self.playback, t).into_iter().find(|o| o.0 == label).and_then(|o| o.1) {
                    Some(target) => {
                        self.mix.auto_shown.insert(t, target);
                        self.editor.status = "Automation: click to add a point, drag to move, right-click to delete".into();
                    }
                    None => {
                        self.mix.auto_shown.remove(&t);
                    }
                }
            }
            DynamicsCc(t, label) => {
                let cc = match label.as_str() {
                    l if l.starts_with("CC1 ") => Some(1),
                    l if l.starts_with("CC11") => Some(11),
                    _ => None,
                };
                self.editor.set_track(t, "Dynamics controller", false, |x| x.dynamics_cc = cc);
            }
            TechAdd(t) => self.editor.set_track(t, "Playing technique", false, |x| {
                x.techniques.push(corinzia_model::TechniqueSwitch { technique: if x.techniques.is_empty() { "ord.".into() } else { "pizz.".into() }, action: corinzia_model::SwitchAction::Keyswitch(24 + x.techniques.len() as u8) })
            }),
            TechRemove(t, i) => self.editor.set_track(t, "Playing technique", false, |x| {
                if i < x.techniques.len() {
                    x.techniques.remove(i);
                }
            }),
            TechEdit(t, i, field, v) => self.editor.set_track(t, "Playing technique", false, |x| {
                if let Some(line) = x.techniques.get_mut(i) {
                    edit_technique(line, field, v);
                }
            }),
            Program(t, label) => {
                let program = presets::program_of(&label);
                self.editor.set_track(t, "MIDI program", false, |x| x.program = program);
            }
            _ => {}
        }
    }

    /// The plugin a preset target names, and its project node (where its state is kept).
    pub(crate) fn preset_plugin(&self, t: mix::Target) -> Option<(std::sync::Arc<corinzia_audio::host::Plugin>, Option<corinzia_model::Id>)> {
        match t {
            mix::Target::Effect(n) => self.playback.pool.effect(n).cloned().map(|p| (p, Some(n))),
            mix::Target::Track(id) => self.playback.pool.plugin_of_track(id).cloned().map(|p| (p, self.editor.project.track(id).and_then(|x| x.instrument_node))),
        }
    }

    /// The presets of the plugin the Mix tab shows.
    pub(crate) fn refresh_presets(&mut self) {
        let target = match (self.mix.fx, self.mix.strip) {
            (Some(n), _) => Some(mix::Target::Effect(n)),
            (None, Some(t)) if self.editor.project.track(t).is_some() => Some(mix::Target::Track(t)),
            _ => None,
        };
        self.mix.preset_names = match (target.and_then(|t| self.preset_plugin(t)), Self::preset_base()) {
            (Some((p, _)), Some(base)) => presets::list(&base, &p.info.id),
            _ => vec![],
        };
    }

    pub(crate) fn preset_base() -> Option<PathBuf> {
        if cfg!(test) {
            Some(std::env::temp_dir().join(format!("corinzia-test-presets-{}", std::process::id())))
        } else {
            presets::base()
        }
    }

    /// Shows a track's plugin editor, or closes it when open.
    pub(crate) fn toggle_editor(&mut self, track: corinzia_model::Id) {
        if self.playback.pool.editor_is_open(track) {
            self.playback.pool.close_editor(track);
            return;
        }
        let Some(t) = self.editor.project.track(track) else { return };
        let title = format!("{} — {}", t.name, self.playback.plugin_name(track));
        if let Err(e) = self.playback.pool.open_editor(track, &title) {
            self.editor.status = e;
        }
    }

    /// Places a sound file on an audio track (`None`, or not an audio
    /// track: a new one named after the file) at the caret of the movement edited. A file in the
    /// project's folder is kept by its relative path.
    /// A sound file onto an audio track (else a new one, named after the
    /// file), at a written position (quarters; none: the caret). The
    /// track it went on.
    pub(crate) fn add_audio_file(&mut self, track: Option<corinzia_model::Id>, path: &std::path::Path, at_q: Option<f64>) -> Option<corinzia_model::Id> {
        let t = self.place_audio_file(track, path, at_q);
        self.sync();
        t
    }

    /// [`add_audio_file`](Self::add_audio_file) without bringing playback
    /// up to date (several at once: then once).
    fn place_audio_file(&mut self, track: Option<corinzia_model::Id>, path: &std::path::Path, at_q: Option<f64>) -> Option<corinzia_model::Id> {
        let movement = self.editor.movement().map(|m| m.id)?;
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Audio".into());
        let folder = self.doc.path.as_deref().and_then(|p| p.parent());
        let file = match folder.and_then(|f| path.strip_prefix(f).ok()) {
            Some(rel) => rel.to_string_lossy().into_owned(),
            None => path.to_string_lossy().into_owned(),
        };
        // Decoded now, so a file Corinzia cannot read says so at once.
        if let Err(e) = self.playback.pool.media.get(&self.playback.pool.media.resolve(&file).to_string_lossy()) {
            self.editor.status = e;
            return None;
        }
        let at = arrange::seconds_of(self.movement_section(), at_q.unwrap_or_else(|| quarters(self.editor.caret)));
        let track = match track.filter(|t| self.editor.project.track(*t).is_some_and(|t| t.audio)) {
            Some(t) => t,
            None => self.editor.add_audio_track(&name),
        };
        if let Some(id) = self.editor.add_clip(track, corinzia_model::AudioClip::new(0, &name, &file, movement, at)) {
            self.mix.selected_clip = Some((track, id));
            self.mix.strip = Some(track);
        }
        Some(track)
    }

    /// Where a drop at a window point would go: on the arrange view, (an
    /// audio track there, or none: a new one; the beat there, quarters).
    pub(crate) fn drop_target(&self, p: iced::Point) -> Option<(Option<corinzia_model::Id>, f64)> {
        if self.tab != Tab::Mix || self.mix.roll.is_some() {
            return None;
        }
        let layout = self.prefs.layout;
        let top = TOOLBAR_HEIGHT + 1.0;
        let bottom = self.window.height - 28.0 - TRANSPORT_HEIGHT - 1.0 - if self.mix.mixer_hidden { 0.0 } else { layout.mixer_height + crate::splitter::SIZE };
        if p.y < top + arrange::RULER || p.y > bottom {
            return None;
        }
        let q = ((p.x - layout.header_width + self.mix.arrange_scroll) / self.mix.arrange_ppq).max(0.0).round() as f64;
        let row = ((p.y - top - arrange::RULER + self.mix.arrange_scroll_y) / layout.lane_height).floor() as usize;
        let track = match self.mix.arrange.rows.get(row) {
            Some(arrange::Row::Lane(l)) => self.mix.arrange.lanes.get(*l).filter(|l| l.audio).map(|l| l.track),
            _ => None,
        };
        Some((track, q))
    }

    /// Files dropped (at a window point, when known): sounds onto audio
    /// tracks (the one under the point, else new ones), a score opened.
    pub(crate) fn drop_files(&mut self, paths: Vec<std::path::PathBuf>, at: Option<iced::Point>) -> Task<Message> {
        let (sounds, others): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| crate::app::update::is_sound(p));
        let target = at.and_then(|p| self.drop_target(p));
        let mut first = target.and_then(|t| t.0);
        let q = target.map(|t| t.1);
        let mut added = 0;
        for path in &sounds {
            // The first onto the track under the drop; each other on a new one.
            if self.place_audio_file(first.take(), path, q).is_some() {
                added += 1;
            }
        }
        if added > 0 {
            self.sync();
        }
        if added > 1 {
            self.editor.status = format!("{added} sounds added");
        }
        match others.into_iter().next() {
            Some(score) if sounds.is_empty() => Task::done(Message::Dropped(score)),
            Some(other) => {
                self.editor.status = format!("{} not added: drop sounds and scores separately", other.display());
                Task::none()
            }
            None => Task::none(),
        }
    }

    /// The Mix tab's own keys, in the common DAW layout: + and − zoom along time, PageUp and PageDown the
    /// tracks' height, Ctrl+PageDown shows the whole movement; Home or W
    /// go to the start, End to the end; R turns the loop on or off; Ctrl+T
    /// adds a track; Ctrl+M shows or hides the mixer; Ctrl+Alt+Up and Down
    /// select the track above or below. (Space plays and stops, S splits
    /// and Delete removes a clip, as everywhere.)
    pub(crate) fn mix_key(&mut self, key: &iced::keyboard::Key, mods: iced::keyboard::Modifiers) -> Option<Task<Message>> {
        use iced::keyboard::{key::Named, Key};
        let (ctrl, alt) = (mods.control() || mods.logo(), mods.alt());
        let ar = |e: arrange::ArrangeEvent| Some(Task::done(Message::Arrange(e)));
        let h = self.prefs.layout.lane_height;
        match key {
            Key::Character(c) if !ctrl && !alt && (c.as_str() == "+" || c.as_str() == "=") => ar(arrange::ArrangeEvent::Zoom(1.25)),
            Key::Character(c) if !ctrl && !alt && c.as_str() == "-" => ar(arrange::ArrangeEvent::Zoom(0.8)),
            Key::Named(Named::PageUp) if !ctrl => ar(arrange::ArrangeEvent::LaneHeight(h * 1.25)),
            Key::Named(Named::PageDown) if !ctrl => ar(arrange::ArrangeEvent::LaneHeight(h / 1.25)),
            Key::Named(Named::PageDown) => {
                // The whole movement in view.
                let width = (self.window.width - self.prefs.layout.header_width).max(100.0);
                self.mix.arrange_ppq = (width / self.mix.arrange.length_q.max(1.0) as f32).clamp(2.0, 400.0);
                self.mix.arrange_scroll = 0.0;
                Some(Task::none())
            }
            Key::Named(Named::Home) => ar(arrange::ArrangeEvent::Locate(0.0)),
            Key::Character(c) if !ctrl && !alt && c.as_str().eq_ignore_ascii_case("w") => ar(arrange::ArrangeEvent::Locate(0.0)),
            Key::Named(Named::End) => ar(arrange::ArrangeEvent::Locate(self.mix.arrange.length_q)),
            Key::Character(c) if !ctrl && !alt && c.as_str().eq_ignore_ascii_case("r") => Some(self.act(Action::Cycle)),
            Key::Character(c) if ctrl && !alt && c.as_str().eq_ignore_ascii_case("t") => {
                self.new_audio_track();
                Some(Task::none())
            }
            Key::Character(c) if ctrl && !alt && c.as_str().eq_ignore_ascii_case("m") => {
                self.mix.mixer_hidden = !self.mix.mixer_hidden;
                Some(Task::none())
            }
            Key::Named(n @ (Named::ArrowUp | Named::ArrowDown)) if ctrl && alt => {
                let ids: Vec<corinzia_model::Id> = self.mix.arrange.lanes.iter().map(|l| l.track).collect();
                let at = self.mix.strip.and_then(|s| ids.iter().position(|t| *t == s));
                let next = match (at, n) {
                    (None, _) => 0,
                    (Some(i), Named::ArrowUp) => i.saturating_sub(1),
                    (Some(i), _) => (i + 1).min(ids.len().saturating_sub(1)),
                };
                self.mix.strip = ids.get(next).copied();
                Some(Task::none())
            }
            _ => None,
        }
    }

    /// A new audio track ("Audio n"), selected.
    pub(crate) fn new_audio_track(&mut self) {
        let n = self.editor.project.tracks.iter().filter(|t| t.audio).count() + 1;
        let id = self.editor.add_audio_track(&format!("Audio {n}"));
        self.mix.strip = Some(id);
    }

    /// Splits a clip at `q` (quarters into the movement): two clips that
    /// play as it did; the second selected. False (and a word in the status
    /// bar) when `q` is not inside the clip.
    pub(crate) fn split_clip_at(&mut self, track: corinzia_model::Id, clip: corinzia_model::Id, q: f64) -> bool {
        let Some(c) = self.editor.clip(track, clip).cloned() else { return false };
        let played = arrange::clip_length(&c, self.playback.pool.media.loaded(&c.file).as_deref());
        let at = arrange::seconds_of(self.movement_section(), q);
        match self.editor.split_clip(track, clip, at, played) {
            Some(id) => {
                self.mix.selected_clip = Some((track, id));
                true
            }
            None => {
                self.editor.status = "To split a clip, put the playhead (or the caret) inside it".into();
                false
            }
        }
    }

    /// The movement's tempo follows the selected clip: its beats found
    /// (the score's tempo there saying about how fast), the score's beats
    /// laid on them (see [`corinzia_perform::follow`]). One undo step; the
    /// status bar says what was found.
    /// While playing, the arrange view (or the piano roll) keeps up with
    /// the playhead smoothly: once it reaches the middle of the view it
    /// stays there and the music scrolls under it. Left of the middle it
    /// moves on its own; out of view to the left (a jump back) the view
    /// jumps to it.
    pub(crate) fn follow_arrange(&mut self) {
        let Some((id, q)) = self.playback.playhead() else { return };
        if Some(id) != self.editor.movement().map(|m| m.id) {
            return;
        }
        let width = (self.window.width - self.prefs.layout.header_width).max(100.0);
        let follow = |scroll: f32, ppq: f32| -> f32 {
            let x = q as f32 * ppq;
            if x > scroll + width / 2.0 {
                x - width / 2.0
            } else if x < scroll {
                x - 40.0
            } else {
                scroll
            }
        };
        if let Some(r) = self.mix.roll.as_mut() {
            r.scroll_x = follow(r.scroll_x, r.ppq).clamp(0.0, (r.content.length_q as f32 * r.ppq - 100.0).max(0.0));
        } else {
            self.mix.arrange_scroll = crate::arrange::clamp_scroll(follow(self.mix.arrange_scroll, self.mix.arrange_ppq), &self.mix.arrange, self.mix.arrange_ppq);
        }
    }

    pub(crate) fn follow_clip(&mut self) {
        use corinzia_perform::follow::{beat_unit, follow, Follow};
        let Some((track, clip)) = self.mix.selected_clip else { return };
        let (Some(c), Some(m)) = (self.editor.clip(track, clip).cloned(), self.editor.movement().cloned()) else { return };
        let media = &mut self.playback.pool.media;
        let data = match media.get(&media.resolve(&c.file).to_string_lossy()) {
            Ok(d) => d,
            Err(e) => {
                self.editor.status = e;
                return;
            }
        };
        // The sound the clip plays (stretched, if it is).
        let sr = data.sample_rate;
        let (sound, a, n) = corinzia_audio::stretch::clip_sound(&c, &data);
        let part: Vec<&[f32]> = sound.channels().into_iter().map(|ch| &ch[a.min(ch.len())..(a + n).min(ch.len())]).collect();
        let style = corinzia_perform::Style::of(&self.editor.project);
        let tempo = corinzia_perform::perform_with(&m, style.clone()).tempo;
        let q = tempo.quarter_at(c.at);
        let unit = self.mix.follow.unit.unwrap_or_else(|| beat_unit(&m, q));
        let guess = unit * 60.0 / tempo.tempo_at(q).max(1.0);
        let beats: Vec<f64> = corinzia_audio::analysis::track_beats(&part, sr, Some(guess)).into_iter().map(|t| t + c.at).collect();
        match follow(&m, &style, &beats, unit, if self.mix.follow.bars { Follow::Bars } else { Follow::Beats }) {
            Ok(r) => {
                self.editor.follow_tempo(track, clip, r.tempo, r.shift);
                let bar = corinzia_perform::perform_with(self.editor.movement().unwrap_or(&m), style).tempo.bar_at(r.first_q).bar;
                self.editor.status = format!("The score follows \"{}\": {} beats from bar {bar}, about {:.0} a minute", c.name, r.beats, r.bpm);
            }
            Err(e) => self.editor.status = format!("Could not follow \"{}\": {e}", c.name),
        }
    }

    /// The selected clip cut where it is silent (under −50 dB for a
    /// quarter of a second or more), the quiet parts gone, the rest where
    /// they were (10 ms either side kept). One undo step.
    pub(crate) fn strip_silence(&mut self) {
        let Some((track, clip)) = self.mix.selected_clip else { return };
        let Some(c) = self.editor.clip(track, clip).cloned() else { return };
        let media = &mut self.playback.pool.media;
        let data = match media.get(&media.resolve(&c.file).to_string_lossy()) {
            Ok(d) => d,
            Err(e) => {
                self.editor.status = e;
                return;
            }
        };
        // The sound the clip plays (stretched, if it is).
        let played = arrange::clip_length(&c, Some(&data));
        let sr = data.sample_rate;
        let (sound, a, n) = corinzia_audio::stretch::clip_sound(&c, &data);
        let part: Vec<&[f32]> = sound.channels().into_iter().map(|ch| &ch[a.min(ch.len())..(a + n).min(ch.len())]).collect();
        let pieces = corinzia_audio::analysis::sounding(&part, sr, -50.0, 0.25, 0.01);
        match pieces.as_slice() {
            [] => self.editor.status = format!("\"{}\" is silent throughout", c.name),
            [(x, y)] if *x < 0.02 && *y > played - 0.02 => self.editor.status = format!("\"{}\" has no silence to strip", c.name),
            _ => {
                let n = self.editor.split_into(track, clip, &pieces).len();
                self.editor.status = format!("\"{}\": {n} part{} kept", c.name, if n == 1 { "" } else { "s" });
            }
        }
    }

    /// Stretch markers on the selected clip's beats (as recorded), each
    /// moved onto the score's beat nearest the first and on from there one
    /// beat apart, so the recording plays in the score's tempo. Its beat is
    /// the meter's (or the one chosen to follow a recording by), or half
    /// or twice it, whichever the recording's pace is nearest. One undo
    /// step.
    pub(crate) fn stretch_to_beats(&mut self) {
        let Some((track, clip)) = self.mix.selected_clip else { return };
        let (Some(c), Some(m)) = (self.editor.clip(track, clip).cloned(), self.editor.movement().cloned()) else { return };
        let media = &mut self.playback.pool.media;
        let data = match media.get(&media.resolve(&c.file).to_string_lossy()) {
            Ok(d) => d,
            Err(e) => {
                self.editor.status = e;
                return;
            }
        };
        let sr = data.sample_rate;
        // The part of the file it plays, as recorded.
        let length = arrange::clip_length(&c, Some(&data));
        let (f0, f1) = (c.file_at(c.offset).max(0.0), c.file_at(c.offset + length).min(data.seconds()));
        let (a, b) = ((f0 * sr) as usize, (f1 * sr) as usize);
        let part: Vec<&[f32]> = data.channels().into_iter().map(|ch| &ch[a.min(ch.len())..b.min(ch.len())]).collect();
        let sec = self.movement_section().cloned();
        let sec = sec.as_ref();
        let q_at = |file: f64| arrange::quarter_of(sec, c.at + c.played_at(file) - c.offset);
        let q0 = q_at(f0);
        let style = corinzia_perform::Style::of(&self.editor.project);
        let tempo = corinzia_perform::perform_with(&m, style).tempo;
        let unit = self.mix.follow.unit.unwrap_or_else(|| corinzia_perform::follow::beat_unit(&m, q0));
        let guess = unit * 60.0 / tempo.tempo_at(tempo.quarter_at(c.at)).max(1.0);
        let beats: Vec<f64> = corinzia_audio::analysis::track_beats(&part, sr, Some(guess)).into_iter().map(|t| t + f0).collect();
        if beats.len() < 2 {
            self.editor.status = format!("Could not find a beat in \"{}\"", c.name);
            return;
        }
        // The recording's beat in the score's quarters, as it plays now.
        let mut gaps: Vec<f64> = beats.windows(2).map(|w| q_at(w[1]) - q_at(w[0])).collect();
        gaps.sort_by(f64::total_cmp);
        let pace = gaps[gaps.len() / 2].max(1e-6);
        let step = [unit / 2.0, unit, unit * 2.0].into_iter().min_by(|x, y| (pace / x).ln().abs().total_cmp(&(pace / y).ln().abs())).unwrap_or(unit);
        // The first beat onto the grid's nearest beat, the rest one by one.
        let first = (q_at(beats[0]) / step).round() * step;
        let mut warp: Vec<corinzia_model::WarpMarker> = Vec::new();
        // The clip's start stays where it is.
        if c.offset > 0.01 {
            warp.push(corinzia_model::WarpMarker { file: f0, played: c.offset });
        }
        for (i, &file) in beats.iter().enumerate() {
            let q = first + i as f64 * step;
            let played = arrange::seconds_of(sec, q) - c.at + c.offset;
            let last = warp.last().copied().unwrap_or(corinzia_model::WarpMarker { file: 0.0, played: 0.0 });
            let stretch = (played - last.played) / (file - last.file);
            if warp.last().is_some_and(|w| played <= w.played + 0.01 || file <= w.file) || !(1.0 / corinzia_model::MAX_STRETCH..=corinzia_model::MAX_STRETCH).contains(&stretch) {
                continue;
            }
            if played >= c.offset + length - 0.01 || file >= f1 - 0.01 {
                break;
            }
            warp.push(corinzia_model::WarpMarker { file, played });
        }
        // The clip's end stays where it is, with the same sound.
        let end = corinzia_model::WarpMarker { file: f1, played: c.offset + length };
        if let Some(last) = warp.last().copied() {
            let stretch = (end.played - last.played) / (end.file - last.file);
            if !(1.0 / corinzia_model::MAX_STRETCH..=corinzia_model::MAX_STRETCH).contains(&stretch) {
                warp.pop();
            }
        }
        warp.push(end);
        let n = warp.len();
        self.editor.edit_clip(track, clip, "Stretch to the beat", false, move |c| {
            c.length = length;
            c.warp = warp;
        });
        let bpm = 60.0 / ((beats[beats.len() - 1] - beats[0]) / (beats.len() - 1) as f64) * (unit / step);
        self.editor.status = format!("\"{}\" stretched onto the score's beat: {n} markers (it was about {bpm:.0} a minute)", c.name);
    }

    /// Where S splits the selected clip: the playhead while playing, else
    /// the caret (a click on the ruler puts it there).
    pub(crate) fn split_point(&self) -> f64 {
        self.playback.playhead().map(|(_, q)| q).unwrap_or_else(|| quarters(self.editor.caret))
    }

    /// Changes the selected clip; `live`: a slider or typing (one undo step
    /// until let go; playback catches up then).
    pub(crate) fn edit_selected_clip(&mut self, label: &str, live: bool, f: impl FnOnce(&mut corinzia_model::AudioClip)) {
        if let Some((t, c)) = self.mix.selected_clip {
            self.editor.edit_clip(t, c, label, live, f);
            self.mix.clip_dragged |= live;
        }
    }

    /// The playback timeline's section of the movement edited (its tempo:
    /// seconds to quarters).
    pub(crate) fn movement_section(&self) -> Option<&corinzia_audio::snapshot::Section> {
        let id = self.editor.movement()?.id;
        self.playback.timeline.sections.iter().find(|s| s.movement == id)
    }

    /// A drag step on the selected clip: `q` (quarters) is its new start,
    /// edge, or the end of a fade, applied to the clip as it was pressed;
    /// for the gain line, its gain (dB).
    pub(crate) fn drag_clip(&mut self, edit: arrange::ClipEdit, q: f64) {
        use arrange::ClipEdit;
        const SHORTEST: f64 = 0.01;
        let (Some((track, mut id)), Some(o)) = (self.mix.selected_clip, self.mix.clip_origin.clone()) else { return };
        if std::mem::take(&mut self.mix.clip_copy) {
            // Ctrl+drag: the copy moves, the original stays.
            let Some(copy) = self.editor.duplicate_clip(track, id) else { return };
            id = copy;
            self.mix.selected_clip = Some((track, id));
            self.editor.end_gesture();
        }
        let s = arrange::seconds_of(self.movement_section(), q);
        let file = self.playback.pool.media.loaded(&o.file).map(|d| o.played_length(d.seconds())).unwrap_or(f64::INFINITY);
        let label = match edit {
            ClipEdit::Move => "Move audio",
            ClipEdit::TrimStart | ClipEdit::TrimEnd => "Trim audio",
            ClipEdit::FadeIn | ClipEdit::FadeOut => "Fade audio",
            ClipEdit::Gain => "Audio gain",
            ClipEdit::Marker(_) => "Stretch audio",
        };
        self.mix.clip_dragged = true;
        self.editor.edit_clip(track, id, label, true, |c| match edit {
            ClipEdit::Move => c.at = s.max(0.0),
            ClipEdit::TrimStart => {
                // The start moves; the sound stays where it was.
                let at = s.clamp((o.at - o.offset).max(0.0), o.at + o.length - SHORTEST);
                let d = at - o.at;
                c.warp = o.warp.clone();
                (c.offset, c.length) = (o.offset, o.length);
                c.at = at;
                c.trim_to(o.offset + d, o.length - d);
                c.fade_in = o.fade_in.min(c.length);
                c.fade_out = o.fade_out.min(c.length - c.fade_in);
            }
            ClipEdit::TrimEnd => {
                c.warp = o.warp.clone();
                c.length = o.length;
                c.trim_to(o.offset, (s - o.at).clamp(SHORTEST, (file - o.offset).max(SHORTEST)));
                c.fade_out = o.fade_out.min(c.length);
                c.fade_in = o.fade_in.min(c.length - c.fade_out);
            }
            ClipEdit::FadeIn => c.fade_in = (s - o.at).clamp(0.0, o.length - o.fade_out),
            ClipEdit::FadeOut => c.fade_out = (o.at + o.length - s).clamp(0.0, o.length - o.fade_in),
            ClipEdit::Gain => c.gain_db = q.clamp(crate::fader::MIN_DB, 12.0),
            ClipEdit::Marker(i) => {
                // The marker's sound moves to the pointer (seconds as played).
                c.warp = o.warp.clone();
                c.move_marker(i, s - o.at + o.offset);
            }
        });
    }

    /// The preferences (the panes' sizes, recent scores, the metronome)
    /// into their file (not in tests).
    pub(crate) fn save_prefs(&mut self) {
        if !cfg!(test) {
            if let Err(e) = self.prefs.save() {
                self.editor.status = format!("Could not save the preferences: {e}");
            }
        }
    }

    /// The arrange view: clips, the cycle, folders, the caret, scrolling,
    /// zoom, the tracks' height, automation points.
    pub(crate) fn arrange_event(&mut self, e: arrange::ArrangeEvent) {
        match e {
        arrange::ArrangeEvent::ClipPress { track, clip, copy } => {
            let id = clip;
            self.mix.selected_clip = Some((track, id));
            self.mix.clip_dragged = false;
            self.mix.clip_copy = copy;
            // Its length made explicit: trims and fades measure from it.
            self.mix.clip_origin = self.editor.clip(track, id).cloned().map(|mut c| {
                c.length = arrange::clip_length(&c, self.playback.pool.media.loaded(&c.file).as_deref());
                c
            });
        }
        arrange::ArrangeEvent::ClipDrag { edit, q } => self.drag_clip(edit, q),
        arrange::ArrangeEvent::ClipSplit { track, clip, q } => {
            self.mix.selected_clip = Some((track, clip));
            self.split_clip_at(track, clip, q);
        }
        arrange::ArrangeEvent::MarkerAdd { track, clip, q } => {
            self.mix.selected_clip = Some((track, clip));
            let s = arrange::seconds_of(self.movement_section(), q);
            let data = self.editor.clip(track, clip).and_then(|c| self.playback.pool.media.loaded(&c.file));
            self.editor.edit_clip(track, clip, "Stretch marker", false, |c| {
                // Its end made explicit, so it is pinned as an anchor.
                c.length = arrange::clip_length(c, data.as_deref());
                c.add_marker(s - c.at + c.offset);
            });
        }
        arrange::ArrangeEvent::MarkerDelete { track, clip, index } => {
            self.mix.selected_clip = Some((track, clip));
            self.editor.edit_clip(track, clip, "Remove stretch marker", false, |c| {
                // The edges' anchors stay while inner markers lean on them.
                let inner = (0..c.warp.len()).filter(|&i| !c.is_edge_marker(i)).count();
                if index < c.warp.len() && (!c.is_edge_marker(index) || inner == 0) {
                    c.warp.remove(index);
                }
            });
        }
        arrange::ArrangeEvent::Cycle { from, to } => {
            if let Some(m) = self.editor.movement().map(|m| m.id) {
                self.playback.set_cycle(Some((m, from, to)));
            }
        }
        arrange::ArrangeEvent::OpenRoll(track) => self.open_roll(track),
        arrange::ArrangeEvent::ToggleFolder(name) => {
            if !self.mix.folded.remove(&name) {
                self.mix.folded.insert(name);
            }
        }
        arrange::ArrangeEvent::ClipRelease => {
            self.editor.end_gesture();
            if std::mem::take(&mut self.mix.clip_dragged) {
                self.editor.music_changed();
            }
            self.mix.clip_origin = None;
        }
        arrange::ArrangeEvent::Select(id) => {
            self.mix.selected_clip = None;
            self.editor.select(id);
            if id.is_some() {
                self.audition();
            }
        }
        arrange::ArrangeEvent::Locate(q) => {
            let at = Frac::new((q * 1024.0).round() as i64, 4096);
            self.editor.clear_selection();
            self.editor.caret = at.min(self.editor.movement().map(|m| m.length).unwrap_or(at));
            if self.playback.is_playing() {
                if let Some(m) = self.editor.movement().map(|m| m.id) {
                    self.playback.play_from(m, q);
                }
            }
        }
        arrange::ArrangeEvent::Scroll(d) => self.mix.arrange_scroll = arrange::clamp_scroll(self.mix.arrange_scroll + d, &self.mix.arrange, self.mix.arrange_ppq),
        arrange::ArrangeEvent::ScrollY(d) => self.mix.arrange_scroll_y = arrange::clamp_scroll_y(self.mix.arrange_scroll_y + d, &self.mix.arrange, self.prefs.layout.lane_height),
        arrange::ArrangeEvent::LaneHeight(h) => {
            // The row under the pointer stays put, roughly: the scroll in rows.
            let rows = self.mix.arrange_scroll_y / self.prefs.layout.lane_height;
            self.prefs.layout.lane_height = h.clamp(arrange::LANE_HEIGHTS.0, arrange::LANE_HEIGHTS.1);
            self.mix.arrange_scroll_y = arrange::clamp_scroll_y(rows * self.prefs.layout.lane_height, &self.mix.arrange, self.prefs.layout.lane_height);
            self.mix.arrange_cache.clear();
            self.mix.arrange_body.clear();
        }
        arrange::ArrangeEvent::HeaderWidth(w) => {
            self.prefs.layout.header_width = w.clamp(arrange::HEADER_WIDTHS.0, arrange::HEADER_WIDTHS.1);
            self.mix.arrange_cache.clear();
            self.mix.arrange_body.clear();
        }
        arrange::ArrangeEvent::LayoutDone => self.save_prefs(),
        arrange::ArrangeEvent::Mute(t) => self.mix(mix::MixMsg::Mute(t)),
        arrange::ArrangeEvent::Solo(t) => self.mix(mix::MixMsg::Solo(t)),
        arrange::ArrangeEvent::Zoom(k) => self.mix.arrange_ppq = (self.mix.arrange_ppq * k).clamp(6.0, 200.0),
        arrange::ArrangeEvent::ZoomAt { factor, x } => {
            let header = self.prefs.layout.header_width;
            let q = (x - header + self.mix.arrange_scroll) / self.mix.arrange_ppq;
            self.mix.arrange_ppq = (self.mix.arrange_ppq * factor).clamp(2.0, 400.0);
            self.mix.arrange_scroll = arrange::clamp_scroll(q * self.mix.arrange_ppq - (x - header), &self.mix.arrange, self.mix.arrange_ppq);
        }
        arrange::ArrangeEvent::AddTrack => self.new_audio_track(),
        arrange::ArrangeEvent::AutoAdd { lane, q, value } => {
            if let Some(t) = self.mix.arrange.lanes.get(lane).and_then(|l| self.mix.auto_shown.get(&l.track)).copied() {
                let at = Frac::new((q * 16.0).round() as i64, 64);
                self.editor.add_auto_point(t, at, value);
            }
        }
        arrange::ArrangeEvent::AutoMove { lane, index, q, value } => {
            if let Some(t) = self.mix.arrange.lanes.get(lane).and_then(|l| self.mix.auto_shown.get(&l.track)).copied() {
                let at = Frac::new((q * 16.0).round() as i64, 64);
                self.editor.move_auto_point(t, index, at, value);
            }
        }
        arrange::ArrangeEvent::AutoDelete { lane, index } => {
            if let Some(t) = self.mix.arrange.lanes.get(lane).and_then(|l| self.mix.auto_shown.get(&l.track)).copied() {
                self.editor.delete_auto_point(t, index);
            }
        }
        arrange::ArrangeEvent::AutoRelease => self.editor.end_gesture(),
        arrange::ArrangeEvent::AutoHold { lane, index } => {
            if let Some(t) = self.mix.arrange.lanes.get(lane).and_then(|l| self.mix.auto_shown.get(&l.track)).copied() {
                self.editor.toggle_auto_hold(t, index);
            }
        }
        }
    }
}

/// A playing-technique line edited in the Mix tab: its name, how it is
/// switched (keyswitch, program, controller, channel) and the values.
fn edit_technique(line: &mut corinzia_model::TechniqueSwitch, field: mix::TechField, v: String) {
    use corinzia_model::SwitchAction::*;
    let num = |s: &str| s.trim_start_matches("CC").split_whitespace().next().and_then(|n| n.parse::<u8>().ok());
    match field {
        mix::TechField::Technique => line.technique = v,
        mix::TechField::Kind => {
            line.action = match v.as_str() {
                "Program" => Program(0),
                "Controller" => Cc(32, 0),
                "Channel" => Channel(0),
                _ => Keyswitch(24),
            }
        }
        mix::TechField::Value => {
            line.action = match line.action {
                Keyswitch(k) => Keyswitch((0..128u8).find(|&n| mix::key_name(n) == v).unwrap_or(k)),
                Program(p) => Program(presets::program_of(&v).unwrap_or(p)),
                Cc(c, w) => Cc(num(&v).unwrap_or(c).min(127), w),
                Channel(c) => Channel(num(&v).map(|n| n.clamp(1, 16) - 1).unwrap_or(c)),
            }
        }
        mix::TechField::Value2 => {
            if let Cc(c, w) = line.action {
                line.action = Cc(c, num(&v).unwrap_or(w).min(127));
            }
        }
    }
}
