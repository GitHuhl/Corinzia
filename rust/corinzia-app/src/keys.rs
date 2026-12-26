//! The score keyboard: note names enter notes, digits pick
//! durations, punctuation adds marks, Shift+letter opens a popover.

use crate::editor::PopoverKind;
use corinzia_score::score::art;
use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Action {
    ToggleInput,
    Escape,
    Note { step: i32, chord: bool },
    Rest,
    Duration(u8), // 0 = whole .. 6 = 64th
    Pitch(i32),   // a letter outside note input: the selection's pitch
    TupletOff,    // ends tuplet input
    Movement(usize), // show movement i
    MovementStep(i64), // the previous (-1) or next (+1) movement
    AddMovement,
    /// Show Byzantine chant i (None: the movements again).
    Chant(Option<usize>),
    AddChant,
    DeleteChant,
    /// In the chant shown: a neume at the caret.
    ChantNeume(corinzia_byz::Quantity),
    /// The neume's time sign: 0 klasma, 1 gorgons, 2 dipli and tripli.
    ChantTime(u8),
    ChantFthora,
    ChantMartyria,
    ChantBreak,
    /// The ison under the chant, on or off.
    ChantIson,
    DeleteMovement,
    GraceInput(bool), // grace note input on/off (slashed?)
    Nudge(i64),   // move the selection by the rhythmic grid
    Grid(usize),  // choose the rhythmic grid (editor::GRIDS)
    GridStep(i64), // a coarser (-1) or finer (+1) grid
    Dots,
    Triplet,
    Accidental(i8),
    ChordMode,
    Tie,
    Voice,
    Articulation(u32),
    Slur,
    Hairpin { crescendo: bool },
    Repeat,
    CaretBy(i64),
    /// Note input: the caret to the previous/next bar's start (Ctrl+arrows).
    CaretBar(i64),
    /// Note input: the caret to the start or end of its bar (Home, End).
    CaretBarEdge { end: bool },
    CaretStaff(i64),
    /// Select the previous/next note or rest (`bar`: the next bar's first).
    Step { dir: i64, bar: bool },
    /// Grow or shrink the passage by an event.
    Extend(i64),
    /// Select the first/last event of the voice.
    Edge { last: bool },
    /// Select on the staff above/below.
    Staff(i64),
    Transpose(i32),
    Backspace,
    Delete,
    Copy,
    Cut,
    Paste,
    /// The clipboard as a cue (small, silent notes in voice 2).
    PasteCue,
    /// Tablature on or off for the staff's instrument.
    Tab,
    /// Selected notes onto the staff above (-1) or below (1).
    CrossStaff(i8),
    SelectAll,
    /// Pick what is like the selected element.
    SelectSimilar,
    /// Beams by hand: a `span::BEAMS` bit, or 0 for automatic.
    Beam(u16),
    /// A system (or page) break before the selected bar, or none.
    Break { page: bool },
    /// The Layout card.
    Layout,
    /// The Preferences card.
    Preferences,
    /// Show every movement on the pages, one after another, or one.
    AllMovements,
    /// Notes coloured by voice on screen, or not.
    VoiceColours,
    /// The selected notes into voice 1 to 4.
    MoveToVoice(u8),
    /// Two voices exchanged over the passage.
    SwapVoices(u8, u8),
    /// The rests of voices 2 to 4 in the passage left out.
    RemoveVoiceRests,
    /// Chords of one staff spread over the selected staves.
    Explode,
    /// The selected staves combined into chords on one.
    Reduce,
    InsertBar,
    DeleteBars,
    Undo,
    Redo,
    Save,
    SaveAs,
    Open,
    New,
    Popover(PopoverKind),
    Rehearsal,
    ZoomIn,
    ZoomOut,
    PlayStop,
    /// Cycle the selected passage, or turn the cycle on or off.
    Cycle,
    /// Playback with the phrasing rules, on or off.
    Phrasing(bool),
    /// The metronome on or off.
    Metronome,
    /// Lyrics popover for a verse.
    Lyrics(u8),
    ShowScore,
    ShowMix,
    /// The Explore tab: the motif bank and what is built on it.
    ShowExplore,
    /// The Room tab (Ctrl+4).
    ShowRoom,
    /// The Drum Room tab (Ctrl+5), when there is a drum kit.
    ShowDrumRoom,
    /// The side panel's page: 0 Notes, 1 Structure, 2 Motifs.
    ShowPanel(u8),
    /// The passage selected on one staff into the motif bank (a card asks
    /// its name and what it is).
    AddMotif,
    /// A motif of the bank: its card, listening to it, its passage
    /// selected in the score, removing it.
    EditMotif(u64),
    AuditionMotif(u64),
    ShowMotif(u64),
    DeleteMotif(u64),
    /// Zoom so the page fills the width.
    FitWidth,
    /// Concert pitch / transposed score.
    Transposed,
    /// Show or hide the keyboard shortcuts.
    Help,
    /// The floating keypad shown or put away.
    Keypad,
    /// A text box added on the page in view (a publisher's note: shown and
    /// printed only).
    AddTextBox,
    /// A note added to the selected (or just entered) chord: this interval
    /// above its top (2 a second … 8 an octave), or below its bottom.
    AddInterval(i32),
    /// The navigator (the whole score in miniature) shown or put away.
    Navigator,
    /// A picture frame (choose the file) or a blank page before the
    /// selected bar.
    PictureFrame,
    BlankPage,
    /// The staff here small or full size; an ossia over it, or removed.
    SmallStaff,
    AddOssia,
    RemoveOssia,
    /// Flip the selected slur to the other side.
    Flip,
    // Panel-only actions.
    SetInput(bool),
    SetVoice(u8),
    Dynamic(Option<u8>),
    /// A dynamic or mark taken from the panel (pressed): dragged onto a
    /// note it goes there; let go where it was taken, it is a click. The
    /// symbol is drawn under the pointer meanwhile.
    Carry(Box<Action>, String),
    FirstSecondEndings,
}

impl Action {
    /// Whether the action changes the music (not allowed in the Score
    /// while it plays): anything but moving about, choosing, viewing,
    /// files and the transport.
    pub fn edits(&self) -> bool {
        use Action::*;
        !matches!(
            self,
            Escape
                | Movement(_)
                | MovementStep(_)
                | Grid(_)
                | GridStep(_)
                | CaretBy(_)
                | CaretBar(_)
                | CaretBarEdge { .. }
                | CaretStaff(_)
                | Step { .. }
                | Extend(_)
                | Edge { .. }
                | Staff(_)
                | Copy
                | Tab
                | SelectAll
                | SelectSimilar
                | Layout
                | Preferences
                | AllMovements
                | VoiceColours
                | Save
                | SaveAs
                | Open
                | New
                | ZoomIn
                | ZoomOut
                | PlayStop
                | Cycle
                | Metronome
                | ShowScore
                | ShowMix
                | ShowExplore
                | ShowRoom
                | ShowDrumRoom
                | ShowPanel(_)
                | AuditionMotif(_)
                | AddMotif
                | EditMotif(_)
                | DeleteMotif(_)
                | ShowMotif(_)
                | FitWidth
                | Transposed
                | Help
                | Keypad
                | Navigator
                | Duration(_)
                | SetVoice(_)
        )
    }
}

/// `key` is the logical key without Shift applied (iced's `key`).
pub fn map(key: &Key, mods: Modifiers, input_mode: bool) -> Option<Action> {
    use Action::*;
    let (shift, ctrl, alt) = (mods.shift(), mods.control() || mods.logo(), mods.alt());
    let ch: Option<char> = match key.as_ref() {
        Key::Character(c) => c.chars().next().map(|c| c.to_ascii_lowercase()),
        _ => None,
    };
    if let Key::Named(n) = key {
        return Some(match (n, ctrl, alt) {
            (Named::Escape, ..) => Escape,
            (Named::Enter, false, false) if !input_mode => Break { page: false },
            (Named::Enter, true, false) => Break { page: true },
            (Named::F1, ..) => Help,
            (Named::F2, ..) => ShowPanel(0),
            (Named::F3, ..) => ShowPanel(1),
            (Named::F4, ..) => ShowPanel(2),
            (Named::F9, ..) => Keypad,
            (Named::F10, ..) => Navigator,
            (Named::Space, false, false) => PlayStop,
            // Input mode moves the caret; otherwise the arrows walk notes.
            (Named::ArrowLeft | Named::ArrowRight, _, false) => {
                let dir = if *n == Named::ArrowLeft { -1 } else { 1 };
                if input_mode && ctrl {
                    CaretBar(dir)
                } else if input_mode {
                    CaretBy(dir)
                } else if shift {
                    Extend(dir)
                } else {
                    Step { dir, bar: ctrl }
                }
            }
            // Alt+arrows move the selection by the rhythmic grid.
            (Named::ArrowLeft, false, true) => Nudge(-1),
            (Named::ArrowRight, false, true) => Nudge(1),
            (Named::PageUp, true, _) => MovementStep(-1),
            (Named::PageDown, true, _) => MovementStep(1),
            (Named::Home, ..) if input_mode => CaretBarEdge { end: false },
            (Named::End, ..) if input_mode => CaretBarEdge { end: true },
            (Named::Home, ..) if !input_mode => Edge { last: false },
            (Named::End, ..) if !input_mode => Edge { last: true },
            (Named::ArrowUp, _, true) => if input_mode { CaretStaff(-1) } else { Staff(-1) },
            (Named::ArrowDown, _, true) => if input_mode { CaretStaff(1) } else { Staff(1) },
            (Named::ArrowUp, true, _) if shift => CrossStaff(-1),
            (Named::ArrowDown, true, _) if shift => CrossStaff(1),
            (Named::ArrowUp, true, _) => Transpose(7),
            (Named::ArrowDown, true, _) => Transpose(-7),
            (Named::ArrowUp, ..) => Transpose(1),
            (Named::ArrowDown, ..) => Transpose(-1),
            (Named::Backspace, true, _) if shift => DeleteBars,
            (Named::Backspace, ..) => {
                if input_mode {
                    Backspace
                } else {
                    Delete
                }
            }
            (Named::Delete, ..) => Delete,
            _ => return None,
        });
    }
    let c = ch?;
    if alt && !ctrl && (c == '[' || c == ']') {
        return Some(GridStep(if c == '[' { -1 } else { 1 }));
    }
    // Alt+Shift+L: music typed as LilyPond.
    if alt && !ctrl && c == 'L' {
        return Some(Popover(PopoverKind::LilyPond));
    }
    if alt && !ctrl && c == 'l' {
        return Some(Cycle);
    }
    if alt && !ctrl && c == 'm' {
        return Some(Metronome);
    }
    // Alt+I: the Intervals popover, several chord notes at once.
    if alt && !ctrl && c == 'i' {
        return Some(Popover(PopoverKind::Intervals));
    }
    // Alt+2–8: an interval above the chord's top note; with Shift (the
    // shifted digits), below its bottom.
    if alt && !ctrl && ('2'..='8').contains(&c) {
        return Some(AddInterval((c as u8 - b'0') as i32));
    }
    if alt && !ctrl {
        if let Some(i) = "@#$%^&*".find(c) {
            return Some(AddInterval(-(i as i32 + 2)));
        }
    }
    if ctrl && alt && ('1'..='4').contains(&c) {
        return Some(MoveToVoice(c as u8 - b'0'));
    }
    if ctrl && alt && c == 's' {
        return Some(SwapVoices(1, 2));
    }
    if ctrl {
        return Some(match (c, shift) {
            ('z', false) => Undo,
            ('z', true) | ('y', _) => Redo,
            ('c', _) => Copy,
            ('x', _) => Cut,
            ('v', false) => Paste,
            ('v', true) => PasteCue,
            ('a', false) => SelectAll,
            ('a', true) => SelectSimilar,
            ('f', _) => Popover(PopoverKind::Filter),
            ('g', false) => Popover(PopoverKind::GoTo),
            (',', _) => Preferences,
            ('b', _) => InsertBar,
            ('s', false) => Save,
            ('s', true) => SaveAs,
            ('o', _) => Open,
            ('n', _) => New,
            ('=' | '+', _) => ZoomIn,
            ('0', _) => FitWidth,
            ('t', false) => Transposed,
            ('t', true) => Popover(PopoverKind::Transpose),
            ('-', _) => ZoomOut,
            ('l', false) => Lyrics(1),
            ('l', true) => Lyrics(2),
            ('k', _) => Popover(PopoverKind::Chord),
            ('1', _) => ShowScore,
            ('2', _) => ShowMix,
            ('3', _) => ShowExplore,
            ('4', _) => ShowRoom,
            ('5', _) => ShowDrumRoom,
            ('m', false) => AddMotif,
            _ => return None,
        });
    }
    // Popovers (Shift+letter). Shift+A..G are chord notes in input mode.
    if shift && !alt {
        let pop = match c {
            'k' => Some(PopoverKind::Key),
            'm' => Some(PopoverKind::Time),
            't' => Some(PopoverKind::Tempo),
            'x' => Some(PopoverKind::Expression),
            'p' => Some(PopoverKind::Technique),
            'o' => Some(PopoverKind::Ornament),
            'f' if !input_mode => Some(PopoverKind::Fingering),
            'd' if !input_mode => Some(PopoverKind::Dynamic),
            'c' if !input_mode => Some(PopoverKind::Clef),
            'b' if !input_mode => Some(PopoverKind::Barline),
            'r' if !input_mode => Some(PopoverKind::Ending),
            'i' => Some(PopoverKind::Instrument),
            _ => None,
        };
        if let Some(p) = pop {
            return Some(Popover(p));
        }
        if c == 'a' && !input_mode {
            return Some(Rehearsal);
        }
    }
    let note = "cdefgab".find(c);
    Some(match c {
        'n' => ToggleInput,
        _ if input_mode && note.is_some() => Note { step: note.unwrap() as i32, chord: shift },
        _ if note.is_some() && !shift => Pitch(note.unwrap() as i32),
        '1'..='7' => Duration(7 - (c as u8 - b'0')),
        // Longer than a whole note: 8 a breve, 9 a longa.
        '8' => Duration(7),
        '9' => Duration(8),
        '.' => Dots,
        ';' => Popover(PopoverKind::Tuplet),
        ':' if input_mode => TupletOff,
        '/' if input_mode => GraceInput(true),
        '?' if input_mode => GraceInput(false),
        'r' | ',' if input_mode => Rest,
        'r' => Repeat,
        's' => Slur,
        'h' => Hairpin { crescendo: !shift },
        'q' => ChordMode,
        'x' => Flip,
        't' => Tie,
        'v' => Voice,
        '-' => Accidental(-1),
        '=' | '+' => Accidental(1),
        '0' => Accidental(0),
        '[' => Articulation(art::STACCATO),
        '\'' => Articulation(art::ACCENT),
        ']' => Articulation(art::TENUTO),
        '\\' => Articulation(art::MARCATO),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn k(c: &str) -> Key {
        Key::Character(c.into())
    }
    #[test]
    fn keyboard_map() {
        let none = Modifiers::empty();
        assert_eq!(map(&k("c"), none, true), Some(Action::Note { step: 0, chord: false }));
        assert_eq!(map(&k("c"), Modifiers::SHIFT, true), Some(Action::Note { step: 0, chord: true }));
        assert_eq!(map(&k("c"), Modifiers::SHIFT, false), Some(Action::Popover(PopoverKind::Clef)));
        assert_eq!(map(&k("c"), none, false), Some(Action::Pitch(0)));
        assert_eq!(map(&Key::Named(Named::ArrowRight), Modifiers::ALT, false), Some(Action::Nudge(1)));
        assert_eq!(map(&Key::Named(Named::ArrowLeft), Modifiers::ALT, true), Some(Action::Nudge(-1)));
        assert_eq!(map(&k("]"), Modifiers::ALT, false), Some(Action::GridStep(1)));
        assert_eq!(map(&k("5"), none, false), Some(Action::Duration(2))); // quarter
        assert_eq!(map(&k("8"), none, true), Some(Action::Duration(7))); // breve
        assert_eq!(map(&k("9"), none, true), Some(Action::Duration(8))); // longa
        assert_eq!(map(&k("r"), none, true), Some(Action::Rest));
        assert_eq!(map(&k("r"), none, false), Some(Action::Repeat));
        assert_eq!(map(&k("z"), Modifiers::CTRL, false), Some(Action::Undo));
        assert_eq!(map(&k("z"), Modifiers::CTRL | Modifiers::SHIFT, false), Some(Action::Redo));
        assert_eq!(map(&Key::Named(Named::ArrowUp), Modifiers::ALT, false), Some(Action::Staff(-1)));
        assert_eq!(map(&Key::Named(Named::ArrowUp), Modifiers::ALT, true), Some(Action::CaretStaff(-1)));
        assert_eq!(map(&Key::Named(Named::ArrowRight), none, false), Some(Action::Step { dir: 1, bar: false }));
        assert_eq!(map(&Key::Named(Named::ArrowLeft), Modifiers::CTRL, false), Some(Action::Step { dir: -1, bar: true }));
        assert_eq!(map(&Key::Named(Named::ArrowRight), Modifiers::SHIFT, false), Some(Action::Extend(1)));
        assert_eq!(map(&Key::Named(Named::ArrowRight), none, true), Some(Action::CaretBy(1)));
        assert_eq!(map(&Key::Named(Named::ArrowLeft), Modifiers::CTRL, true), Some(Action::CaretBar(-1)));
        assert_eq!(map(&Key::Named(Named::Home), none, true), Some(Action::CaretBarEdge { end: false }));
        assert_eq!(map(&Key::Named(Named::End), none, false), Some(Action::Edge { last: true }));
        assert_eq!(map(&Key::Named(Named::ArrowUp), Modifiers::CTRL, false), Some(Action::Transpose(7)));
        assert_eq!(map(&Key::Named(Named::Backspace), Modifiers::CTRL | Modifiers::SHIFT, false), Some(Action::DeleteBars));
        assert_eq!(map(&k("h"), Modifiers::SHIFT, false), Some(Action::Hairpin { crescendo: false }));
        assert_eq!(map(&Key::Named(Named::Space), none, true), Some(Action::PlayStop));
        assert_eq!(map(&k("2"), Modifiers::CTRL, false), Some(Action::ShowMix));
        assert_eq!(map(&k("l"), Modifiers::CTRL, false), Some(Action::Lyrics(1)));
        assert_eq!(map(&k("k"), Modifiers::CTRL, false), Some(Action::Popover(PopoverKind::Chord)));
        assert_eq!(map(&k("x"), none, false), Some(Action::Flip));
        assert_eq!(map(&k("2"), Modifiers::CTRL | Modifiers::ALT, false), Some(Action::MoveToVoice(2)));
        assert_eq!(map(&Key::Named(Named::F9), none, true), Some(Action::Keypad));
        assert_eq!(map(&k("s"), Modifiers::CTRL | Modifiers::ALT, false), Some(Action::SwapVoices(1, 2)));
    }
}
