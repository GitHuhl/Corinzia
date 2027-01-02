//! Keyboard and menu actions, playback start/stop and popovers.

use super::*;

/// The popover's messages.
#[derive(Debug, Clone)]
pub(crate) enum PopoverMsg {
    Input(String),
    Submit,
    Close,
}

/// The keypad card's padding, its width, and its title bar's height (kept
/// on screen, as a window's).
pub(crate) const KEYPAD_PAD: f32 = 8.0;
pub(crate) const KEYPAD_WIDTH: f32 = 4.0 * 30.0 + 3.0 * 4.0 + 2.0 * KEYPAD_PAD + 2.0;
pub(crate) const KEYPAD_TITLE: f32 = 26.0;

impl App {
    /// A choice in a time signature's right-click menu.
    /// The keypad's page, closing it, and dragging it by its grip.
    pub(crate) fn keypad(&mut self, msg: KeypadMsg) {
        let k = &mut self.score.keypad;
        match msg {
            KeypadMsg::Page(p) => k.page = p.min(panels::KEYPAD_PAGES.len() as u8 - 1),
            KeypadMsg::Close => {
                self.prefs.keypad = false;
                self.save_prefs();
            }
            KeypadMsg::Hover(on) => k.hovered = on,
            KeypadMsg::Grab => k.grab = Some(None),
            KeypadMsg::Drag(p) => {
                let Some(g) = k.grab else { return };
                // Where it was taken: from the pointer's first move.
                let g = g.unwrap_or_else(|| {
                    let (x, y) = self.keypad_at();
                    iced::Vector::new(p.x - x, p.y - y)
                });
                self.score.keypad.grab = Some(Some(g));
                let (w, h) = self.keypad_room();
                self.prefs.keypad_at = ((p.x - g.x).clamp(0.0, w), (p.y - g.y).clamp(0.0, h));
            }
            KeypadMsg::Release => {
                if k.grab.take().is_some() {
                    self.save_prefs();
                }
            }
        }
    }

    /// A carried dynamic or mark: follows the pointer; let go on a note, it
    /// goes there (let go where it was taken: a click on its button).
    pub(crate) fn carry(&mut self, msg: CarryMsg) -> Task<Message> {
        match msg {
            CarryMsg::Move(p) => {
                if let Some(c) = &mut self.score.carry {
                    c.from.get_or_insert(p);
                    c.at = Some(p);
                }
                Task::none()
            }
            CarryMsg::Drop => {
                let Some(c) = self.score.carry.take() else { return Task::none() };
                let dragged = matches!((c.from, c.at), (Some(a), Some(b)) if a.distance(b) > 4.0);
                if !dragged {
                    return self.act(c.action);
                }
                let Some(p) = c.at else { return Task::none() };
                match self.note_at_window(p) {
                    Some(id) => {
                        self.editor.select(Some(id));
                        self.act(c.action)
                    }
                    None => {
                        self.editor.status = "Drop it on a note".into();
                        Task::none()
                    }
                }
            }
        }
    }

    /// The Score tab's side panel's width (as the person left it).
    pub(crate) fn side_width(&self) -> f32 {
        self.prefs.layout.notes_width.clamp(crate::prefs::Layout::NOTES.0, crate::prefs::Layout::NOTES.1)
    }

    /// The note or rest under a point in the window (the Score tab's page).
    pub(crate) fn note_at_window(&self, p: iced::Point) -> Option<u64> {
        if self.tab != Tab::Score {
            return None;
        }
        let v = self.viewport();
        let (x, y) = (p.x - self.side_width() - crate::splitter::SIZE, p.y - TOOLBAR_HEIGHT - 1.0);
        if x < 0.0 || y < 0.0 || x > v.width || y > v.height {
            return None;
        }
        let scale = self.score.zoom * crate::score_view::BASE_PX;
        let desk = iced::Point::new((x - self.score.pan.x) / scale, (y - self.score.pan.y) / scale);
        let origins = crate::score_view::page_origins(&self.score.pages, self.page_column());
        let id = crate::score_view::hit_test(&self.score.pages, &origins, desk)?;
        self.editor.event_of_id(id).is_some().then_some(id)
    }

    /// The current movement's text boxes as desk rectangles (Page view).
    pub(crate) fn text_boxes(&self) -> Vec<(u64, iced::Rectangle)> {
        let Some(m) = self.editor.movement() else { return vec![] };
        if self.score.view != View::Page {
            return vec![];
        }
        let pages = self.pages_of(self.editor.movement);
        let origins = crate::score_view::page_origins(&self.score.pages, self.page_column());
        m.annotations
            .iter()
            .filter_map(|a| {
                let k = (pages.start + a.page).min(pages.end.checked_sub(1)?);
                let o = origins.get(k)?;
                let (w, s) = (a.width as f32, a.size as f32);
                let h = corinzia_layout::layout::annotation_height(&a.text, w, s);
                Some((a.id, iced::Rectangle::new(iced::Point::new(o.x + a.x as f32, o.y + a.y as f32), iced::Size::new(w, h))))
            })
            .collect()
    }

    /// A text box added on the page in the middle of the view, selected,
    /// its card open to type into.
    pub(crate) fn add_text_box(&mut self) -> Task<Message> {
        if self.score.view != View::Page {
            self.editor.status = "Text boxes go on the pages: switch to Page view".into();
            return Task::none();
        }
        let v = self.viewport();
        let scale = self.score.zoom * crate::score_view::BASE_PX;
        let centre = iced::Point::new((v.width / 2.0 - self.score.pan.x) / scale, (v.height / 2.0 - self.score.pan.y) / scale);
        let pages = self.pages_of(self.editor.movement);
        let origins = crate::score_view::page_origins(&self.score.pages, self.page_column());
        // The movement's page nearest the middle of the view.
        let Some(k) = pages.clone().min_by(|&a, &b| {
            let d = |k: usize| {
                let (o, p) = (origins[k], &self.score.pages[k]);
                let r = iced::Rectangle::new(iced::Point::new(o.x, o.y), iced::Size::new(p.width, p.height));
                (r.center().x - centre.x).abs() / r.width + (r.center().y - centre.y).abs() / r.height
            };
            d(a).total_cmp(&d(b))
        }) else {
            return Task::none();
        };
        let (o, p) = (origins[k], &self.score.pages[k]);
        let x = ((centre.x - o.x) - 15.0).clamp(0.0, (p.width - 30.0).max(0.0));
        let y = (centre.y - o.y).clamp(0.0, (p.height - 4.0).max(0.0));
        if let Some(id) = self.editor.add_annotation(k - pages.start, x as f64, y as f64, "") {
            self.editor.clear_selection();
            self.score.text_box = Some(id);
            self.sync();
            return self.open_text_box(id);
        }
        Task::none()
    }

    /// Opens the card that types into text box `id`.
    pub(crate) fn open_text_box(&mut self, id: u64) -> Task<Message> {
        let Some(a) = self.editor.annotation(id) else { return Task::none() };
        let text = a.text.clone();
        self.score.text_box = Some(id);
        self.score.text_edit = Some((id, text));
        // Typed into at once.
        Task::batch([iced::widget::operation::focus(TEXT_BOX_INPUT), iced::widget::operation::select_all(TEXT_BOX_INPUT)])
    }

    /// The text box card: typing (one undo step for the whole), its size,
    /// deleting it, closing the card.
    pub(crate) fn text_box(&mut self, msg: TextBoxMsg) {
        let Some((id, typed)) = &mut self.score.text_edit else { return };
        let id = *id;
        match msg {
            TextBoxMsg::Edit(text) => {
                typed.clone_from(&text);
                self.editor.edit_annotation(id, "Type text", |a| a.text = text);
                self.sync();
            }
            TextBoxMsg::Size(by) => {
                self.editor.end_gesture();
                self.editor.edit_annotation(id, "Text size", |a| a.size = (a.size + by).max(0.8));
                self.sync();
            }
            TextBoxMsg::Delete => {
                self.editor.delete_annotation(id);
                self.score.text_edit = None;
                self.score.text_box = None;
                self.sync();
            }
            TextBoxMsg::Done => {
                self.editor.end_gesture();
                self.score.text_edit = None;
                // Left empty: nothing to print, so it goes.
                if self.editor.annotation(id).is_some_and(|a| a.text.trim().is_empty()) {
                    self.editor.delete_annotation(id);
                    self.score.text_box = None;
                    self.sync();
                }
            }
        }
    }

    /// The Room tab's controls and its floor plan.
    pub(crate) fn room(&mut self, msg: RoomMsg) {
        let ed = &mut self.editor;
        match msg {
            RoomMsg::Kind(k) => ed.set_room(k),
            RoomMsg::Width(v) => ed.edit_room("Room width", |r| r.width = v),
            RoomMsg::Depth(v) => ed.edit_room("Room depth", |r| r.depth = v),
            RoomMsg::Height(v) => ed.edit_room("Room height", |r| r.height = v),
            RoomMsg::Reverb(v) => ed.edit_room("Reverberation time", |r| r.reverb_time = v),
            RoomMsg::Bright(v) => ed.edit_room("Brightness", |r| r.brightness = v),
            RoomMsg::TreeWidth(v) => ed.edit_room("Tree width", |r| r.tree_width = v),
            RoomMsg::AddMics(set) => {
                ed.end_gesture();
                ed.add_mics(set);
            }
            RoomMsg::RemoveMic(k) => {
                ed.end_gesture();
                ed.remove_mic(k);
            }
            RoomMsg::MicPattern(k, v) => ed.edit_mic(k, "Microphone pattern", |m| m.pattern = v),
            RoomMsg::MicAim(k, v) => ed.edit_mic(k, "Aim microphone", |m| m.aim = v.to_radians()),
            RoomMsg::MicHeight(k, v) => ed.edit_mic(k, "Microphone height", |m| m.height = v),
            RoomMsg::Plan(crate::room_view::RoomEvent::Mic { k, x, y }) => {
                ed.end_gesture();
                ed.edit_mic(k, "Move microphone", |m| (m.x, m.y) = (x, y));
                ed.end_gesture();
            }
            RoomMsg::Released => ed.end_gesture(),
            RoomMsg::ResetSeats => {
                ed.end_gesture();
                ed.edit_room("Seat everyone again", |r| r.seats.clear());
            }
            RoomMsg::Plan(crate::room_view::RoomEvent::Seat { track, x, y }) => {
                ed.end_gesture();
                ed.seat(track, x, y);
                ed.end_gesture();
            }
            RoomMsg::Plan(crate::room_view::RoomEvent::Seats(moves)) => {
                ed.end_gesture();
                ed.seat_many(&moves);
                ed.end_gesture();
            }
            RoomMsg::Plan(crate::room_view::RoomEvent::Tree { x, y }) => {
                ed.end_gesture();
                ed.edit_room("Move the tree", |r| r.tree = (x, y));
                ed.end_gesture();
            }
        }
        self.sync();
    }

    /// The Drum Room tab's controls and its floor plan.
    pub(crate) fn drum_room(&mut self, msg: DrumMsg) {
        let ed = &mut self.editor;
        match msg {
            DrumMsg::Kind(k) => {
                ed.end_gesture();
                ed.set_drum_room(k);
            }
            DrumMsg::On(on) => {
                ed.end_gesture();
                ed.edit_drum_room(if on { "Drum room on" } else { "Drum room off" }, |r| r.on = on);
                ed.end_gesture();
            }
            DrumMsg::Width(v) => ed.edit_drum_room("Drum room width", |r| r.width = v),
            DrumMsg::Depth(v) => ed.edit_drum_room("Drum room depth", |r| r.depth = v),
            DrumMsg::Height(v) => ed.edit_drum_room("Drum room height", |r| r.height = v),
            DrumMsg::Reverb(v) => ed.edit_drum_room("Drum room reverberation", |r| r.reverb_time = v),
            DrumMsg::Bright(v) => ed.edit_drum_room("Drum room brightness", |r| r.brightness = v),
            DrumMsg::RemoveMic(k) => {
                ed.end_gesture();
                ed.remove_drum_mic(k);
            }
            DrumMsg::MicPattern(k, v) => ed.edit_drum_mic(k, "Microphone pattern", |m| m.pattern = v),
            DrumMsg::MicAim(k, v) => ed.edit_drum_mic(k, "Aim microphone", |m| m.aim = v.to_radians()),
            DrumMsg::MicHeight(k, v) => ed.edit_drum_mic(k, "Microphone height", |m| m.height = v),
            DrumMsg::Released => ed.end_gesture(),
            DrumMsg::Plan(crate::drum_view::DrumEvent::Kit { x, y }) => {
                ed.end_gesture();
                ed.move_kit(x, y);
                ed.end_gesture();
            }
            DrumMsg::Plan(crate::drum_view::DrumEvent::Mic { k, x, y }) => {
                ed.end_gesture();
                ed.edit_drum_mic(k, "Move microphone", |m| (m.x, m.y) = (x, y));
                ed.end_gesture();
            }
        }
        self.sync();
    }

    /// How far right and down the keypad may go: whole across the score's
    /// area, and its title bar always in it (to drag it back by).
    pub(crate) fn keypad_room(&self) -> (f32, f32) {
        let v = self.viewport();
        ((v.width - KEYPAD_WIDTH).max(0.0), (v.height - KEYPAD_TITLE).max(0.0))
    }

    /// The navigator: closing it, dragging its window, and a press or drag
    /// in its miniature, which centres the view on that point.
    pub(crate) fn navigator(&mut self, msg: NavMsg) {
        match msg {
            NavMsg::Close => {
                self.prefs.navigator = false;
                self.save_prefs();
            }
            NavMsg::Hover(on) => self.score.nav.hovered = on,
            NavMsg::Grab => self.score.nav.grab = Some(None),
            NavMsg::Drag(p) => {
                let Some(g) = self.score.nav.grab else { return };
                let g = g.unwrap_or_else(|| {
                    let (x, y) = self.navigator_at();
                    iced::Vector::new(p.x - x, p.y - y)
                });
                self.score.nav.grab = Some(Some(g));
                let (w, h) = self.navigator_room();
                self.prefs.navigator_at = ((p.x - g.x).clamp(0.0, w), (p.y - g.y).clamp(0.0, h));
            }
            NavMsg::Release => {
                if self.score.nav.grab.take().is_some() {
                    self.save_prefs();
                }
            }
            NavMsg::Jump(at) => {
                let v = self.viewport();
                let scale = self.score.zoom * crate::score_view::BASE_PX;
                self.score.pan = iced::Vector::new(v.width / 2.0 - at.x * scale, v.height / 2.0 - at.y * scale);
            }
        }
    }

    /// The navigator window's height: its title bar and the miniature.
    pub(crate) fn navigator_height(&self) -> f32 {
        KEYPAD_TITLE + crate::navigator::height(&self.score.pages) + 2.0 * KEYPAD_PAD + 2.0
    }

    /// How far right and down the navigator may go: whole across, and its
    /// title bar always in the score's area.
    pub(crate) fn navigator_room(&self) -> (f32, f32) {
        let v = self.viewport();
        ((v.width - crate::navigator::WIDTH - 2.0 * KEYPAD_PAD - 2.0).max(0.0), (v.height - KEYPAD_TITLE).max(0.0))
    }

    /// Where the navigator stands (by default at the score's bottom right).
    pub(crate) fn navigator_at(&self) -> (f32, f32) {
        let (w, h) = self.navigator_room();
        let (x, y) = self.prefs.navigator_at;
        let x = if x < 0.0 { w - 16.0 } else { x };
        let y = if y < 0.0 { self.viewport().height - self.navigator_height() - 16.0 } else { y };
        (x.clamp(0.0, w), y.clamp(0.0, h))
    }

    /// Where the keypad stands (by default at the score's top right).
    pub(crate) fn keypad_at(&self) -> (f32, f32) {
        let (w, h) = self.keypad_room();
        let (x, y) = self.prefs.keypad_at;
        let x = if x < 0.0 { w - 16.0 } else { x };
        (x.clamp(0.0, w), y.clamp(0.0, h))
    }

    pub(crate) fn menu(&mut self, msg: MenuMsg) -> Task<Message> {
        let Some(menu) = self.score.menu.take() else { return Task::none() };
        use corinzia_score::score::ids;
        match (msg, menu.what) {
            (MenuMsg::Hide(hidden), Marked::Time(meter)) => {
                self.editor.set_meter_hidden(meter, hidden);
                self.editor.select(Some(ids::meter(meter)));
                self.sync();
            }
            (MenuMsg::Hide(hidden), Marked::Tempo(i)) => {
                self.editor.set_tempo_hidden(i, hidden);
                self.editor.select(Some(ids::tempo(i)));
                self.sync();
            }
            // A tempo mark: its popover with its text, as a double-click.
            (MenuMsg::Change, Marked::Tempo(i)) => return self.edit_on_page(ids::tempo(i)),
            (MenuMsg::Change, Marked::Time(_)) => {
                self.editor.target_mark(menu.lane, menu.at, PopoverKind::Time);
                self.sync();
                self.score.popover = Some(Popover { kind: PopoverKind::Time, input: String::new(), error: None, target: None, anchor: Some(menu.screen) });
                return iced::widget::operation::focus(POPOVER_INPUT);
            }
        }
        Task::none()
    }

    pub(crate) fn act(&mut self, a: Action) -> Task<Message> {
        // The Score is not edited while it plays.
        if self.tab == Tab::Score && self.playback.is_playing() && a.edits() {
            self.editor.status = "Stop playback to edit".into();
            return Task::none();
        }
        // A text box selected: Delete removes it, Escape lets it go, Enter
        // types into it.
        if let Some(id) = self.score.text_box.filter(|id| self.editor.annotation(*id).is_some()) {
            match a {
                Action::Delete | Action::Backspace => {
                    self.editor.delete_annotation(id);
                    self.score.text_box = None;
                    self.sync();
                    return Task::none();
                }
                Action::Escape => {
                    self.score.text_box = None;
                    self.sync();
                    return Task::none();
                }
                Action::Break { page: false } => return self.open_text_box(id),
                _ => {}
            }
        }
        if a == Action::AddTextBox {
            return self.add_text_box();
        }
        if let Action::Carry(action, glyph) = a {
            self.score.carry = Some(Carry { action: *action, glyph, from: None, at: None });
            return Task::none();
        }
        if self.slur_action(&a) {
            self.sync();
            return Task::none();
        }
        let audition = matches!(a, Action::Note { .. } | Action::Pitch(_) | Action::Nudge(_) | Action::Accidental(_) | Action::Transpose(_) | Action::Step { .. } | Action::Edge { .. } | Action::Staff(_));
        let reveal = matches!(
            a,
            Action::Note { .. } | Action::Rest | Action::Step { .. } | Action::Edge { .. } | Action::Staff(_) | Action::Extend(_) | Action::CaretBy(_) | Action::CaretBar(_) | Action::CaretBarEdge { .. } | Action::CaretStaff(_) | Action::Paste | Action::PasteCue
        );
        let task = self.act_inner(a);
        if reveal {
            self.sync();
            self.reveal();
        }
        if audition && self.playback.problem.is_none() && !self.playback.is_playing() {
            self.audition();
        }
        task
    }

    /// Keys on a selected slur: Shift+←→ move its end a note, Alt+←→ its
    /// start, X flips it, Delete removes it, Escape deselects.
    pub(crate) fn slur_action(&mut self, a: &Action) -> bool {
        // A selected hairpin: the same keys, but no flipping.
        if self.editor.selected_hairpin().is_some() {
            let ed = &mut self.editor;
            match a {
                Action::Extend(d) => ed.step_hairpin(editor::SlurHandle::End, *d),
                Action::Nudge(d) => ed.step_hairpin(editor::SlurHandle::Start, *d),
                Action::Delete | Action::Backspace => ed.delete_hairpin(),
                Action::Escape => ed.clear_selection(),
                _ => return false,
            }
            return true;
        }
        let Some(id) = self.editor.selected_slur() else {
            if matches!(a, Action::Flip) {
                self.editor.status = "Select a slur first (click its curve)".into();
                return true;
            }
            return false;
        };
        let above = score_view::slur_above(&self.score.pages, id).unwrap_or(true);
        let ed = &mut self.editor;
        match a {
            Action::Extend(d) => ed.step_slur(editor::SlurHandle::End, *d),
            Action::Nudge(d) => ed.step_slur(editor::SlurHandle::Start, *d),
            Action::Flip => ed.flip_slur(above),
            Action::Delete | Action::Backspace => ed.delete_slur(),
            Action::Escape => ed.clear_selection(),
            _ => return false,
        }
        true
    }

    pub(crate) fn act_inner(&mut self, a: Action) -> Task<Message> {
        let ed = &mut self.editor;
        ed.status.clear(); // the action reports its own outcome
        match a {
            // (Taken up in `act`.)
            Action::Carry(..) => {}
            Action::PlayStop => self.play_stop(),
            Action::Cycle => {
                // A passage selected: cycle it; else the cycle on or off.
                match (ed.range, ed.movement().map(|m| m.id)) {
                    (Some(r), Some(m)) => {
                        self.playback.set_cycle(Some((m, quarters(r.from), quarters(r.to))));
                        ed.status = format!("Cycling bars {}–{}", corinzia_edit::bar_number(ed.movement().unwrap(), r.from).0, corinzia_edit::bar_number(ed.movement().unwrap(), r.to - Frac::new(1, 64)).0);
                    }
                    _ if self.playback.cycle.is_none() => ed.status = "Select a passage to cycle (or Shift+drag along the arrange view's ruler)".into(),
                    _ => self.playback.toggle_cycle(),
                }
            }
            Action::Metronome => {
                self.prefs.metronome = !self.prefs.metronome;
                self.playback.set_metronome(self.prefs.metronome, self.prefs.count_in);
                let on = self.prefs.metronome;
                self.save_prefs();
                self.editor.status = if on { "Metronome on (Alt+M)" } else { "Metronome off" }.into();
            }
            Action::Phrasing(on) => {
                ed.set_phrasing(on);
                ed.status = if on { "Phrasing on: phrases shaped, the end slowing, accents, players' timing" } else { "Phrasing off: played as written" }.into();
            }
            Action::Lyrics(v) => {
                ed.lyric_verse = v;
                let t = self.open_popover(PopoverKind::Lyrics);
                self.sync();
                return t;
            }
            Action::ShowScore => self.tab = Tab::Score,
            Action::ShowMix => {
                self.tab = Tab::Mix;
                ed.set_input_mode(false); // the keyboard follows the visible tab
                if self.playback.plugins.is_empty() {
                    self.playback.scan();
                }
            }
            Action::ShowPanel(n) => {
                self.score.panel = match n {
                    0 => Panel::Notes,
                    1 => Panel::Structure,
                    _ => Panel::Motifs,
                };
            }
            Action::ShowExplore => {
                self.tab = Tab::Explore;
                ed.set_input_mode(false);
            }
            Action::ShowRoom => {
                self.tab = Tab::Room;
                ed.set_input_mode(false);
            }
            Action::ShowDrumRoom => {
                if !ed.project.drum_kits().is_empty() {
                    self.tab = Tab::DrumRoom;
                    ed.set_input_mode(false);
                }
            }
            Action::AddMotif => match ed.motif_from_selection() {
                Ok(m) => self.dialogs.motif = Some(MotifDialog::new(&ed.project, m, true)),
                Err(e) => ed.status = e,
            },
            Action::EditMotif(id) => {
                if let Some(m) = ed.project.motifs.iter().find(|m| m.id == id).cloned() {
                    self.dialogs.motif = Some(MotifDialog::new(&ed.project, m, false));
                }
            }
            Action::DeleteMotif(id) => ed.delete_motif(id),
            Action::ShowMotif(id) => {
                if ed.show_motif(id) {
                    self.tab = Tab::Score;
                } else {
                    ed.status = "Its passage is no longer in the score".into();
                }
            }
            Action::AuditionMotif(id) => self.audition_motif(id),
            Action::ToggleInput => ed.set_input_mode(!ed.input_mode),
            Action::SetInput(on) => ed.set_input_mode(on),
            Action::Escape => {
                if self.dialogs.help || self.dialogs.export_menu || self.dialogs.demo_menu || self.dialogs.recent_menu {
                    self.dialogs.help = false;
                    self.dialogs.export_menu = false;
                    self.dialogs.demo_menu = false;
                    self.dialogs.recent_menu = false;
                } else if self.score.menu.take().is_some() || self.score.popover.take().is_some() {
                } else if ed.input_mode {
                    ed.set_input_mode(false)
                } else {
                    ed.clear_selection()
                }
            }
            Action::Note { step, chord } => ed.enter_note(step, chord),
            Action::Rest => ed.enter_rest(),
            Action::Duration(d) => {
                ed.spec.base = corinzia_edit::BaseDuration::ALL[(d as usize).min(corinzia_edit::BaseDuration::ALL.len() - 1)];
                // Outside note input the selected music takes the duration.
                if !ed.input_mode {
                    ed.set_selection_duration();
                }
            }
            Action::Dots if !ed.input_mode && ed.has_selection() => ed.cycle_selection_dots(),
            Action::Dots => ed.cycle_dots(),
            Action::Pitch(step) => ed.repitch_selection(step),
            Action::Nudge(d) => ed.nudge(d),
            Action::Grid(i) => ed.grid = i.min(editor::GRIDS.len() - 1),
            Action::GridStep(d) => ed.step_grid(d),
            Action::Accidental(x) if !ed.input_mode && ed.has_selection() => ed.set_selection_accidental(x),
            Action::Triplet => ed.toggle_triplets(),
            Action::GraceInput(slash) => ed.toggle_grace_input(slash),
            Action::Movement(i) => {
                if ed.chant.is_some() {
                    ed.show_chant(None);
                }
                ed.switch_movement(i);
            }
            Action::Chant(i) => ed.show_chant(i),
            Action::AddChant => ed.add_chant(corinzia_byz::Echos::First),
            Action::DeleteChant => ed.delete_chant(),
            Action::ChantNeume(q) => ed.chant_neume(q),
            Action::ChantTime(k) => {
                use corinzia_byz::TimeSign::*;
                ed.chant_time(match k {
                    0 => &[Klasma],
                    1 => &[Gorgon, Digorgon, Trigorgon],
                    _ => &[Dipli, Tripli],
                })
            }
            Action::ChantFthora => ed.chant_fthora(),
            Action::ChantMartyria => ed.chant_martyria(),
            Action::ChantBreak => ed.chant_break(),
            Action::ChantIson => ed.chant_toggle_ison(),
            Action::MovementStep(d) => {
                let i = (ed.movement as i64 + d).clamp(0, ed.project.movements.len() as i64 - 1) as usize;
                ed.switch_movement(i);
            }
            Action::AddMovement => ed.add_movement(),
            Action::DeleteMovement => ed.delete_movement(),
            Action::TupletOff => {
                ed.tuplet_input = None;
                ed.status = "Tuplet input off".into();
            }
            Action::Accidental(x) => ed.toggle_accidental(x),
            Action::ChordMode => ed.chord_mode = !ed.chord_mode,
            Action::Tie => ed.toggle_tie(),
            Action::Voice => ed.cycle_voice(),
            Action::SetVoice(v) => ed.set_voice(v),
            Action::Articulation(f) => ed.toggle_articulation(f),
            Action::Dynamic(d) => ed.set_dynamic(d),
            Action::Slur => ed.add_slur(),
            Action::Hairpin { crescendo } => ed.add_hairpin(crescendo),
            Action::Repeat => ed.repeat_selection(),
            Action::CaretBy(d) => ed.move_caret(d),
            Action::CaretBar(d) => ed.move_caret_bar(d),
            Action::CaretBarEdge { end } => ed.caret_to_bar_edge(end),
            Action::CaretStaff(d) => ed.move_caret_staff(d),
            Action::Step { dir, bar } => ed.select_step(dir, bar),
            Action::FitWidth => self.fit_width(),
            Action::Transposed => {
                ed.transposed = !ed.transposed;
                ed.status = if ed.transposed { "Transposed score: written pitches; letters you type are written pitches" } else { "Concert pitch" }.into();
                self.score.engraved = None;
            }
            Action::Help => self.dialogs.help = !self.dialogs.help,
            Action::SmallStaff | Action::AddOssia | Action::RemoveOssia => {
                let r = match a {
                    Action::SmallStaff => ed.toggle_small_staff(),
                    Action::AddOssia => ed.add_ossia(),
                    _ => ed.remove_ossia(),
                };
                if let Err(e) = r {
                    ed.status = e;
                }
            }
            Action::PictureFrame => return self.pick_file_for(browser::Purpose::Picture, false),
            Action::BlankPage => {
                if let Err(e) = ed.add_blank_page() {
                    ed.status = e;
                }
            }
            Action::AddInterval(i) => ed.add_interval(i),
            Action::AddTextBox => {} // (in `act`)
            Action::Keypad => {
                self.prefs.keypad = !self.prefs.keypad;
                self.save_prefs();
            }
            Action::Navigator => {
                self.prefs.navigator = !self.prefs.navigator;
                self.save_prefs();
            }
            Action::Flip => {} // a slur's (slur_action)
            Action::Extend(d) => ed.extend_step(d),
            Action::Edge { last } => ed.select_edge(last),
            Action::Staff(d) => ed.select_staff(d),
            Action::Transpose(s) => ed.transpose_selection(s),
            Action::Backspace => ed.backspace(),
            Action::Delete => ed.delete_selection(),
            Action::Copy => ed.copy(),
            Action::Cut => ed.cut(),
            Action::Paste => ed.paste(),
            Action::PasteCue => ed.paste_cue(),
            Action::Tab => ed.toggle_tab(),
            Action::CrossStaff(d) => ed.cross_staff(d),
            Action::SelectAll => ed.select_all(),
            Action::Beam(mode) => ed.set_beam(mode),
            Action::Break { page } => {
                // In the part shown, or the full score.
                if let Err(e) = ed.toggle_break(page, self.score.part) {
                    ed.status = e;
                }
            }
            Action::MoveToVoice(v) => {
                if let Err(e) = ed.move_to_voice(v) {
                    ed.status = e;
                }
            }
            Action::SwapVoices(a, b) => {
                if let Err(e) = ed.swap_voices(a, b) {
                    ed.status = e;
                }
            }
            Action::RemoveVoiceRests => {
                if let Err(e) = ed.remove_voice_rests() {
                    ed.status = e;
                }
            }
            Action::VoiceColours => {
                self.prefs.voice_colours = !self.prefs.voice_colours;
                ed.status = if self.prefs.voice_colours { "Notes coloured by voice" } else { "Notes in black" }.into();
                self.save_prefs();
            }
            Action::AllMovements => {
                self.score.all_movements = !self.score.all_movements;
                if self.score.all_movements && self.score.view != View::Page {
                    self.score.view = View::Page;
                }
                self.score.engraved = None;
                ed.status = if self.score.all_movements { "All movements, one after another" } else { "One movement at a time" }.into();
            }
            Action::Preferences => self.prefs_msg(PrefsMsg::Open),
            Action::Layout => {
                let p = &ed.project;
                self.dialogs.layout = Some(LayoutDialog {
                    styles: false,
                    parts: self.score.part.is_some(),
                    fields: [LayoutFields::of(&p.layout), LayoutFields::of(&p.part_layout)],
                    texts: [p.subtitle.clone(), p.lyricist.clone(), p.arranger.clone(), p.copyright.clone()],
                    error: None,
                });
            }
            Action::Explode | Action::Reduce => {
                let r = if a == Action::Explode { ed.explode() } else { ed.reduce() };
                if let Err(e) = r {
                    ed.status = e;
                }
            }
            Action::SelectSimilar => {
                if let Err(e) = ed.select_similar() {
                    ed.status = e;
                }
            }
            Action::InsertBar => ed.insert_bars(1),
            Action::DeleteBars => ed.delete_bars(),
            Action::FirstSecondEndings => ed.add_first_second_endings(),
            Action::Undo => ed.undo(),
            Action::Redo => ed.redo(),
            Action::Save if self.doc.path.is_some() => self.save(self.doc.path.clone().unwrap()),
            Action::Save | Action::SaveAs => return self.ask_save_path(),
            Action::Open => return Task::done(Message::Guarded(Box::new(Message::Open))),
            Action::New => {
                self.dialogs.new_score = Some(NewScore { bars: "32".into(), key: "C".into(), time: "4/4".into(), ..Default::default() });
                return iced::widget::operation::focus(NEW_TITLE);
            }
            Action::Popover(kind) => {
                let t = self.open_popover(kind);
                self.sync();
                return t;
            }
            Action::Rehearsal => {
                let _ = ed.apply_popover(PopoverKind::Rehearsal, "");
            }
            Action::ZoomIn => self.score.zoom = (self.score.zoom * 1.25).min(8.0),
            Action::ZoomOut => self.score.zoom = (self.score.zoom / 1.25).max(0.25),
        }
        self.sync();
        Task::none()
    }

    /// Plays the selected note (just entered or clicked) on its instrument.
    pub(crate) fn audition(&mut self) {
        let ed = &self.editor;
        let (Some(id), Some(m)) = (ed.selection, ed.movement()) else { return };
        let Some(loc) = ed.locate(id) else { return };
        let lane = &m.lanes[loc.lane];
        let Some((e, head)) = corinzia_edit::find_event(&lane.voices[loc.voice].events, id) else { return };
        let Some(inst) = lane.instrument_at(e.start) else { return };
        // A drum set plays the sound mapped to the staff position.
        let keys: Vec<i32> = match head {
            Some(h) => vec![e.heads[h].pitch.midi_key()],
            None => e.heads.iter().map(|h| h.pitch.midi_key()).collect(),
        }
        .into_iter()
        .map(|k| ed.project.sounding_key(inst, k))
        .collect();
        let Some(track) = ed.project.instrument(inst).and_then(|i| i.track) else { return };
        let channel = ed.project.track(track).map(|t| t.midi_channel as i16).unwrap_or(0);
        self.sync(); // the plan knows a new track before we preview on it
        self.playback.preview(track, channel, &keys);
    }

    /// Plays a motif of the bank on the instrument it was taken from (else
    /// the first instrument's track), at its tempo.
    pub(crate) fn audition_motif(&mut self, id: corinzia_model::Id) {
        use corinzia_audio::snapshot::Tone;
        let p = &self.editor.project;
        let Some(m) = p.motifs.iter().find(|m| m.id == id) else { return };
        let track = m
            .source
            .as_ref()
            .and_then(|s| s.instrument)
            .and_then(|i| p.instrument(i))
            .and_then(|i| i.track)
            .and_then(|t| p.track(t))
            .or_else(|| p.tracks.iter().find(|t| !t.audio));
        let Some(track) = track else {
            self.editor.status = "Add a player to hear the motif".into();
            return;
        };
        let (tid, channel) = (track.id, track.midi_channel as i16 & 15);
        let tones: Vec<Tone> = m
            .notes
            .iter()
            .map(|n| {
                let velocity = corinzia_perform::velocity_for_dynamic(n.dynamic);
                Tone { on: n.start_q(), off: n.end_q() - 0.02, key: n.key().clamp(0, 127) as i16, bend: 0.0, channel, velocity, element: 0 }
            })
            .collect();
        let (bpm, length, name) = (m.bpm, m.length_q(), m.name.clone());
        if self.playback.is_playing() {
            self.playback.stop();
        }
        self.playback.play_tones(&self.editor.project, self.editor.music_revision, super::chant::MOTIF_SECTION, bpm, length, tid, &tones, 0.0);
        self.editor.status = format!("Listening: {name}");
    }

    pub(crate) fn play_stop(&mut self) {
        if self.playback.is_playing() {
            self.playback.stop();
            self.playback.release_only(&self.editor.project);
            return;
        }
        self.playback.release_only(&self.editor.project);
        if self.editor.chant.is_some() {
            self.play_chant();
            return;
        }
        // A passage selected in the score: only its staves, from its start
        // on (the preference, on by default); in a player's part, only that
        // player (another, also on by default). Either plays until stopped
        // or the music ends. Otherwise from the selection, else the caret,
        // everything.
        let ed = &self.editor;
        let (Some(m), Some((_, at))) = (ed.movement(), ed.structure_target()) else { return };
        if self.tab == Tab::Score {
            let from = match (self.prefs.play_selection_only, ed.range) {
                (true, Some(r)) => quarters(r.from),
                _ => quarters(at),
            };
            let tracks = self.soloed_tracks();
            if !tracks.is_empty() {
                let id = m.id;
                self.playback.play_only(&self.editor.project, tracks, id, from);
                return;
            }
            let id = m.id;
            self.playback.play_from(id, from);
            return;
        }
        self.playback.play_from(m.id, quarters(at));
    }

    /// The tracks soloed in the score: a passage selected over more than
    /// one bar (the preference, on by default) solos its staves' tracks
    /// totally; else, in a player's part, that player's (another, also on
    /// by default). Empty: everything plays.
    pub(crate) fn soloed_tracks(&self) -> std::collections::HashSet<corinzia_model::Id> {
        let ed = &self.editor;
        let mut tracks = std::collections::HashSet::new();
        let Some(m) = ed.movement() else { return tracks };
        let track_of = |i| ed.project.instrument(i).and_then(|i| i.track);
        if let (true, Some(r)) = (self.prefs.play_selection_only, ed.range) {
            if crosses_bar(m, r.from, r.to) {
                tracks = m
                    .lanes
                    .iter()
                    .enumerate()
                    .filter(|(li, _)| (r.lane_from..=r.lane_to).contains(li))
                    .flat_map(|(_, l)| l.changes.iter().filter(|c| c.at < r.to).map(|c| c.instrument))
                    .filter_map(track_of)
                    .collect();
            }
        }
        if tracks.is_empty() && self.prefs.play_part_only {
            if let Some(player) = self.score.part.and_then(|p| ed.project.players.iter().find(|x| x.id == p)) {
                tracks = player.instruments.iter().filter_map(|&i| track_of(i)).collect();
            }
        }
        tracks
    }

    /// While playing in the score, the solo follows the selection (lifted
    /// when it is cleared); every track sounds again once playback stops.
    pub(crate) fn watch_selection_play(&mut self) {
        if !self.playback.is_playing() {
            if self.playback.playing_only() {
                self.playback.release_only(&self.editor.project);
            }
            return;
        }
        if self.tab == Tab::Score && self.editor.chant.is_none() {
            let tracks = self.soloed_tracks();
            self.playback.follow_only(&self.editor.project, tracks);
        }
    }

    pub(crate) fn open_popover(&mut self, kind: PopoverKind) -> Task<Message> {
        let anchor = self.popover_anchor();
        self.score.popover = Some(Popover { kind, input: String::new(), error: None, target: None, anchor });
        iced::widget::operation::focus(POPOVER_INPUT)
    }

    /// Where on the canvas the popover target is: the selected element,
    /// else the passage start or the caret on its staff.
    pub(crate) fn popover_anchor(&self) -> Option<iced::Point> {
        let ed = &self.editor;
        let origins = score_view::page_origins(&self.score.pages, self.page_column());
        let at = ed.structure_target().and_then(|(lane, pos)| Some(Caret { part: self.score.staff_lanes.iter().position(|&l| l == lane)?, quarter: quarters(pos), voice: None, chord: false }));
        let desk = score_view::anchor(&self.score.pages, &origins, &self.pages_of(ed.movement), ed.selection, at)?;
        let px = self.score.zoom * score_view::BASE_PX;
        Some(iced::Point::new(desk.x * px + self.score.pan.x, desk.y * px + self.score.pan.y))
    }

    /// A double-click on the page: a title, tempo mark, text, chord symbol,
    /// dynamic or lyric opens its popover with its text to retype.
    pub(crate) fn edit_on_page(&mut self, id: u64) -> Task<Message> {
        use corinzia_score::score::ids;
        // The page texts are edited in the Layout card.
        if [ids::SUBTITLE, ids::LYRICIST, ids::ARRANGER, ids::COPYRIGHT].contains(&id) {
            return self.act(Action::Layout);
        }
        let Some((kind, text)) = self.editor.item_text(id) else { return Task::none() };
        // Lyrics carry on from the note as when typed (space: the next note).
        let target = if let Some((ev, verse)) = corinzia_score::score::ids::as_lyric(id) {
            self.editor.select(Some(ev));
            self.editor.lyric_verse = verse;
            None
        } else {
            self.editor.select(Some(id));
            Some(id)
        };
        self.sync();
        let anchor = self.popover_anchor();
        self.score.popover = Some(Popover { kind, input: text, error: None, target, anchor });
        iced::widget::operation::focus(POPOVER_INPUT)
    }

    /// Typing in the popover. Lyrics and chord symbols are entered as a
    /// stream: space (or, for lyrics, a hyphen or an extender) commits and
    /// moves on.
    pub(crate) fn popover_input(&mut self, s: String) {
        let Some(p) = self.score.popover.as_mut() else { return };
        p.error = None;
        // Lyrics and chord symbols are entered as a stream: space (or,
        // for lyrics, a hyphen or an extender) commits and moves on.
        let last = s.chars().last();
        let commits = p.target.is_none()
            && match p.kind {
                PopoverKind::Lyrics => matches!(last, Some(' ' | '-' | '_')),
                PopoverKind::ChantLyric => matches!(last, Some(' ' | '-')),
                PopoverKind::Chord => last == Some(' '),
                _ => false,
            };
        if !commits {
            p.input = s;
            return;
        }
        let word = s[..s.len() - 1].trim().to_string();
        let kind = p.kind;
        let result = match kind {
            // A syllable for the next neume; a hyphen keeps the word going.
            PopoverKind::ChantLyric => self.editor.chant_lyric_next(&if last == Some('-') { format!("{word}-") } else { word.clone() }),
            PopoverKind::Lyrics => self.editor.enter_lyric(self.editor.lyric_verse, &word, last == Some('-'), last == Some('_')).map(|_| ()),
            _ if word.is_empty() => {
                self.editor.advance_target();
                Ok(())
            }
            _ => self.editor.apply_popover(kind, &word).map(|_| self.editor.advance_target()),
        };
        let p = self.score.popover.as_mut().unwrap();
        match result {
            Ok(()) => p.input.clear(),
            Err(e) => {
                p.input = word;
                p.error = Some(e);
            }
        }
        self.sync();
        if self.playback.problem.is_none() && !self.playback.is_playing() {
            self.audition();
        }
    }

    /// Enter in the popover: applies it, closing it unless it was refused.
    pub(crate) fn popover_submit(&mut self) {
        let mut went = false;
        if let Some(p) = self.score.popover.as_mut() {
            let done = match p.target {
                Some(id) => self.editor.edit_item(id, &p.input),
                None => self.editor.apply_popover(p.kind, &p.input),
            };
            match done {
                Ok(()) => {
                    went = p.kind == PopoverKind::GoTo;
                    self.score.popover = None;
                }
                Err(e) => p.error = Some(e),
            }
        }
        if went {
            self.show_caret();
        }
    }

    /// The caret in view: the page panned to it, the arrange view scrolled
    /// to its bar, playback (when stopped) ready to start there.
    pub(crate) fn show_caret(&mut self) {
        self.reveal();
        let q = super::quarters(self.editor.caret) as f32;
        self.mix.arrange_scroll = crate::arrange::clamp_scroll(q * self.mix.arrange_ppq - 40.0, &self.mix.arrange, self.mix.arrange_ppq);
    }
}

/// Whether a passage spans more than one bar: a bar line falls inside it.
pub(crate) fn crosses_bar(m: &corinzia_model::Movement, from: corinzia_score::Frac, to: corinzia_score::Frac) -> bool {
    corinzia_edit::bar_starts(m).into_iter().any(|b| b > from && b < to)
}
