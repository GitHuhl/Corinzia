//! The side panels: Notes (input state, marks, dynamics, lines, editing),
//! Structure (popovers, bars) and Motifs (the motif bank). Buttons show SMuFL glyphs from Bravura;
//! the active state is highlighted; tooltips name the keyboard shortcut.

use crate::editor::{Editor, PopoverKind};
use crate::keys::Action;
use corinzia_score::score::art;
use iced::widget::{button, column, container, row, scrollable, text, tooltip, Space};
use iced::{Element, Font, Length};

pub const MUSIC: Font = Font::with_name("Bravura");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Notes,
    Structure,
    /// The motif bank (see `motif_view`).
    Motifs,
}

pub fn tip<'a, M: 'a>(content: impl Into<Element<'a, M>>, label: &'a str) -> Element<'a, M> {
    tooltip(content, container(text(label).size(12)).padding([4, 8]).style(crate::theme::tooltip), tooltip::Position::Bottom).into()
}

/// A square tool button with a music glyph (or text) and a tooltip.
/// A button's look at `alpha` strength (the keypad, faded while the
/// pointer is away from it).
fn faded(mut st: button::Style, alpha: f32) -> button::Style {
    if alpha < 1.0 {
        let f = |c: iced::Color| iced::Color { a: c.a * alpha, ..c };
        st.background = st.background.map(|b| match b {
            iced::Background::Color(c) => iced::Background::Color(f(c)),
            other => other,
        });
        st.text_color = f(st.text_color);
        st.border.color = f(st.border.color);
    }
    st
}

/// The longa's button: a square breve, drawn with a stem (see [`Icon`]).
const LONGA_ICON: &str = "\u{E0A1}";

/// A music-font symbol drawn from its outline, centred on its own ink in
/// its square. (As text, each sat on its baseline: stemmed notes high,
/// tall ones clipped.) Scaled down only if its ink would not fit.
struct Icon {
    code: u32,
    /// Pixels per staff space at full size.
    scale: f32,
    active: bool,
    alpha: f32,
}

impl<M> iced::widget::canvas::Program<M> for Icon {
    type State = ();
    fn draw(&self, _: &(), renderer: &iced::Renderer, theme: &iced::Theme, bounds: iced::Rectangle, _: iced::mouse::Cursor) -> Vec<iced::widget::canvas::Geometry> {
        let mut f = iced::widget::canvas::Frame::new(renderer, bounds.size());
        if let (Some(path), Some((x0, y0, x1, y1))) = (crate::score_view::glyph_path(self.code), crate::score_view::glyph_bounds(self.code)) {
            // The longa: its stem down from the head's right edge.
            let stem = if self.code == 0xE0A1 { 2.5 } else { 0.0 };
            let (y0, x1) = (y0 - stem, x1);
            let (w, h) = ((x1 - x0).max(0.01), (y1 - y0).max(0.01));
            let room = (bounds.width - 6.0).min(bounds.height - 6.0);
            let s = self.scale.min(room / w).min(room / h);
            let colour = crate::theme::tool(self.active)(theme, button::Status::Active).text_color;
            f.translate(iced::Vector::new(bounds.width / 2.0 - (x0 + x1) / 2.0 * s, bounds.height / 2.0 + (y0 + y1) / 2.0 * s));
            f.scale(s);
            let colour = iced::Color { a: colour.a * self.alpha, ..colour };
            f.fill(&path, colour);
            if stem > 0.0 {
                f.fill_rectangle(iced::Point::new(x1 - 0.16, 0.0), iced::Size::new(0.16, stem), colour);
            }
        }
        vec![f.into_geometry()]
    }
}

/// A one-symbol music label as an [`Icon`] filling a 30-pixel button
/// (`size`: the font size in pixels); longer labels as text.
pub fn music_glyph<'a, M: 'a>(label: &'a str, size: f32, active: bool, alpha: f32) -> Element<'a, M> {
    let mut chars = label.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => iced::widget::canvas(Icon { code: c as u32, scale: size / 4.0, active, alpha }).width(30).height(30).into(),
        _ => container(text(label).font(MUSIC).size(size).line_height(1.0)).center(Length::Fill).into(),
    }
}

fn tool_a<'a>(alpha: f32, label: &'a str, music: bool, active: bool, hint: &'a str, action: Action) -> Element<'a, Action> {
    let t = if music {
        music_glyph(label, 22.0, active, alpha)
    } else {
        container(text(label).size(14)).into()
    };
    let b = button(container(t).center_x(Length::Fill).center_y(Length::Fill)).width(30).height(30).padding(0);
    // Dynamics and marks can be dragged onto a note: the press takes them
    // (the app treats letting go in place as a click).
    if music && matches!(action, Action::Dynamic(Some(_)) | Action::Articulation(_)) {
        let b = b.style(move |t, s| faded(crate::theme::tool(active)(t, if s == button::Status::Disabled { button::Status::Active } else { s }), alpha));
        let carry = Action::Carry(Box::new(action), label.to_string());
        return tip(iced::widget::mouse_area(b).on_press(carry).interaction(iced::mouse::Interaction::Pointer), hint);
    }
    let b = b.style(move |t, s| faded(crate::theme::tool(active)(t, s), alpha)).on_press(action);
    tip(b, hint)
}

/// A voice's button: its number in its colour; filled with it when it is
/// the voice notes go into.
fn voice_tool<'a>(alpha: f32, label: &'a str, voice: u8, active: bool, hint: &'a str, action: Action) -> Element<'a, Action> {
    // Voice 1 (black on the page) in the panels' own ink.
    let ink = crate::theme::palette().text;
    let c = if voice == 1 { ink } else { crate::score_view::voice_colour(voice) };
    let on = if voice == 1 { crate::theme::palette().base } else { iced::Color::WHITE };
    let b = button(container(text(label).size(14)).center_x(Length::Fill).center_y(Length::Fill))
        .width(30)
        .height(30)
        .padding(0)
        .style(move |t, s| {
            let mut st = crate::theme::tool(active)(t, s);
            if active {
                st.background = Some(iced::Background::Color(c));
                st.text_color = on;
            } else {
                st.text_color = if voice == 1 { c } else { iced::Color { a: 1.0, ..lighten(c) } };
                st.border = iced::border::rounded(4).color(c).width(1.5);
            }
            faded(st, alpha)
        })
        .on_press(action);
    tip(b, hint)
}

/// A voice colour lifted to read on dark panels (as it is on light ones).
fn lighten(c: iced::Color) -> iced::Color {
    let t = crate::theme::palette().text;
    if t.r + t.g + t.b < 1.5 {
        return c;
    }
    iced::Color::from_rgb(c.r + (1.0 - c.r) * 0.35, c.g + (1.0 - c.g) * 0.35, c.b + (1.0 - c.b) * 0.35)
}

fn wide<'a>(label: &'a str, active: bool, hint: &'a str, action: Action) -> Element<'a, Action> {
    let b = button(text(label).size(13)).padding([6, 10]).width(Length::Fill).style(crate::theme::tool(active)).on_press(action);
    tip(b, hint)
}

/// A section heading: small, spaced capitals in the dim colour.
fn heading(t: &str) -> Element<'_, Action> {
    container(text(t.to_uppercase()).size(10).style(crate::theme::faint)).padding(iced::Padding { top: 8.0, right: 0.0, bottom: 1.0, left: 0.0 }).into()
}

/// Tools in rows, as many to a row as fit (at most `per_row`): a narrower
/// panel gives more rows, never smaller buttons.
fn grid<'a>(items: Vec<Element<'a, Action>>, per_row: usize) -> Element<'a, Action> {
    let most = per_row as f32 * 34.0 - 4.0;
    container(iced::widget::Row::with_children(items).spacing(4).wrap().vertical_spacing(4)).max_width(most).into()
}

/// The note tools, shared by the Notes panel and the keypad.
struct Tools<'a> {
    durations: Vec<Element<'a, Action>>,
    rhythm: Vec<Element<'a, Action>>,
    accidentals: Vec<Element<'a, Action>>,
    voices: Vec<Element<'a, Action>>,
    voice_extras: Vec<Element<'a, Action>>,
    arts: Vec<Element<'a, Action>>,
    ornaments: Vec<Element<'a, Action>>,
    dynamics: Vec<Element<'a, Action>>,
    lines: Vec<Element<'a, Action>>,
    beams: Vec<Element<'a, Action>>,
    editing: Vec<Element<'a, Action>>,
    chord: Vec<Element<'a, Action>>,
}

fn tools(ed: &Editor, voice_colours: bool, alpha: f32) -> Tools<'_> {
    // SMuFL: metNote* (durations), accidentals, articulations, dynamics.
    // (In `BaseDuration`'s order: the breve and longa last; the longa
    // drawn as a square breve with a stem, as modern editions print it.)
    const DUR: [(&str, &str); 9] = [
        ("\u{ECA2}", "Whole note (7)"),
        ("\u{ECA3}", "Half note (6)"),
        ("\u{ECA5}", "Quarter note (5)"),
        ("\u{ECA7}", "Eighth note (4)"),
        ("\u{ECA9}", "16th note (3)"),
        ("\u{ECAB}", "32nd note (2)"),
        ("\u{ECAD}", "64th note (1)"),
        ("\u{ECA0}", "Breve: a double whole note (8)"),
        (LONGA_ICON, "Longa: two breves (9)"),
    ];
    // With a note or rest selected (outside note input), its own values
    // are lit: its duration, dots, accidental, voice, marks and dynamic.
    let sel = ed.selected_event();
    let sel_spec = sel.and_then(|(e, _, _)| {
        corinzia_edit::BaseDuration::ALL.iter().flat_map(|&base| (0..=2).map(move |dots| corinzia_edit::DurationSpec { base, dots })).find(|s| s.value() == e.duration)
    });
    let (base, dots) = match (sel, sel_spec) {
        (Some(_), Some(s)) => (Some(s.base as usize), s.dots),
        (Some(_), None) => (None, 0),
        (None, _) => (Some(ed.spec.base as usize), ed.spec.dots),
    };
    let alter = match sel {
        // The head picked, or every head of the chord alike.
        Some((e, _, h)) => {
            let alters: Vec<i8> = match h {
                Some(h) => vec![e.heads[h].pitch.alter],
                None => e.heads.iter().map(|h| h.pitch.alter).collect(),
            };
            alters.first().filter(|a| **a != 0 && alters.iter().all(|x| x == *a)).copied()
        }
        None => ed.accidental,
    };
    let voice = sel.map_or(ed.voice, |(_, v, _)| v);
    let marks = sel.map_or(0, |(e, _, _)| e.articulations);
    let dynamic = sel.and_then(|(e, _, _)| e.dynamic);
    let mark = |bit: u16| marks & bit != 0;
    let durations: Vec<_> = DUR.iter().enumerate().map(|(i, (g, hint))| tool_a(alpha, g, true, base == Some(i), hint, Action::Duration(i as u8))).collect();
    let rhythm = vec![
        tool_a(alpha, "·", false, dots == 1, "Dotted (.)", Action::Dots),
        tool_a(alpha, "··", false, dots == 2, "Double dotted (. twice)", Action::Dots),
        tool_a(alpha, "3", false, ed.tuplet_input.is_some(), "Triplets; ; for any tuplet, : to end", Action::Triplet),
        tool_a(alpha, "\u{E4E5}", true, false, "Rest (R or , in input mode)", Action::Rest),
        tool_a(alpha, "\u{E560}", true, ed.grace_input.is_some(), "Grace notes (/ slashed, ? plain)", Action::GraceInput(true)),
        tool_a(alpha, "♬", false, ed.chord_mode, "Chord mode (Q)", Action::ChordMode),
    ];
    let accidentals = vec![
        tool_a(alpha, "\u{E260}", true, alter == Some(-1), "Flat (-)", Action::Accidental(-1)),
        tool_a(alpha, "\u{E261}", true, alter == Some(0), "Natural (0)", Action::Accidental(0)),
        tool_a(alpha, "\u{E262}", true, alter == Some(1), "Sharp (=)", Action::Accidental(1)),
    ];
    // With music selected, the buttons show its voice and move it to
    // another; with nothing selected, they pick the voice written into.
    let selected = !ed.input_mode && (ed.selection.is_some() || ed.range.is_some() || !ed.picked.is_empty());
    let voices: Vec<_> = (1..=4u8)
        .map(|v| {
            const LABELS: [&str; 4] = ["1", "2", "3", "4"];
            const HINTS: [&str; 4] = ["Voice 1, black: the selection moves here (Ctrl+Alt+1); else write into it (V cycles)", "Voice 2, red: the selection moves here (Ctrl+Alt+2); else write into it (V cycles)", "Voice 3, green: the selection moves here (Ctrl+Alt+3); else write into it (V cycles)", "Voice 4, blue: the selection moves here (Ctrl+Alt+4); else write into it (V cycles)"];
            let action = if selected { Action::MoveToVoice(v) } else { Action::SetVoice(v) };
            voice_tool(alpha, LABELS[v as usize - 1], v, voice == v, HINTS[v as usize - 1], action)
        })
        .collect();
    let voice_extras = vec![
        tool_a(alpha, "◐", false, voice_colours, "Colour notes by voice (on screen only)", Action::VoiceColours),
        tool_a(alpha, "⇅", false, false, "Swap voices 1 and 2 in the passage (Ctrl+Alt+S)", Action::SwapVoices(1, 2)),
        tool_a(alpha, "𝄽̸", false, false, "Leave out the rests of voices 2–4 in the passage", Action::RemoveVoiceRests),
    ];
    let arts = vec![
        tool_a(alpha, "\u{E4A2}", true, mark(art::STACCATO), "Staccato ([)", Action::Articulation(art::STACCATO)),
        tool_a(alpha, "\u{E4A0}", true, mark(art::ACCENT), "Accent (')", Action::Articulation(art::ACCENT)),
        tool_a(alpha, "\u{E4A4}", true, mark(art::TENUTO), "Tenuto (])", Action::Articulation(art::TENUTO)),
        tool_a(alpha, "\u{E4AC}", true, mark(art::MARCATO), "Marcato (\\)", Action::Articulation(art::MARCATO)),
        tool_a(alpha, "\u{E4A8}", true, mark(art::STACCATISSIMO), "Staccatissimo", Action::Articulation(art::STACCATISSIMO)),
        tool_a(alpha, "\u{E4C0}", true, mark(art::FERMATA), "Fermata", Action::Articulation(art::FERMATA)),
    ];
    let ornaments = vec![
        tool_a(alpha, "\u{E566}", true, mark(art::TRILL), "Trill", Action::Articulation(art::TRILL)),
        tool_a(alpha, "\u{E56C}", true, mark(art::MORDENT), "Mordent", Action::Articulation(art::MORDENT)),
        tool_a(alpha, "\u{E567}", true, mark(art::TURN), "Turn", Action::Articulation(art::TURN)),
        tool_a(alpha, "\u{E222}", true, mark(art::TREMOLO), "Tremolo", Action::Articulation(art::TREMOLO)),
        tool_a(alpha, "\u{EAA9}", true, mark(art::ARPEGGIO), "Arpeggio", Action::Articulation(art::ARPEGGIO)),
        tool_a(alpha, "\u{E4CE}", true, mark(art::BREATH), "Breath mark", Action::Articulation(art::BREATH)),
        tool_a(alpha, "\u{E4D1}", true, mark(art::CAESURA), "Caesura", Action::Articulation(art::CAESURA)),
    ];
    const DYN: [(&str, &str); 8] = [
        ("\u{E52A}", "ppp"),
        ("\u{E52B}", "pp"),
        ("\u{E520}", "p"),
        ("\u{E52C}", "mp"),
        ("\u{E52D}", "mf"),
        ("\u{E522}", "f"),
        ("\u{E52F}", "ff"),
        ("\u{E530}", "fff"),
    ];
    let mut dynamics: Vec<_> = DYN.iter().enumerate().map(|(i, (g, hint))| tool_a(alpha, g, true, dynamic == Some(i as u8), hint, Action::Dynamic(Some(i as u8)))).collect();
    dynamics.push(tool_a(alpha, "✕", false, false, "Remove dynamic", Action::Dynamic(None)));
    let lines = vec![
        tool_a(alpha, "◠", false, false, "Slur (S)", Action::Slur),
        tool_a(alpha, "\u{E53E}", true, false, "Crescendo (H)", Action::Hairpin { crescendo: true }),
        tool_a(alpha, "\u{E53F}", true, false, "Diminuendo (Shift+H)", Action::Hairpin { crescendo: false }),
        tool_a(alpha, "‿", false, false, "Tie (T)", Action::Tie),
    ];
    use corinzia_score::score::span;
    let beams = vec![
        tool_a(alpha, "↺", false, false, "Automatic beams", Action::Beam(0)),
        tool_a(alpha, "⌇", false, false, "A new beam starts at this note", Action::Beam(span::BEAM_BREAK)),
        tool_a(alpha, "⁀", false, false, "Join the beam into this note (across beat groups)", Action::Beam(span::BEAM_JOIN)),
        tool_a(alpha, "♪", false, false, "No beam (flagged)", Action::Beam(span::NO_BEAM)),
    ];
    let editing = vec![
        tool_a(alpha, "▲", false, false, "Transpose up (↑, Ctrl+↑ octave)", Action::Transpose(1)),
        tool_a(alpha, "▼", false, false, "Transpose down (↓, Ctrl+↓ octave)", Action::Transpose(-1)),
        tool_a(alpha, "⤒", false, false, "Onto the staff above (Ctrl+Shift+↑)", Action::CrossStaff(-1)),
        tool_a(alpha, "⤓", false, false, "Onto the staff below (Ctrl+Shift+↓)", Action::CrossStaff(1)),
        tool_a(alpha, "❐", false, false, "Copy (Ctrl+C)", Action::Copy),
        tool_a(alpha, "✂", false, false, "Cut (Ctrl+X)", Action::Cut),
        tool_a(alpha, "❏", false, ed.has_clip(), "Paste (Ctrl+V)", Action::Paste),
        tool_a(alpha, "❏ᶜ", false, ed.has_clip(), "Paste as a cue: small, silent, in voice 2 (Ctrl+Shift+V)", Action::PasteCue),
        tool_a(alpha, "ᶜ", false, mark(corinzia_score::score::art::CUE), "Cue size: small and silent (or back)", Action::Articulation(corinzia_score::score::art::CUE)),
        tool_a(alpha, "↻", false, false, "Repeat selection (R)", Action::Repeat),
        tool_a(alpha, "⌫", false, false, "Delete (Del)", Action::Delete),
        tool_a(alpha, "▣", false, false, "Select all (Ctrl+A)", Action::SelectAll),
        tool_a(alpha, "≈", false, false, "Select similar (Ctrl+Shift+A)", Action::SelectSimilar),
        tool_a(alpha, "⧩", false, false, "Select only… top, voice 2, above C5, F#, staccato, dynamics (Ctrl+F)", Action::Popover(PopoverKind::Filter)),
    ];
    // Chords: a note this interval above the chord's top (Alt+2–8).
    const CHORD: [(&str, &str); 7] = [
        ("+2", "Add a second above the chord's top note (Alt+2)"),
        ("+3", "Add a third above the chord's top note (Alt+3). A triad: a note, then +3, +3"),
        ("+4", "Add a fourth above the chord's top note (Alt+4)"),
        ("+5", "Add a fifth above the chord's top note (Alt+5)"),
        ("+6", "Add a sixth above the chord's top note (Alt+6)"),
        ("+7", "Add a seventh above the chord's top note (Alt+7)"),
        ("+8", "Add an octave above the chord's top note (Alt+8)"),
    ];
    let chord: Vec<_> = CHORD.iter().enumerate().map(|(i, (l, h))| tool_a(alpha, l, false, false, h, Action::AddInterval(i as i32 + 2))).collect();
    Tools { durations, rhythm, accidentals, voices, voice_extras, arts, ornaments, dynamics, lines, beams, editing, chord }
}

pub fn notes(ed: &Editor, voice_colours: bool) -> Element<'_, Action> {
    let Tools { durations, rhythm, accidentals, mut voices, voice_extras, arts, ornaments, dynamics, lines, beams, editing, chord } = tools(ed, voice_colours, 1.0);
    // Longest first: the longa and breve before the whole note.
    let mut durations: Vec<Option<Element<'_, Action>>> = durations.into_iter().map(Some).collect();
    let durations: Vec<Element<'_, Action>> = [8, 7, 0, 1, 2, 3, 4, 5, 6].iter().filter_map(|&i| durations[i].take()).collect();
    voices.extend(voice_extras);
    column![
        heading("Duration"),
        grid(durations, 7),
        grid(rhythm, 7),
        heading("Accidental"),
        grid(accidentals, 7),
        heading("Chord"),
        grid(chord, 7),
        heading("Voice"),
        grid(voices, 7),
        heading("Articulations"),
        grid(arts, 7),
        heading("Ornaments"),
        grid(ornaments, 7),
        heading("Dynamics"),
        grid(dynamics, 7),
        heading("Lines"),
        grid(lines, 7),
        heading("Beams"),
        grid(beams, 7),
        heading("Edit"),
        grid(editing, 7),
    ]
    .spacing(6)
    .into()
}


/// A keypad key with the key that does the same written small in its
/// corner, as on a number pad.
fn numkey<'a>(key: Element<'a, Action>, corner: &'a str, alpha: f32) -> Element<'a, Action> {
    let dim = move |_: &iced::Theme| text::Style { color: Some(iced::Color { a: crate::theme::palette().dim.a * alpha, ..crate::theme::palette().dim }) };
    iced::widget::stack![key, container(text(corner).size(8).style(dim)).padding([1, 3])].into()
}

/// The keypad's pages.
pub const KEYPAD_PAGES: [(&str, &str); 3] = [("♩", "Notes: durations, rhythm, accidentals"), ("·>", "Marks: articulations, ornaments, lines"), ("𝆏𝆑", "Dynamics and beams")];

/// The floating keypad's keys: one page of tools four across, and the
/// voices in their colours under every page (the selection's voice lit;
/// another moves it there, or with nothing selected, is written into).
pub fn keypad<'a>(ed: &'a Editor, page: u8, voice_colours: bool, alpha: f32) -> Element<'a, Action> {
    let Tools { durations, rhythm, accidentals, voices, arts, ornaments, mut dynamics, lines, beams, .. } = tools(ed, voice_colours, alpha);
    let body: Element<'_, Action> = match page {
        // Laid out as a computer's number pad, each key where its shortcut
        // is: the durations on the digits, the dot on the point.
        0 => {
            let take = |v: Vec<Element<'a, Action>>| v.into_iter().map(Some).collect::<Vec<_>>();
            let (mut d, mut r, mut acc) = (take(durations), take(rhythm), take(accidentals));
            let tie = tool_a(alpha, "‿", false, false, "Tie (T)", Action::Tie);
            let k = |slot: &mut Option<Element<'a, Action>>, corner: &'a str| numkey(slot.take().unwrap(), corner, alpha);
            // (7 8 9: whole, breve, longa, as the number keys.)
            column![
                row![k(&mut r[2], ";"), k(&mut r[4], "/"), k(&mut r[5], "Q"), k(&mut acc[0], "−")].spacing(4),
                row![k(&mut d[0], "7"), k(&mut d[7], "8"), k(&mut d[8], "9"), k(&mut acc[2], "=")].spacing(4),
                row![k(&mut d[3], "4"), k(&mut d[2], "5"), k(&mut d[1], "6"), k(&mut r[1], "..")].spacing(4),
                row![k(&mut d[6], "1"), k(&mut d[5], "2"), k(&mut d[4], "3"), numkey(tie, "T", alpha)].spacing(4),
                row![k(&mut acc[1], "0"), k(&mut r[3], "R"), k(&mut r[0], "."), iced::widget::Space::new().width(30).height(30)].spacing(4),
            ]
            .spacing(4)
            .into()
        }
        1 => column![grid(arts, 4), grid(ornaments, 4), grid(lines, 4)].spacing(4).into(),
        _ => {
            dynamics.extend(beams);
            grid(dynamics, 4)
        }
    };
    let faint = move |_: &iced::Theme| text::Style { color: Some(iced::Color { a: crate::theme::palette().faint.a * alpha, ..crate::theme::palette().faint }) };
    let voice_heading = container(text("VOICE").size(10).style(faint)).padding(iced::Padding { top: 8.0, right: 0.0, bottom: 1.0, left: 0.0 });
    column![body, voice_heading, grid(voices, 4)].spacing(4).width(132).into()
}

pub fn structure(ed: &Editor, all_movements: bool) -> Element<'_, Action> {
    let pop = |label, kind: PopoverKind, key| wide(label, false, key, Action::Popover(kind));
    let movements: Vec<Element<'_, Action>> = ed
        .project
        .movements
        .iter()
        .enumerate()
        .map(|(i, m)| wide(if m.title.is_empty() { "Untitled" } else { m.title.as_str() }, i == ed.movement && ed.chant.is_none(), "Show this movement", Action::Movement(i)))
        .collect();
    let chants: Vec<Element<'_, Action>> = ed
        .project
        .chants
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let shown = ed.chant == Some(i);
            wide(if c.title.is_empty() { "Untitled chant" } else { c.title.as_str() }, shown, c.mode.echos.greek(), Action::Chant(if shown { None } else { Some(i) }))
        })
        .collect();
    column![
        heading("Movements"),
        column(movements).spacing(6),
        wide("New movement", false, "After this one, with the same instruments", Action::AddMovement),
        pop("Rename movement…", PopoverKind::MovementTitle, "The movement's title"),
        wide("Delete movement", false, "This movement (undo brings it back)", Action::DeleteMovement),
        wide("All movements in view", all_movements, "Every movement on the pages, one after another (Page view); a click edits the one clicked", Action::AllMovements),
        heading("Byzantine chants"),
        column(chants).spacing(6),
        wide("New chant", false, "A chant in Byzantine notation (first mode); shown in place of the movement", Action::AddChant),
        pop("Rename chant…", PopoverKind::ChantTitle, "The chant shown: its title"),
        pop("Mode…", PopoverKind::ChantMode, "Shift+M with a chant shown: 1–8, α΄, πλ. β΄, βαρύς"),
        wide("Delete chant", false, "The chant shown (undo brings it back)", Action::DeleteChant),
        heading("At the selection or caret"),
        pop("Key signature…", PopoverKind::Key, "Shift+K"),
        pop("Time signature…", PopoverKind::Time, "Shift+M"),
        pop("Clef or octave line…", PopoverKind::Clef, "Shift+C: treble, bass… 8va, 8vb, loco"),
        pop("Instrument change…", PopoverKind::Instrument, "Shift+I: a doubling (Piccolo…), from here on"),
        pop("Transpose…", PopoverKind::Transpose, "Ctrl+Shift+T: the passage, or the whole score"),
        wide("Explode chords", false, "Select the chords' staff and the staves to fill: top note to the top staff", Action::Explode),
        wide("Reduce to chords", false, "Select staves: combined on an empty one among them, else the top one", Action::Reduce),
        wide("Tablature", false, "On or off for the staff's instrument: frets under the staff", Action::Tab),
        pop("Tempo…", PopoverKind::Tempo, "Shift+T"),
        pop("Barline…", PopoverKind::Barline, "Shift+B"),
        pop("Expression text…", PopoverKind::Expression, "Shift+X"),
        pop("Technique text or pedal…", PopoverKind::Technique, "Shift+P: pizz., arco… ped, *"),
        pop("Ornament…", PopoverKind::Ornament, "Shift+O: tr, mordent… up bow, down bow"),
        pop("Fingering…", PopoverKind::Fingering, "Shift+F: 1, or 1 3 5 for a chord"),
        wide("Rehearsal mark", false, "Shift+A (toggles)", Action::Rehearsal),
        heading("Lyrics and chords"),
        wide("Lyrics, verse 1…", false, "Ctrl+L: space moves on, - hyphen, _ extender", Action::Lyrics(1)),
        wide("Lyrics, verse 2…", false, "Ctrl+Shift+L", Action::Lyrics(2)),
        wide("Lyrics, verse 3…", false, "Verse 3", Action::Lyrics(3)),
        pop("Chord symbol…", PopoverKind::Chord, "Ctrl+K: space moves to the next beat"),
        pop("Chord diagram…", PopoverKind::Fret, "A chord symbol with its guitar diagram: G, Am7; or the frets, Cadd9 x32030"),
        heading("Analysis and figures"),
        pop("Figured bass…", PopoverKind::Figures, "Under the bass: 6, 6 4, 7 #, 4/2"),
        pop("Roman numeral…", PopoverKind::Roman, "Under the staff: I, V7, ii6/5, viio7"),
        pop("Harp pedals…", PopoverKind::Harp, "A pedal diagram: D C# Bb | E F G A"),
        heading("Repeats"),
        pop("Ending or jump…", PopoverKind::Ending, "Shift+R: 1, 2… segno, coda, D.C. al Fine"),
        wide("1st and 2nd endings", false, "The selected bars and as many after", Action::FirstSecondEndings),
        heading("Staves"),
        wide("Small staff", false, "The selected staff (or the caret's) at three quarters size, or full size again", Action::SmallStaff),
        wide("Ossia above", false, "A small staff over the selected one, shown only over the bars you write in it, not played; a selected passage is copied in", Action::AddOssia),
        wide("Remove ossia", false, "The selected ossia staff", Action::RemoveOssia),
        heading("Bars"),
        wide("Insert bar", false, "Ctrl+B: before the selected bar", Action::InsertBar),
        wide("Delete bars", false, "Ctrl+Shift+Backspace", Action::DeleteBars),
        heading("Page"),
        wide("Layout…", false, "Page size, staff size, margins, spacing, page texts; score and parts", Action::Layout),
        wide("System break", false, "Enter: before the selected bar, in the score or the part shown (again removes it)", Action::Break { page: false }),
        wide("Page break", false, "Ctrl+Enter: before the selected bar", Action::Break { page: true }),
        pop("Text frame…", PopoverKind::Frame, "Lines of text before the selected bar (| for a new line); double-click to retype"),
        wide("Picture frame…", false, "A PNG or JPEG picture before the selected bar, kept in the project", Action::PictureFrame),
        wide("Blank page", false, "An empty page before the selected bar", Action::BlankPage),
    ]
    .spacing(6)
    .into()
}

pub fn panel(ed: &Editor, which: Panel, all_movements: bool, voice_colours: bool) -> Element<'_, Action> {
    let body = match which {
        Panel::Notes if ed.chant.is_some() => neumes(ed),
        Panel::Notes => notes(ed, voice_colours),
        Panel::Structure => structure(ed, all_movements),
        Panel::Motifs => crate::motif_view::page(ed),
    };
    container(scrollable(container(body).padding(iced::Padding { top: 0.0, right: 12.0, bottom: 16.0, left: 12.0 })).height(Length::Fill)).width(Length::Fill).height(Length::Fill).into()
}

/// Neanes, for the Byzantine palette.
pub const BYZ: Font = Font::with_name("Neanes");

/// A palette button showing a Neanes glyph.
fn neume_tool<'a>(glyph: &str, hint: &'a str, action: Action) -> Element<'a, Action> {
    let f = corinzia_layout::byz_font::ByzFont::get();
    let ch = f.glyph(glyph).and_then(|g| char::from_u32(g & !corinzia_layout::byz_font::BYZ)).unwrap_or('?');
    let b = button(container(text(ch.to_string()).font(BYZ).size(20).line_height(1.0)).center_x(Length::Fill).center_y(Length::Fill))
        .width(46)
        .height(40)
        .padding(iced::Padding { top: 12.0, right: 0.0, bottom: 0.0, left: 0.0 })
        .style(crate::theme::tool(false))
        .on_press(action);
    tip(b, hint)
}

/// The Byzantine palette, in place of the notes while a chant is shown.
fn neumes(ed: &Editor) -> Element<'_, Action> {
    use corinzia_byz::Quantity::*;
    use corinzia_layout::byz::quantity_glyph;
    let q = |n: corinzia_byz::Quantity, hint: &'static str| neume_tool(quantity_glyph(n), hint, Action::ChantNeume(n));
    let up = vec![
        q(Ison, "Ison: the same note (0)"),
        q(Oligon, "Oligon: one step up (1)"),
        q(Petasti, "Petasti: one up, accented (P)"),
        q(Kentimata, "Kentimata: one up, light (K)"),
        q(Kentima, "Kentima: two up (2)"),
        q(OligonKentimaAbove, "Oligon with kentima: three up (3)"),
        q(OligonYpsiliRight, "Ypsili on the right: four up (4)"),
        q(OligonYpsiliLeft, "Ypsili on the left: five up (5)"),
    ];
    let down = vec![
        q(Apostrofos, "Apostrofos: one step down (A)"),
        q(Elafron, "Elafron: two down (E)"),
        q(ElafronApostrofos, "Elafron with apostrofos: three down (Shift+E)"),
        q(Chamili, "Chamili: four down (C)"),
    ];
    let two = vec![
        q(Yporroi, "Yporroi: two notes down (Y)"),
        q(OligonKentimataBelow, "Kentimata under oligon: two notes up (Shift+K)"),
        q(OligonIsonKentimata, "Oligon with ison and kentimata: the same note, then up (Shift+I)"),
    ];
    let time = vec![
        neume_tool("klasmaAbove", "Klasma: a beat more (.)", Action::ChantTime(0)),
        neume_tool("gorgonAbove", "Gorgon, digorgon, trigorgon (G)", Action::ChantTime(1)),
        neume_tool("dipli", "Dipli, tripli (D)", Action::ChantTime(2)),
    ];
    let other = vec![
        neume_tool("fthoraHardChromaticPaAbove", "Fthora on the neume's note: diatonic, hard, soft chromatic (F)", Action::ChantFthora),
        neume_tool("martyriaNotePa", "Martyria: the note the melody is on (M)", Action::ChantMartyria),
    ];
    let mode = ed.shown_chant().map_or("", |c| c.mode.echos.greek());
    column![
        container(text(mode).size(15)).padding(iced::Padding { top: 6.0, right: 0.0, bottom: 0.0, left: 0.0 }),
        heading("Up"),
        grid(up, 5),
        heading("Down"),
        grid(down, 5),
        heading("Two notes"),
        grid(two, 5),
        heading("Time"),
        grid(time, 5),
        heading("Fthora and martyria"),
        grid(other, 5),
        heading("Text and lines"),
        wide("Syllables…", false, "Ctrl+L: the syllables, from the caret on (space: next neume, - : the word goes on)", Action::Popover(PopoverKind::ChantLyric)),
        wide("Mode…", false, "Shift+M: 1–8, α΄, πλ. β΄, βαρύς", Action::Popover(PopoverKind::ChantMode)),
        wide("Line break", false, "Enter: end the line here (again joins it)", Action::ChantBreak),
        wide("Ison (drone)", ed.shown_chant().is_some_and(|c| c.ison), "Shift+D: the mode's base note held under the melody, an octave down", Action::ChantIson),
        wide("Back to the movement", false, "The Western score again", Action::Chant(None)),
    ]
    .spacing(6)
    .into()
}

pub fn spacer() -> Space {
    Space::new().width(Length::Fill)
}
