//! view(): the toolbar, tabs, overlays and status bar.

use super::*;
use iced::widget::column;

/// A borderless toolbar button, disabled unless `enabled`.
fn flat<'a>(label: &'static str, enabled: bool, m: Message) -> iced::widget::Button<'a, Message> {
    button(text(label).size(13)).padding([5, 7]).style(theme::flat(false)).on_press_maybe(enabled.then_some(m))
}

/// A card over the window, anchored at the top (its controls stay put as
/// it grows).
fn card_top<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(iced::widget::opaque(container(content).padding(20).style(theme::card))).padding([40, 16]).width(Length::Fill).align_x(iced::Alignment::Center).into()
}

/// A card in the middle of the window.
fn card_centred<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(iced::widget::opaque(container(content).padding(20).style(theme::card))).center(Length::Fill).into()
}

/// "Discard the changes to this score?"
fn confirm_card() -> Element<'static, Message> {
    let bold = iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT };
    column![
        text("Discard the changes to this score?").size(16).font(bold),
        text("They have not been saved.").size(12).style(theme::dim),
        row![
            panels::spacer(),
            button(text("Cancel").size(13)).padding([6, 14]).style(theme::tool(false)).on_press(Message::ConfirmDiscard(false)),
            button(text("Discard").size(13)).padding([6, 14]).style(theme::primary).on_press(Message::ConfirmDiscard(true)),
        ]
        .spacing(8),
    ]
    .spacing(12)
    .width(420)
    .into()
}

/// A compact button whose menu opens under it (see `dropdown`): each
/// entry a name with a line of small print beneath, the menu as wide as
/// the longest of them. With no entries the button is greyed out.
fn menu_button<'a>(label: &'static str, open: bool, toggle: fn(bool) -> Message, entries: Vec<(String, String, Message)>) -> Element<'a, Message> {
    let mut base = button(text(label).size(13)).padding([5, 9]).style(theme::flat(open && !entries.is_empty()));
    if !entries.is_empty() {
        base = base.on_press(toggle(!open));
    }
    let menu = (open && !entries.is_empty()).then(|| {
        // As wide as the longest name or line beneath, in the menu's font.
        let wide = |t: &str, size: f32| {
            use iced::advanced::text::Paragraph as _;
            <iced::Renderer as iced::advanced::text::Renderer>::Paragraph::with_text(iced::advanced::Text {
                content: t,
                bounds: iced::Size::INFINITE,
                size: iced::Pixels(size),
                line_height: iced::widget::text::LineHeight::default(),
                font: iced::Font::DEFAULT,
                align_x: iced::advanced::text::Alignment::Default,
                align_y: iced::alignment::Vertical::Top,
                shaping: iced::widget::text::Shaping::Advanced,
                wrapping: iced::widget::text::Wrapping::None,
            })
            .min_width()
        };
        let width = entries.iter().map(|(name, below, _)| wide(name, 13.0).max(wide(below, 11.0))).fold(0.0f32, f32::max);
        let items = entries.into_iter().map(|(name, below, msg)| {
            let mut label = column![text(name).size(13)].spacing(1);
            if !below.is_empty() {
                label = label.push(text(below).size(11).style(theme::dim));
            }
            button(label).width(Length::Fill).padding([6, 10]).style(theme::flat(false)).on_press(msg).into()
        });
        container(column(items).spacing(2).width(width.ceil() + 24.0)).padding(6).style(theme::card).into()
    });
    crate::dropdown::anchored(base, menu, toggle(false)).into()
}

/// The Export button and its menu of formats, opening under it.
fn export_menu<'a>(open: bool, transposed: bool) -> Element<'a, Message> {
    let what = if transposed { "as shown (transposed)" } else { "as shown (concert pitch)" };
    let entries = [
        ("PDF…", what, files::Format::Pdf),
        ("Parts (PDF)…", "each player's part, as written", files::Format::Parts),
        ("MIDI…", "the performance, track by track", files::Format::Midi),
        ("MusicXML…", "for other notation programs", files::Format::MusicXml),
        ("LilyPond…", "a .ly file to engrave with LilyPond", files::Format::LilyPond),
        ("Audio (WAV)…", "the movement as it plays, mixed", files::Format::Audio),
        ("Audio (WavPack)…", "the same, lossless, in less room", files::Format::AudioWavPack),
        ("Audio (MP3)…", "the same, lossy, the smallest: for sharing", files::Format::AudioMp3),
        ("Audio stems (WAV)…", "each track on its own, a file each", files::Format::Stems),
    ];
    let entries = entries.into_iter().map(|(name, below, f)| (name.to_string(), below.to_string(), Message::Export(f))).collect();
    menu_button("Export ▾", open, Message::ExportMenu, entries)
}

/// The status bar's movement: its title between previous and next.
pub(crate) fn movement_picker(ed: &editor::Editor, title: String) -> Element<'static, Message> {
    let n = ed.project.movements.len();
    let step = |label: &'static str, to: Option<usize>| {
        let b = iced::widget::button(text(label).size(13).center()).padding([0, 6]).height(22).style(theme::flat(false));
        match to {
            Some(i) => b.on_press(Message::Act(Action::Movement(i))),
            None => b,
        }
    };
    let label = if n > 1 { format!("{title}  ({}/{n})", ed.movement + 1) } else { title };
    row![
        step("‹", ed.movement.checked_sub(1)),
        text(label).size(12),
        step("›", (ed.movement + 1 < n).then_some(ed.movement + 1)),
    ]
    .spacing(2)
    .align_y(iced::Alignment::Center)
    .into()
}

/// The status bar's rhythmic grid: what Alt+arrows move music by and the
/// caret steps by (Alt+[ and Alt+] change it).
pub(crate) fn grid_picker(ed: &editor::Editor) -> Element<'static, Message> {
    let mut r = row![text("Grid").size(12).style(theme::dim), Space::new().width(6)].align_y(iced::Alignment::Center);
    for (i, (_, _, label)) in editor::GRIDS.iter().enumerate() {
        r = r.push(
            iced::widget::button(text(*label).size(13).center())
                .padding([0, 7])
                .height(22)
                .style(theme::segment(ed.grid == i))
                .on_press(Message::Act(Action::Grid(i))),
        );
    }
    r.into()
}

impl App {
    /// The score canvas's program: the pages, the selection, the caret, the
    /// playhead and the note-input shadow as they stand.
    pub(crate) fn score_view(&self) -> ScoreView<'_> {
        let ed = &self.editor;
        // Lanes to the staves they are engraved on (a part shows some).
        let staff_of = |lane: usize| self.score.staff_lanes.iter().position(|&l| l == lane);
        let caret = ed.input_mode.then(|| staff_of(ed.caret_lane)).flatten().map(|s| Caret { part: s, quarter: quarters(ed.caret), voice: self.prefs.voice_colours.then_some(ed.voice), chord: ed.chord_mode });
        let highlight = ed.range.and_then(|r| {
            let shown: Vec<usize> = (r.lane_from..=r.lane_to).filter_map(staff_of).collect();
            Some(Highlight { part_from: *shown.first()?, part_to: *shown.last()?, start: quarters(r.from), end: quarters(r.to) })
        });
        let active = self.pages_of(ed.movement);
        // What the cached drawing shows: redrawn (all its glyphs tessellated
        // again) only when one of these changes, not on every message.
        let fingerprint = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            // (Not the pan, nor the zoom: the cache is placed by a
            // transformation; see `ScoreCanvas`.)
            (self.score.pages_gen, self.score.view == View::Page, self.prefs.voice_colours, &self.prefs.theme, active.start, active.end).hash(&mut h);
            highlight.map(|x| (x.part_from, x.part_to, x.start.to_bits(), x.end.to_bits())).hash(&mut h);
            // The selection, in any order.
            let ids = self.score.selected.iter().fold(0u64, |a, id| a ^ id.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            (self.score.selected.len(), ids).hash(&mut h);
            h.finish()
        };
        // Zoomed well away from the scale the pages are drawn at (or
        // something on them changed): draw them again at this scale, so
        // curves and text stay crisp.
        let px = self.score.zoom * score_view::BASE_PX;
        let ratio = px / self.score.drawn_px.get().max(1e-6);
        if self.score.drawn.get() != fingerprint || !(0.75..=1.33).contains(&ratio) {
            self.score.drawn.set(fingerprint);
            self.score.drawn_px.set(px);
            self.score.cache.clear();
        }
        ScoreView {
            pages: &self.score.pages,
            vertical: self.page_column(),
            zoom: self.score.zoom,
            pan: self.score.pan,
            selected: &self.score.selected,
            voices: self.prefs.voice_colours.then_some(&self.score.voices),
            caret,
            highlight,
            playhead: self.playback.playhead().and_then(|(id, q)| {
                let mi = ed.project.movements.iter().position(|m| m.id == id)?;
                (self.score.all_movements || mi == ed.movement).then(|| (q, self.pages_of(mi)))
            }),
            active,
            slur: ed.selected_slur().or(ed.selected_hairpin().map(corinzia_score::score::ids::hairpin)),
            ghost: ed.input_mode.then(|| {
                use corinzia_edit::BaseDuration as B;
                use corinzia_layout::font::Glyph;
                let glyph = match ed.spec.base {
                    B::Whole => Glyph::NoteheadWhole,
                    B::Half => Glyph::NoteheadHalf,
                    _ => Glyph::NoteheadBlack,
                };
                // (Where a click places it: the grid, Auto or the one set.)
                let grid = ed.grid_value();
                score_view::Ghost { glyph: glyph.codepoint(), dots: ed.spec.dots, grid: quarters(grid) }
            }),
            cache: &self.score.cache,
            header: (self.score.view == View::Panorama).then_some((&self.score.header_cache, &self.score.header_drawn, self.score.pages_gen)),
            drawn_px: self.score.drawn_px.get(),
            boxes: self.text_boxes(),
            box_selected: self.score.text_box,
        }
    }

    pub(crate) fn view(&self) -> Element<'_, Message> {
        let ed = &self.editor;
        let hline = || container(Space::new()).height(1).width(Length::Fill).style(theme::hairline);
        let body: Element<'_, Message> = match self.tab {
            Tab::Score => {
                row![self.side_panel(), crate::splitter::view(true, Message::SplitPanel), iced::widget::responsive(move |size| {
                    self.desk_size.set(size);
                    self.desk()
                })].height(Length::Fill).into()
            }
            Tab::Explore => {
                let panel = container(container(self.along_panel()).max_width(1100)).padding(iced::Padding { top: 16.0, left: 20.0, right: 20.0, bottom: 0.0 }).width(Length::Fill).align_x(iced::Alignment::Center);
                let explore = column![panel, crate::motif_view::explore(ed).map(Message::Act)];
                let mut layers = stack![container(explore).width(Length::Fill).align_x(iced::Alignment::Center)];
                if let Some(d) = &self.dialogs.motif {
                    layers = layers.push(card_top(motif_card(d)));
                }
                layers.height(Length::Fill).into()
            }
            Tab::Mix => self.mix_body(),
            Tab::Room => self.room_body(),
            // (The drum kit gone from the players: the main room.)
            Tab::DrumRoom if ed.project.drum_kits().is_empty() => self.room_body(),
            Tab::DrumRoom => self.drum_room_body(),
        };
        let window = column![self.toolbar(), hline(), body, hline(), self.transport_bar(), hline(), self.status_bar()];
        // Files dragged over anywhere but the arrange view: the window
        // outlined (they would go on new tracks at the caret, or open).
        if self.drag_over.is_some_and(|p| self.drop_target(p).is_none()) {
            let outline = container(iced::widget::Space::new()).width(Length::Fill).height(Length::Fill).style(|_| container::Style {
                border: iced::Border { color: theme::palette().accent, width: 3.0, radius: 0.0.into() },
                ..container::Style::default()
            });
            return iced::widget::stack![window, outline].into();
        }
        // A dynamic or mark carried: its symbol follows the pointer.
        if let Some(c) = &self.score.carry {
            let mut layers = iced::widget::stack![window];
            if let Some(at) = c.at {
                let glyph = text(c.glyph.clone()).font(panels::MUSIC).size(30).style(|_: &Theme| text::Style { color: Some(theme::palette().accent) });
                layers = layers.push(container(glyph).padding(iced::Padding { left: at.x + 6.0, top: (at.y - 34.0).max(0.0), ..iced::Padding::ZERO }));
            }
            let catcher = iced::widget::mouse_area(Space::new().width(Length::Fill).height(Length::Fill))
                .on_move(|p| Message::Carry(CarryMsg::Move(p)))
                .on_release(Message::Carry(CarryMsg::Drop))
                .interaction(iced::mouse::Interaction::Grabbing);
            return layers.push(catcher).into();
        }
        window.into()
    }

    /// The toolbar: tabs, transport, undo, the Score tab's view switches,
    /// and the file and window buttons on the right.
    fn toolbar(&self) -> Element<'_, Message> {
        let ed = &self.editor;
        let bold = iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT };
        let rule = || container(Space::new()).width(1).height(22).style(theme::rule);
        // Two rows: the tabs, undo and the files above; the players and the
        // score's views below. (Playback is in the transport bar at the foot.)
        let has_selection = ed.selection.is_some() || ed.range.is_some() || !ed.picked.is_empty();
        let mut tabs = vec![
            ("Score", self.tab == Tab::Score, Message::Act(Action::ShowScore)),
            ("Mix", self.tab == Tab::Mix, Message::Act(Action::ShowMix)),
            ("Explore", self.tab == Tab::Explore, Message::Act(Action::ShowExplore)),
            ("Room", self.tab == Tab::Room, Message::Act(Action::ShowRoom)),
        ];
        // (Only when a drum kit is among the players.)
        if !ed.project.drum_kits().is_empty() {
            tabs.push(("Drum Room", self.tab == Tab::DrumRoom, Message::Act(Action::ShowDrumRoom)));
        }
        let top = row![
            text("Corinzia").size(15).font(bold).style(theme::accent),
            segmented(tabs),
            rule(),
            panels::tip(flat("↶", ed.can_undo(), Message::Act(Action::Undo)), self.undo_tip.as_str()),
            panels::tip(flat("↷", ed.can_redo(), Message::Act(Action::Redo)), "Redo (Ctrl+Shift+Z)"),
            panels::tip(flat("Cut", has_selection, Message::Act(Action::Cut)), "Cut the selection (Ctrl+X)"),
            panels::tip(flat("Copy", has_selection, Message::Act(Action::Copy)), "Copy the selection (Ctrl+C)"),
            panels::tip(flat("Paste", ed.has_clip(), Message::Act(Action::Paste)), "Paste at the selection or the caret (Ctrl+V)"),
            rule(),
            panels::tip(flat("New", true, Message::Act(Action::New)), "New score (Ctrl+N)"),
            panels::tip(flat("Open", true, Message::Act(Action::Open)), "Open a project or MusicXML file (Ctrl+O)"),
            panels::tip(flat("Import", true, Message::Import), "Import MusicXML (.musicxml, .xml, .mxl) or LilyPond (.ly) as a new score"),
            panels::tip(flat("Save", true, Message::Act(Action::Save)), "Save (Ctrl+S)"),
            export_menu(self.dialogs.export_menu, self.editor.transposed),
            panels::tip(self.recent_picker(), "Scores opened or saved lately"),
            panels::tip(self.demo_picker(), "Demo pieces to hear what Corinzia plays: an orchestra, a choir, a singer with piano, a string quartet, a jazz band, a Beethoven quartet, a chant"),
            panels::spacer(),
            panels::tip(flat("?", true, Message::Act(Action::Help)), "Keyboard shortcuts (F1)"),
            panels::tip(flat("⚙", true, Message::Prefs(PrefsMsg::Open)), "Preferences: theme, audio output, plugin folders (Ctrl+,)"),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        let mut bottom = row![
            panels::tip(flat("Players", true, Message::Players(PlayersMsg::Open)), "Add, remove or reorder players (the instrumentation)"),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        if self.tab == Tab::Score {
            bottom = bottom
                .push(rule())
                .push(panels::tip(
                    button(text("✎  Note input").size(13)).padding([5, 10]).style(theme::tool(ed.input_mode)).on_press(Message::Act(Action::SetInput(!ed.input_mode))),
                    "Note input (N)",
                ))
                .push(segmented(vec![("Page", self.score.view == View::Page, Message::SetView(View::Page)), ("Panorama", self.score.view == View::Panorama, Message::SetView(View::Panorama))]))
                .push(panels::tip(self.part_picker(), "Full score or one player's part (written pitch, multi-bar rests)"))
                .push(panels::tip(
                    button(text("⌗  Keypad").size(13)).padding([5, 10]).style(theme::tool(self.prefs.keypad)).on_press(Message::Act(Action::Keypad)),
                    "Floating keypad (F9): note values, marks and voices, to move anywhere over the score",
                ))
                .push(panels::tip(
                    button(text("T  Text box").size(13)).padding([5, 10]).style(theme::tool(false)).on_press(Message::Act(Action::AddTextBox)),
                    "Add a text box on the page in view: a note for the reader, shown and printed only (never played)",
                ))
                .push(panels::tip(
                    button(text("▣  Navigator").size(13)).padding([5, 10]).style(theme::tool(self.prefs.navigator)).on_press(Message::Act(Action::Navigator)),
                    "Navigator (F10): the whole score in miniature; click or drag in it to go there",
                ))
                .push(panels::tip(
                    button(text("Transposed").size(13)).padding([5, 10]).style(theme::tool(ed.transposed)).on_press(Message::Act(Action::Transposed)),
                    "Transposed score (Ctrl+T); off: concert pitch",
                ));
        }
        let row_h = (TOOLBAR_HEIGHT - 2.0) / 2.0;
        let rows = column![container(top).height(row_h).center_y(row_h), container(bottom).height(row_h).center_y(row_h)].padding([1, 12]);
        container(rows).height(TOOLBAR_HEIGHT).width(Length::Fill).style(theme::bar).into()
    }

    /// The Score tab's side panel: its pages, and the one shown.
    fn side_panel(&self) -> Element<'_, Message> {
        let tabs = container(segmented(vec![
            ("Notes", self.score.panel == Panel::Notes, Message::SetPanel(Panel::Notes)),
            ("Structure", self.score.panel == Panel::Structure, Message::SetPanel(Panel::Structure)),
            ("Motifs", self.score.panel == Panel::Motifs, Message::SetPanel(Panel::Motifs)),
        ]))
        .padding([10, 12]);
        container(column![tabs, panels::panel(&self.editor, self.score.panel, self.score.all_movements, self.prefs.voice_colours).map(Message::Act)]).width(self.side_width()).height(Length::Fill).style(theme::panel).into()
    }

    /// The score canvas, with the popover, and the cards over it.
    fn desk(&self) -> Element<'_, Message> {
        let score = crate::score_canvas::ScoreCanvas::new(self.score_view());
        let mut desk = stack![container(Element::from(score).map(Message::Canvas)).width(Length::Fill).height(Length::Fill)];
        if let Some(p) = &self.score.popover {
            desk = desk.push(self.popover_card(p));
        }
        if let Some(m) = self.score.menu {
            desk = desk.push(self.time_menu(m));
        }
        if self.prefs.keypad {
            desk = desk.push(self.keypad_card());
            // While dragged: the whole score area follows the pointer.
            if self.score.keypad.grab.is_some() {
                desk = desk.push(
                    iced::widget::mouse_area(iced::widget::Space::new().width(Length::Fill).height(Length::Fill))
                        .on_move(|p| Message::Keypad(KeypadMsg::Drag(p)))
                        .on_release(Message::Keypad(KeypadMsg::Release))
                        .interaction(iced::mouse::Interaction::Grabbing),
                );
            }
        }
        if let Some((id, typed)) = &self.score.text_edit {
            desk = desk.push(self.text_box_card(*id, typed));
        }
        if self.prefs.navigator && !self.score.pages.is_empty() {
            desk = desk.push(self.navigator_card());
            if self.score.nav.grab.is_some() {
                desk = desk.push(
                    iced::widget::mouse_area(iced::widget::Space::new().width(Length::Fill).height(Length::Fill))
                        .on_move(|p| Message::Navigator(NavMsg::Drag(p)))
                        .on_release(Message::Navigator(NavMsg::Release))
                        .interaction(iced::mouse::Interaction::Grabbing),
                );
            }
        }
        if let Some(n) = &self.dialogs.new_score {
            desk = desk.push(container(iced::widget::opaque(container(new_score_card(n)).padding(20).style(theme::card))).center(Length::Fill));
        }
        // These are anchored at the top, so their controls stay put as they grow.
        if let Some(d) = &self.dialogs.motif {
            desk = desk.push(card_top(motif_card(d)));
        }
        if let Some(d) = &self.dialogs.prefs {
            desk = desk.push(card_top(prefs_card(d)));
        }
        if let Some(d) = &self.dialogs.layout {
            desk = desk.push(card_top(layout_card(d)));
        }
        if let Some(d) = &self.dialogs.players {
            desk = desk.push(card_top(players_card(d)));
        }
        if self.dialogs.help {
            desk = desk.push(container(iced::widget::opaque(help_card())).center(Length::Fill));
        }
        if let Some(b) = &self.dialogs.browser {
            desk = desk.push(card_centred(b.view().map(Message::Browser)));
        }
        if self.dialogs.confirm.is_some() {
            desk = desk.push(card_centred(confirm_card()));
        }
        desk.into()
    }

    /// The floating keypad, as a small window: a title bar to drag it by
    /// (anywhere on it) with a close box, its pages, and its keys.
    fn keypad_card(&self) -> Element<'_, Message> {
        let k = self.score.keypad;
        // Half transparent while the pointer is elsewhere (whole while dragged).
        let alpha = if k.hovered || k.grab.is_some() { 1.0 } else { 0.5 };
        let fade = move |c: iced::Color| iced::Color { a: c.a * alpha, ..c };
        let fade_button = move |st: button::Style| button::Style {
            background: st.background.map(|b| match b {
                iced::Background::Color(c) => iced::Background::Color(fade(c)),
                other => other,
            }),
            text_color: fade(st.text_color),
            border: iced::Border { color: fade(st.border.color), ..st.border },
            ..st
        };
        let mut tabs = row![].spacing(3);
        for (i, (label, hint)) in panels::KEYPAD_PAGES.iter().enumerate() {
            let active = k.page == i as u8;
            let b = button(container(text(*label).size(12)).center_x(Length::Fill)).width(Length::Fill).padding([2, 0]).style(move |t, s| fade_button(theme::tool(active)(t, s))).on_press(Message::Keypad(KeypadMsg::Page(i as u8)));
            tabs = tabs.push(panels::tip(b, hint));
        }
        let keys = panels::keypad(&self.editor, k.page, self.prefs.voice_colours, alpha).map(Message::Act);
        let body = column![tabs, keys].spacing(6).into();
        let frame = FloatWindow {
            title: "Keypad",
            close_hint: "Close the keypad (F9)",
            alpha,
            grabbing: k.grab.is_some(),
            width: KEYPAD_WIDTH,
            on_close: Message::Keypad(KeypadMsg::Close),
            on_grab: Message::Keypad(KeypadMsg::Grab),
            on_hover: |on| Message::Keypad(KeypadMsg::Hover(on)),
        };
        frame.view(body, self.keypad_at())
    }

    /// The card that types into a text box: its text (lines wrap on the
    /// page at the box's width; Enter: done), its size, Delete and Done.
    fn text_box_card<'a>(&'a self, id: u64, typed: &'a str) -> Element<'a, Message> {
        let size = self.editor.annotation(id).map_or(2.2, |a| a.size);
        let field = text_input("Type the text (it wraps at the box's width)", typed).id(TEXT_BOX_INPUT).on_input(|v| Message::TextBox(TextBoxMsg::Edit(v))).on_submit(Message::TextBox(TextBoxMsg::Done)).padding(8).size(14);
        let small = |label: &'static str, msg: TextBoxMsg| button(text(label).size(13)).padding([4, 10]).style(theme::flat(false)).on_press(Message::TextBox(msg));
        let controls = row![
            text("Size").size(12).style(theme::dim),
            panels::tip(small("A−", TextBoxMsg::Size(-0.2)), "Smaller letters"),
            text(format!("{size:.1}")).size(12),
            panels::tip(small("A+", TextBoxMsg::Size(0.2)), "Larger letters"),
            panels::spacer(),
            panels::tip(small("Delete", TextBoxMsg::Delete), "Remove the text box"),
            button(text("Done").size(13)).padding([4, 12]).style(theme::primary).on_press(Message::TextBox(TextBoxMsg::Done)),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        let hint = text("Shown and printed only; drag it on the page to move it, its right edge to widen it").size(11).style(theme::dim);
        let card = iced::widget::opaque(container(column![text("Text box").size(13), field, controls, hint].spacing(8).width(380)).padding(12).style(theme::card));
        container(card).padding(iced::Padding { top: 16.0, ..iced::Padding::ZERO }).width(Length::Fill).align_x(iced::Alignment::Center).into()
    }

    /// The Room tab: the room's settings beside its floor plan.
    fn room_body(&self) -> Element<'_, Message> {
        use corinzia_model::Room;
        let ed = &self.editor;
        let kinds = Room::KINDS.iter().enumerate().fold(column![].spacing(4), |c, (k, kind)| {
            let on = ed.project.room.as_ref().is_some_and(|r| (r.width, r.depth, r.reverb_time) == (kind.1, kind.2, kind.4));
            c.push(button(text(kind.0).size(13)).width(Length::Fill).padding([5, 10]).style(theme::tool(on)).on_press(Message::Room(RoomMsg::Kind(k))))
        });
        let heading = |s: &'static str| text(s).size(11).style(theme::dim);
        // (Every project is a recording session: it always has its room.)
        let Some(room) = &ed.project.room else { return Space::new().into() };
        let slider = |label: &'static str, range: std::ops::RangeInclusive<f64>, v: f64, unit: &'static str, step: f64, msg: fn(f64) -> RoomMsg| {
            column![
                row![text(label).size(12), panels::spacer(), text(format!("{v:.1} {unit}")).size(12).style(theme::dim)],
                iced::widget::slider(range, v, move |x| Message::Room(msg(x))).step(step).on_release(Message::Room(RoomMsg::Released)),
            ]
            .spacing(2)
        };
        // Sets to add (each mic on a channel of its own), then each one's
        // pattern, aim and height.
        let mic_sets = corinzia_model::MicSet::ALL.chunks(2).fold(column![].spacing(4), |c, pair| {
            c.push(pair.iter().fold(row![].spacing(4), |r, set| r.push(button(text(set.name()).size(12)).width(Length::Fill).padding([4, 8]).style(theme::flat(false)).on_press(Message::Room(RoomMsg::AddMics(*set))))))
        });
        let mic_list = room.extra.iter().enumerate().fold(column![].spacing(10), |c, (k, m)| {
            let line = |label: String, range: std::ops::RangeInclusive<f64>, v: f64, step: f64, msg: fn(usize, f64) -> RoomMsg| {
                column![
                    row![text(label).size(11), panels::spacer()],
                    iced::widget::slider(range, v, move |x| Message::Room(msg(k, x))).step(step).on_release(Message::Room(RoomMsg::Released)),
                ]
                .spacing(1)
            };
            c.push(
                column![
                    row![text(m.name.clone()).size(12), panels::spacer(), button(text("Remove").size(11)).padding([2, 6]).style(theme::flat(false)).on_press(Message::Room(RoomMsg::RemoveMic(k)))],
                    line(format!("Pattern: {}", corinzia_model::Mic::pattern_name(m.pattern)), 0.0..=1.0, m.pattern, 0.05, RoomMsg::MicPattern),
                    line(format!("Aim: {:.0}°", m.aim.to_degrees()), -180.0..=180.0, m.aim.to_degrees(), 1.0, RoomMsg::MicAim),
                    line(format!("Height: {:.1} m", m.height), 0.5..=12.0, m.height, 0.1, RoomMsg::MicHeight),
                ]
                .spacing(3),
            )
        });
        let crit = corinzia_audio::room::critical_distance(room);
        let absorb = 1.0 - corinzia_audio::room::reflection(room).powi(2);
        let panel = column![
            text("Recording session").size(16),
            heading("KIND"),
            kinds,
            heading("SIZE"),
            slider("Width", 4.0..=80.0, room.width, "m", 0.5, RoomMsg::Width),
            slider("Depth", 4.0..=80.0, room.depth, "m", 0.5, RoomMsg::Depth),
            slider("Height", 2.5..=30.0, room.height, "m", 0.5, RoomMsg::Height),
            heading("SOUND"),
            slider("Reverberation time (−60 dB)", 0.2..=8.0, room.reverb_time, "s", 0.1, RoomMsg::Reverb),
            slider("Brightness of the walls", 0.0..=1.0, room.brightness, "", 0.05, RoomMsg::Bright),
            heading("THREE-MIC TREE"),
            slider("Left to right microphone", 0.5..=6.0, room.tree_width, "m", 0.1, RoomMsg::TreeWidth),
            heading("MORE MICROPHONES"),
            mic_sets,
            mic_list,
            text(format!("Walls absorb {:.0}% (Sabine). Direct sound and reverberation are equal {crit:.1} m from a player (the critical distance).", absorb * 100.0)).size(11).style(theme::dim),
            text("Drag a player or the tree on the plan (the players are seated as an orchestra is, until moved). In the mixer, Tree L, C and R are the tree's microphones; each instrument's own channel is its direct microphone. Sound takes 2.9 ms a metre.").size(11).style(theme::dim),
            button(text("Seat everyone again").size(12)).padding([4, 10]).style(theme::flat(false)).on_press(Message::Room(RoomMsg::ResetSeats)),
        ]
        .spacing(8)
        .width(300);
        let plan = crate::room_view::Plan { room, players: crate::room_view::players(&ed.project, room) };
        let plan = Element::from(iced::widget::canvas(plan).width(Length::Fill).height(Length::Fill)).map(|e| Message::Room(RoomMsg::Plan(e)));
        let side = container(iced::widget::scrollable(container(panel).padding(16))).height(Length::Fill).style(theme::panel);
        row![side, plan].height(Length::Fill).into()
    }

    /// The Drum Room tab: the room the drum kits are recorded in (made on
    /// the first choice of a kind), its microphones, and its floor plan.
    fn drum_room_body(&self) -> Element<'_, Message> {
        use corinzia_model::DrumRoom;
        let ed = &self.editor;
        let room = ed.project.drum_room.as_ref();
        let heading = |s: &'static str| text(s).size(11).style(theme::dim);
        let kinds = DrumRoom::KINDS.iter().enumerate().fold(column![].spacing(4), |c, (k, kind)| {
            let on = room.and_then(|r| r.kind()) == Some(k);
            c.push(button(text(kind.0).size(13)).width(Length::Fill).padding([5, 10]).style(theme::tool(on)).on_press(Message::DrumRoom(DrumMsg::Kind(k))))
        });
        let kits: Vec<String> = ed.project.drum_kits().iter().filter_map(|t| ed.project.track(*t)).map(|t| t.name.clone()).collect();
        let Some(room) = room else {
            let panel = column![
                text("Drum room").size(16),
                text(format!("Record {} in a room of its own, with drum microphones: kick, snare, hi-hat, toms, overheads and a room pair, each on a channel of its own. Choose a room to start.", kits.join(", "))).size(12).style(theme::dim),
                heading("KIND"),
                kinds,
            ]
            .spacing(8)
            .width(320);
            return container(container(panel).padding(16)).height(Length::Fill).style(theme::panel).into();
        };
        let slider = |label: &'static str, range: std::ops::RangeInclusive<f64>, v: f64, unit: &'static str, step: f64, msg: fn(f64) -> DrumMsg| {
            column![
                row![text(label).size(12), panels::spacer(), text(format!("{v:.1} {unit}")).size(12).style(theme::dim)],
                iced::widget::slider(range, v, move |x| Message::DrumRoom(msg(x))).step(step).on_release(Message::DrumRoom(DrumMsg::Released)),
            ]
            .spacing(2)
        };
        let mic_list = room.mics.iter().enumerate().fold(column![].spacing(10), |c, (k, m)| {
            let line = |label: String, range: std::ops::RangeInclusive<f64>, v: f64, step: f64, msg: fn(usize, f64) -> DrumMsg| {
                column![row![text(label).size(11), panels::spacer()], iced::widget::slider(range, v, move |x| Message::DrumRoom(msg(k, x))).step(step).on_release(Message::DrumRoom(DrumMsg::Released)),].spacing(1)
            };
            c.push(
                column![
                    row![text(m.name.clone()).size(12), panels::spacer(), button(text("Remove").size(11)).padding([2, 6]).style(theme::flat(false)).on_press(Message::DrumRoom(DrumMsg::RemoveMic(k)))],
                    line(format!("Pattern: {}", corinzia_model::Mic::pattern_name(m.pattern)), 0.0..=1.0, m.pattern, 0.05, DrumMsg::MicPattern),
                    line(format!("Aim: {:.0}°", m.aim.to_degrees()), -180.0..=180.0, m.aim.to_degrees(), 1.0, DrumMsg::MicAim),
                    line(format!("Height: {:.2} m", m.height), 0.1..=room.height.max(0.5), m.height, 0.05, DrumMsg::MicHeight),
                ]
                .spacing(3),
            )
        });
        let as_room = corinzia_audio::room::drum_space_room(room);
        let crit = corinzia_audio::room::critical_distance(&as_room);
        let absorb = 1.0 - corinzia_audio::room::reflection(&as_room).powi(2);
        let panel = column![
            row![text("Drum room").size(16), panels::spacer(), button(text(if room.on { "Heard" } else { "Off" }).size(12)).padding([3, 10]).style(theme::tool(room.on)).on_press(Message::DrumRoom(DrumMsg::On(!room.on)))].align_y(iced::Alignment::Center),
            text(format!("Recorded here: {}", kits.join(", "))).size(11).style(theme::dim),
            heading("KIND"),
            kinds,
            heading("SIZE"),
            slider("Width", 2.5..=30.0, room.width, "m", 0.25, DrumMsg::Width),
            slider("Depth", 2.5..=30.0, room.depth, "m", 0.25, DrumMsg::Depth),
            slider("Height", 2.2..=12.0, room.height, "m", 0.1, DrumMsg::Height),
            heading("SOUND"),
            slider("Reverberation time (−60 dB)", 0.1..=4.0, room.reverb_time, "s", 0.05, DrumMsg::Reverb),
            slider("Brightness of the walls", 0.0..=1.0, room.brightness, "", 0.05, DrumMsg::Bright),
            heading("MICROPHONES"),
            mic_list,
            text(format!("Walls absorb {:.0}% (Sabine). Direct sound and reverberation are equal {crit:.1} m from the kit.", absorb * 100.0)).size(11).style(theme::dim),
            text("Drag the kit (its microphones move with it) or a microphone on the plan. Each microphone is a channel in the mixer: the close ones dry, the room pair wet. The kit is heard here instead of in the main room.").size(11).style(theme::dim),
        ]
        .spacing(8)
        .width(300);
        let plan = crate::drum_view::Plan { room };
        let plan = Element::from(iced::widget::canvas(plan).width(Length::Fill).height(Length::Fill)).map(|e| Message::DrumRoom(DrumMsg::Plan(e)));
        let side = container(iced::widget::scrollable(container(panel).padding(16))).height(Length::Fill).style(theme::panel);
        row![side, plan].height(Length::Fill).into()
    }

    /// The navigator: the whole score in miniature, the part on screen
    /// outlined; a press or drag in it shows that part.
    fn navigator_card(&self) -> Element<'_, Message> {
        let n = self.score.nav;
        let alpha = if n.hovered || n.grab.is_some() { 1.0 } else { 0.5 };
        let vertical = self.page_column();
        let origins = crate::score_view::page_origins(&self.score.pages, vertical);
        // The miniature is drawn again only when the engraving changes.
        let key = self.score.pages_gen.wrapping_mul(2) + vertical as u64;
        if self.score.nav_drawn.replace(key) != key {
            self.score.nav_cache.clear();
        }
        let v = self.viewport();
        let scale = self.score.zoom * crate::score_view::BASE_PX;
        let seen = iced::Rectangle::new(iced::Point::new(-self.score.pan.x / scale, -self.score.pan.y / scale), iced::Size::new(v.width / scale, v.height / scale));
        let h = crate::navigator::height(&self.score.pages);
        let map = crate::navigator::Map { pages: &self.score.pages, origins, seen, cache: &self.score.nav_cache, alpha };
        let body = Element::from(iced::widget::canvas(map).width(crate::navigator::WIDTH).height(h)).map(|p| Message::Navigator(NavMsg::Jump(p)));
        let frame = FloatWindow {
            title: "Navigator",
            close_hint: "Close the navigator (F10)",
            alpha,
            grabbing: n.grab.is_some(),
            width: crate::navigator::WIDTH + 2.0 * KEYPAD_PAD + 2.0,
            on_close: Message::Navigator(NavMsg::Close),
            on_grab: Message::Navigator(NavMsg::Grab),
            on_hover: |on| Message::Navigator(NavMsg::Hover(on)),
        };
        frame.view(body, self.navigator_at())
    }

    /// A time signature's right-click menu, by the click.
    fn time_menu(&self, m: TimeMenu) -> Element<'_, Message> {
        let item = |label: &'static str, hint: &'static str, msg: MenuMsg| {
            button(column![text(label).size(13), text(hint).size(11).style(theme::dim)].spacing(1)).width(Length::Fill).padding([6, 10]).style(theme::flat(false)).on_press(Message::Menu(msg))
        };
        let (change, hide) = match (m.what, m.hidden) {
            (Marked::Time(_), true) => (item("Change time signature…", "type another", MenuMsg::Change), item("Show time signature", "engraved again, with its room", MenuMsg::Hide(false))),
            (Marked::Time(_), false) => (item("Change time signature…", "type another", MenuMsg::Change), item("Hide time signature", "still counts the bars; not engraved, no room taken", MenuMsg::Hide(true))),
            (Marked::Tempo(_), true) => (item("Change tempo…", "retype its words or speed", MenuMsg::Change), item("Show tempo mark", "engraved again", MenuMsg::Hide(false))),
            (Marked::Tempo(_), false) => (item("Change tempo…", "retype its words or speed", MenuMsg::Change), item("Hide tempo mark", "still played; not engraved", MenuMsg::Hide(true))),
        };
        let card = iced::widget::opaque(container(column![change, hide].spacing(2).width(280)).padding(6).style(theme::card));
        let (w, h) = (292.0, 110.0);
        let x = (m.screen.x + 4.0).clamp(8.0, (self.window.width - w - 8.0).max(8.0));
        let y = (m.screen.y + 4.0).min((self.window.height - h - 60.0).max(8.0));
        container(card).padding(iced::Padding { top: y.max(8.0), left: x, right: 0.0, bottom: 0.0 }).width(Length::Fill).height(Length::Fill).into()
    }

    /// The popover: what it types, by what it is about (just below it, or
    /// above it near the bottom, kept inside the window).
    fn popover_card<'a>(&'a self, p: &'a Popover) -> Element<'a, Message> {
        let ed = &self.editor;
        let mut card = column![
            row![
                text(match p.kind {
                    PopoverKind::Lyrics => format!("Lyrics · verse {} · {}", ed.lyric_verse, ed.popover_position()),
                    _ => format!("{} · {}", p.kind.title(), ed.popover_position()),
                })
                .size(13)
                .style(theme::dim),
                panels::spacer(),
                button(text("✕").size(12)).padding([1, 6]).style(theme::flat(false)).on_press(Message::Popover(PopoverMsg::Close))
            ]
            .align_y(iced::Alignment::Center),
            text_input(p.kind.placeholder(), &p.input).id(POPOVER_INPUT).on_input(|v| Message::Popover(PopoverMsg::Input(v))).on_submit(Message::Popover(PopoverMsg::Submit)).padding(6).size(15),
        ]
        .spacing(6)
        .width(320);
        if let Some(e) = &p.error {
            card = card.push(text(e).size(12).style(theme::danger));
        }
        let card = iced::widget::opaque(container(card).padding(12).style(theme::card));
        match p.anchor {
            Some(a) => {
                let (w, h) = (344.0, 130.0);
                let room = self.window.height - TOOLBAR_HEIGHT - 60.0;
                let x = (a.x - 40.0).clamp(8.0, (self.window.width - w - 8.0).max(8.0));
                let y = if a.y + 14.0 + h < room { a.y + 14.0 } else { (a.y - h - 40.0).max(8.0) };
                container(card).padding(iced::Padding { top: y.max(8.0), left: x, right: 0.0, bottom: 0.0 }).width(Length::Fill).height(Length::Fill).into()
            }
            None => container(card).padding(16).width(Length::Fill).align_x(iced::Alignment::Center).into(),
        }
    }

    /// The status bar: messages on the left; the grid, any audio problem,
    /// the movement, the pages and the zoom on the right.
    /// The transport bar over the status bar: play, cycle, click, phrasing
    /// and where playback is.
    fn transport_bar(&self) -> Element<'_, Message> {
        let ed = &self.editor;
        let rule = || container(Space::new()).width(1).height(22).style(theme::rule);
        let bar = row![
            panels::tip(
                button(text(if self.playback.is_playing() { "■  Stop" } else { "▶  Play" }).size(13)).padding([5, 14]).style(theme::primary).on_press(Message::Act(Action::PlayStop)),
                "Play from the selection (Space)",
            ),
            panels::tip(
                button(text("⟲").size(14)).padding([4, 8]).style(theme::tool(self.playback.cycling)).on_press(Message::Act(Action::Cycle)),
                "Cycle: the selected passage, or the cycle on or off (Alt+L; Shift+drag along the arrange view's ruler to set it)",
            ),
            panels::tip(
                button(text("Click").size(13)).padding([5, 10]).style(theme::tool(self.prefs.metronome)).on_press(Message::Act(Action::Metronome)),
                "Metronome: a click on every beat while playing (Alt+M); the count-in is in the preferences",
            ),
            panels::tip(
                button(text("Phrasing").size(13)).padding([5, 10]).style(theme::tool(ed.project.phrasing)).on_press(Message::Act(Action::Phrasing(!ed.project.phrasing))),
                "Phrasing: play with phrase arches, a final ritardando, accents and players' timing, as players do (off: as written)",
            ),
            rule(),
            panels::tip(self.transport_readout(), "Where playback is (or starts, at the caret): bar and beat, minutes and seconds into the movement, the tempo"),
        ]
        .spacing(6)
        .align_y(iced::Alignment::Center);
        container(bar.padding([0, 12])).height(TRANSPORT_HEIGHT).center_y(TRANSPORT_HEIGHT).center_x(Length::Fill).style(theme::bar).into()
    }

    fn status_bar(&self) -> Element<'_, Message> {
        let ed = &self.editor;
        let title = ed.movement().map(|m| m.title.clone()).unwrap_or_default();
        let left = if !ed.status.is_empty() { ed.status.clone() } else { ed.selection_label() };
        let middle = if ed.input_mode { ed.caret_label() } else if ed.status.is_empty() { String::new() } else { ed.selection_label() };
        let pages = self.score.pages.len();
        container(
            row![
                // The messages give way (clipped) to the controls on the right.
                container(row![
                    text(left).size(12).wrapping(text::Wrapping::None).style(|_: &Theme| text::Style { color: Some(theme::palette().text) }),
                    Space::new().width(24),
                    text(middle).size(12).wrapping(text::Wrapping::None),
                ])
                .width(Length::Fill)
                .clip(true),
                Space::new().width(12),
                grid_picker(ed),
                Space::new().width(16),
                text(self.playback.problem.clone().unwrap_or_default()).size(12).style(theme::danger),
                Space::new().width(16),
                movement_picker(ed, title),
                Space::new().width(16),
                panels::tip(text(format!("{pages} page{} · {:.0} ms", if pages == 1 { "" } else { "s" }, self.score.engrave_ms)).size(12).style(theme::dim), "Pages, and how long engraving took"),
                Space::new().width(12),
                panels::tip(flat("−", true, Message::ZoomBy(1.0 / 1.25)), "Zoom out (Ctrl+−)"),
                text(format!("{:.0}%", self.score.zoom * 100.0)).size(12).style(theme::dim).width(38).align_x(iced::Alignment::Center),
                panels::tip(flat("+", true, Message::ZoomBy(1.25)), "Zoom in (Ctrl+=)"),
            ]
            .align_y(iced::Alignment::Center)
            .padding([0, 12]),
        )
        .height(26)
        .center_y(26)
        .width(Length::Fill)
        .style(theme::status)
        .into()
    }

    /// The Mix tab: the arrange view (or the piano roll) over the mixer
    /// (Ctrl+M hides the mixer: the arrange view takes it all).
    fn mix_body(&self) -> Element<'_, Message> {
        let ed = &self.editor;
        let playhead = self.playback.playhead().filter(|(m, _)| Some(*m) == ed.movement().map(|m| m.id)).map(|(_, q)| q);
        let top = match &self.mix.roll {
            Some(r) => self.piano_roll(r, playhead),
            None => self.arrange_view(playhead),
        };
        if self.mix.mixer_hidden {
            return top;
        }
        let layout = self.prefs.layout;
        column![
            top,
            crate::splitter::view(false, Message::SplitMixer),
            container(mix::view(&ed.project, &self.playback, self.mix.strip, self.mix.fx, mix::Presets { names: &self.mix.preset_names, name: &self.mix.preset_name }, &self.mix.auto_shown, self.mix.selected_clip, layout, self.mix.follow, ed.movement()).map(Message::Mix)).height(layout.mixer_height).width(Length::Fill).style(theme::panel),
        ]
        .height(Length::Fill)
        .into()
    }

    /// The arrange view: lanes, clips, curves, the cycle and the playhead.
    fn arrange_view(&self, playhead: Option<f64>) -> Element<'_, Message> {
        let ed = &self.editor;
        // Files dragged over: where they would land.
        let drop_at = self.drag_over.and_then(|p| self.drop_target(p)).map(|(t, q)| (t.and_then(|t| self.mix.arrange.lanes.iter().position(|l| l.track == t)), q));
        // The headers' mute and solo buttons, per lane.
        // What the cached drawing (lanes, clips, curves) shows: redrawn only
        // when one of these changes. (The playhead, cursor, cycle, meters and
        // buttons are drawn over it afresh.)
        let fingerprint = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            let m = &self.mix;
            (m.arrange_hash, m.arrange_ppq.to_bits(), m.arrange_scroll_y.to_bits(), self.prefs.layout.header_width.to_bits(), self.prefs.layout.lane_height.to_bits(), &self.prefs.theme, m.strip).hash(&mut h);
            let ids = self.score.selected.iter().fold(0u64, |a, id| a ^ id.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            (self.score.selected.len(), ids).hash(&mut h);
            h.finish()
        };
        // Scrolling sideways only moves the lanes' drawing, made a view's
        // width wider each side; it is made again past that.
        let margin = self.window.width.max(400.0);
        let changed = self.mix.arrange_drawn.replace(fingerprint) != fingerprint;
        if changed {
            self.mix.arrange_cache.clear();
        }
        if changed || (self.mix.arrange_scroll - self.mix.arrange_anchor.get()).abs() > margin * 0.9 {
            self.mix.arrange_anchor.set(self.mix.arrange_scroll);
            self.mix.arrange_body.clear();
        }
        let mute_solo: Vec<(bool, bool)> = self.mix.arrange.lanes.iter().map(|l| ed.project.track(l.track).map_or((false, false), |t| (t.mute, t.solo))).collect();
        Element::from(crate::score_canvas::ArrangeCanvas::new(arrange::ArrangeView {
                content: &self.mix.arrange,
                pixels_per_quarter: self.mix.arrange_ppq,
                scroll_x: self.mix.arrange_scroll,
                scroll_y: self.mix.arrange_scroll_y,
                header: self.prefs.layout.header_width,
                lane_height: self.prefs.layout.lane_height,
                selected: &self.score.selected,
                playhead,
                cursor: Some(quarters(ed.caret)),
                cache: &self.mix.arrange_cache,
                body: &self.mix.arrange_body,
                anchor: self.mix.arrange_anchor.get(),
                margin,
                curves: &self.mix.arrange_curves,
                clips: &self.mix.arrange_clips,
                selected_clip: self.mix.selected_clip.map(|s| s.1),
                cycle: self.playback.cycle.filter(|c| Some(c.0) == ed.movement().map(|m| m.id)).map(|c| (c.1, c.2, self.playback.cycling)),
                mute_solo,
                drop_at,
                selected_track: self.mix.strip,
                levels: self.mix.arrange.lanes.iter().map(|l| self.playback.level(l.track)).collect(),
            }))
        .map(Message::Arrange)
    }

    /// The piano roll open in the Mix tab, under its header.
    fn piano_roll<'a>(&'a self, r: &'a RollState, playhead: Option<f64>) -> Element<'a, Message> {
        let bold = iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT };
        let tweaks = self.editor.movement().map(|m| m.tweaks.as_slice()).unwrap_or(&[]);
        let view = canvas(roll::RollView { roll: &r.content, tweaks, selected: &r.selected, ppq: r.ppq, scroll_x: r.scroll_x, top_key: r.top_key, playhead, cursor: Some(quarters(self.editor.caret)) }).width(Length::Fill).height(Length::Fill);
        let what = if r.selected.is_empty() { "all notes".to_string() } else { format!("{} selected", r.selected.len()) };
        column![
            row![
                text(format!("Piano roll · {}", r.content.name)).size(13).font(bold),
                text("drag a note: earlier or later (Shift: by sixteenths) · its right edge: longer or shorter · the lane below: velocity · pitch and rhythm stay the score's").size(11).style(theme::dim),
                panels::spacer(),
                panels::tip(button(text(format!("Reset {what}")).size(12)).padding([3, 8]).style(theme::tool(false)).on_press(Message::Roll(RollMsg::Reset)), "Play as written again (R)"),
                panels::tip(button(text("✕").size(12)).padding([3, 8]).style(theme::flat(false)).on_press(Message::Roll(RollMsg::Close)), "Back to the arrange view (Escape)"),
            ]
            .spacing(10)
            .padding([4, 10])
            .align_y(iced::Alignment::Center),
            Element::from(view).map(|v| Message::Roll(RollMsg::Event(v))),
        ]
        .height(Length::Fill)
        .into()
    }

    /// Bar and beat, time into the movement, tempo: the playhead's while
    /// playing, else the caret's.
    pub(crate) fn transport_readout(&self) -> Element<'_, Message> {
        let ed = &self.editor;
        let at = ed.movement().map(|m| (m.id, super::quarters(ed.caret)));
        let label = match self.playback.clock(at) {
            Some((mid, q, secs, bpm)) => {
                let m = ed.project.movements.iter().find(|m| m.id == mid);
                let (bar, beat) = m.map_or((0, 0), |m| {
                    let pos = Frac::new((q * 16.0).round() as i64, 64);
                    let (bar, offset) = corinzia_edit::bar_number(m, pos);
                    let den = m.meter.iter().rfind(|x| x.at <= pos).map(|x| x.den).unwrap_or(4);
                    (bar, (offset.num * den / offset.den.max(1)) as usize + 1)
                });
                let s = secs.max(0.0);
                format!("{bar:>3}.{beat:<2}  {}:{:04.1}  ♩={bpm:.0}", (s / 60.0) as u64, s % 60.0)
            }
            None => "  –.–   –:––.–".into(),
        };
        text(label).size(13).font(iced::Font::MONOSPACE).style(if self.playback.is_playing() { theme::accent } else { theme::dim }).into()
    }

    /// The demo pieces: a compact button, its menu under it as wide as
    /// the pieces' names, each with its style beneath.
    pub(crate) fn demo_picker(&self) -> Element<'_, Message> {
        let entries = crate::demo::DEMOS
            .iter()
            .enumerate()
            .map(|(n, d)| {
                let (name, style) = d.split_once(" · ").unwrap_or((d, ""));
                (name.to_string(), style.to_string(), Message::OpenDemo(n))
            })
            .collect();
        menu_button("Demos ▾", self.dialogs.demo_menu, Message::DemoMenu, entries)
    }

    /// The recent scores, the latest first: a compact button, its menu
    /// under it as wide as the names, each with its folder beneath.
    pub(crate) fn recent_picker(&self) -> Element<'_, Message> {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        let entries = self
            .prefs
            .recent
            .iter()
            .map(|r| {
                let p = std::path::PathBuf::from(r);
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| r.clone());
                // The folder, with the home folder as ~.
                let dir = p.parent().map(|d| match home.as_ref().and_then(|h| d.strip_prefix(h).ok()) {
                    Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
                    Some(rest) => format!("~/{}", rest.display()),
                    None => d.display().to_string(),
                });
                (name, dir.unwrap_or_default(), Message::OpenRecent(p))
            })
            .collect();
        menu_button("Recent ▾", self.dialogs.recent_menu, Message::RecentMenu, entries)
    }

    /// Full score, or a player's part.
    /// The part menu's entries: the full score, then each player's part,
    /// named by its first instrument as the part is; players of the same
    /// name numbered ("Soprano (1)", "Soprano (2)"), so each can be chosen
    /// (the choice is found again by its name).
    pub(crate) fn part_entries(&self) -> Vec<(String, Option<corinzia_model::Id>)> {
        let ed = &self.editor;
        let plain: Vec<String> = ed.project.players.iter().map(|pl| pl.instruments.first().and_then(|i| ed.project.instrument(*i)).map(|i| i.name.clone()).unwrap_or_else(|| pl.name.clone())).collect();
        let mut out = vec![("Full score".to_string(), None)];
        for (k, pl) in ed.project.players.iter().enumerate() {
            let same = plain.iter().filter(|n| **n == plain[k]).count();
            let nth = plain[..=k].iter().filter(|n| **n == plain[k]).count();
            out.push((if same > 1 { format!("{} ({nth})", plain[k]) } else { plain[k].clone() }, Some(pl.id)));
        }
        out
    }

    pub(crate) fn part_picker(&self) -> Element<'_, Message> {
        let (names, ids): (Vec<String>, Vec<Option<corinzia_model::Id>>) = self.part_entries().into_iter().unzip();
        let current = ids.iter().position(|&i| i == self.score.part).map(|k| names[k].clone());
        iced::widget::pick_list(names.clone(), current, move |chosen: String| {
            let k = names.iter().position(|n| *n == chosen).unwrap_or(0);
            Message::SetPart(ids[k])
        })
        .text_size(13)
        .padding([5, 9])
        .width(150)
        .into()
    }
}

/// A small window floating over the score (the keypad, the navigator): a
/// title bar to drag it by, anywhere on it, with a close box; half
/// transparent while the pointer is away (`alpha`).
struct FloatWindow {
    title: &'static str,
    close_hint: &'static str,
    alpha: f32,
    grabbing: bool,
    width: f32,
    on_close: Message,
    on_grab: Message,
    on_hover: fn(bool) -> Message,
}

impl FloatWindow {
    fn view<'a>(self, body: Element<'a, Message>, (x, y): (f32, f32)) -> Element<'a, Message> {
        let alpha = self.alpha;
        let fade = move |c: iced::Color| iced::Color { a: c.a * alpha, ..c };
        let fade_button = move |st: button::Style| button::Style {
            background: st.background.map(|b| match b {
                iced::Background::Color(c) => iced::Background::Color(fade(c)),
                other => other,
            }),
            text_color: fade(st.text_color),
            border: iced::Border { color: fade(st.border.color), ..st.border },
            ..st
        };
        let close = button(container(text("✕").size(11)).center(Length::Fill)).width(18).height(18).padding(0).style(move |t, s| fade_button(theme::flat(false)(t, s))).on_press(self.on_close);
        let label = text(self.title).size(12).style(move |_| iced::widget::text::Style { color: Some(fade(theme::palette().dim)) });
        let title = iced::widget::mouse_area(
            container(row![label, panels::spacer(), panels::tip(close, self.close_hint)].align_y(iced::Alignment::Center))
                .padding(iced::Padding { left: KEYPAD_PAD, right: 4.0, top: 0.0, bottom: 0.0 })
                .height(KEYPAD_TITLE)
                .center_y(KEYPAD_TITLE)
                .width(Length::Fill)
                .style(move |_| container::Style { background: Some(iced::Background::Color(fade(theme::palette().raised))), border: iced::border::rounded(iced::border::top(6)), ..Default::default() }),
        )
        .on_press(self.on_grab)
        .interaction(if self.grabbing { iced::mouse::Interaction::Grabbing } else { iced::mouse::Interaction::Grab });
        let card = container(column![title, container(body).padding(KEYPAD_PAD)]).width(self.width).padding(1).style(move |t| {
            let st = theme::card(t);
            container::Style {
                background: st.background.map(|b| match b {
                    iced::Background::Color(c) => iced::Background::Color(fade(c)),
                    other => other,
                }),
                border: iced::Border { color: fade(st.border.color), ..st.border },
                shadow: iced::Shadow { color: fade(st.shadow.color), ..st.shadow },
                ..st
            }
        });
        let on_hover = self.on_hover;
        let card = iced::widget::opaque(iced::widget::mouse_area(card).on_enter(on_hover(true)).on_exit(on_hover(false)));
        container(card).padding(iced::Padding { top: y, left: x, right: 0.0, bottom: 0.0 }).into()
    }
}
