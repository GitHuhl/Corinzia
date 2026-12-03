//! The keyboard shortcut overview (F1).

use crate::app::*;
use crate::keys::Action;
use crate::{panels, theme};
use iced::widget::{button, column, container, row, text};
use iced::Element;

/// The keyboard shortcut overview (F1).
pub(crate) fn help_card() -> Element<'static, Message> {
    const SECTIONS: [(&str, &[(&str, &str)]); 5] = [
        (
            "Note input",
            &[
                ("N", "Note input on / off"),
                ("A – G", "Enter a note"),
                ("Shift+A – G", "In note input: add that note above the one just entered (a chord)"),
                ("Alt+2 – 8", "Add an interval above the chord's top note: Alt+3 a third, Alt+8 an octave (a triad: a note, Alt+3, Alt+3)"),
                ("Alt+Shift+2 – 8", "Add an interval below the chord's bottom note"),
                ("Shift+click", "In note input: add the note clicked to the chord there"),
                ("1 – 9", "64th … whole note; 8 a breve, 9 a longa"),
                (".", "Dot, double dot"),
                (";", "Tuplet: 3, 5, 5:4…   : ends it"),
                ("/  ?", "Grace notes (slashed, plain)"),
                ("R  ,", "Rest"),
                ("−  =  0", "Flat, sharp, natural"),
                ("T", "Tie"),
                ("V", "Next voice"),
                ("Ctrl+Alt+1–4", "Move the selection to a voice"),
                ("Ctrl+Alt+S", "Swap voices 1 and 2 in the passage"),
                ("Q", "Chord mode: letters add to the chord until Q again"),
                ("Backspace", "Delete the last note"),
            ],
        ),
        (
            "Moving around",
            &[
                ("← →", "Previous / next note"),
                ("Ctrl+← →", "Previous / next bar"),
                ("Shift+← →", "Extend the selection"),
                ("Home  End", "First / last note"),
                ("Alt+↑ ↓", "Staff above / below"),
                ("↑ ↓", "Transpose a step"),
                ("Ctrl+↑ ↓", "Transpose an octave"),
                ("Space", "Play / stop"),
                ("Alt+L  Alt+M", "Cycle on / off; metronome on / off"),
                ("Ctrl+= −", "Zoom in / out"),
                ("Ctrl+0", "Fit the page width"),
                ("Ctrl+T", "Transposed / concert pitch"),
                ("Ctrl+PgUp PgDn", "Previous / next movement"),
            ],
        ),
        (
            "Marks and text",
            &[
                ("[  '  ]  \\", "Staccato, accent, tenuto, marcato"),
                ("S", "Slur"),
                ("Click its curve", "Select a slur; drag an end to a note"),
                ("Shift+← →  Alt+← →", "Slur's end, start by a note"),
                ("X", "Flip a slur"),
                ("Double-click", "Retype a title, tempo, text, dynamic…"),
                ("H  Shift+H", "Crescendo, diminuendo"),
                ("Shift+K  M  T", "Key, time, tempo"),
                ("Shift+C", "Clef; 8va, 8vb, loco"),
                ("Shift+I", "Instrument change (a doubling)"),
                ("Ctrl+Shift+T", "Transpose: up M2, to Eb…"),
                ("Ctrl+F", "Select only: top, voice 2, above C5, F#…"),
                ("Enter  Ctrl+Enter", "System break, page break before the bar"),
                ("Ctrl+Shift+A", "Select similar"),
                ("Shift+B  R", "Barline; ending, segno, D.C.…"),
                ("Shift+X  P  O", "Expression, technique (ped), ornament"),
                ("Shift+D", "Dynamic: pp, mf, sfz, fp…"),
                ("Shift+F", "Fingering"),
                ("Shift+A", "Rehearsal mark"),
                ("Ctrl+L", "Lyrics"),
                ("Ctrl+K", "Chord symbols"),
            ],
        ),
        (
            "Editing and files",
            &[
                ("Ctrl+Z  Ctrl+Y", "Undo, redo"),
                ("Ctrl+C  X  V", "Copy, cut, paste"),
                ("Ctrl+A", "Select all"),
                ("Delete", "Delete the selection"),
                ("R", "Repeat the selection"),
                ("1 – 9  .", "Selection's duration, dots"),
                ("A – G", "Selection's pitch"),
                ("Alt+← →", "Move by the rhythmic grid"),
                ("Ctrl+B", "Insert a bar"),
                ("Ctrl+Shift+⌫", "Delete bars"),
                ("Ctrl+N  O  S", "New, open, save"),
                ("Ctrl+1  2  3", "Score, Mix, Explore"),
                ("F2  F3  F4", "Side panel: Notes, Structure, Motifs"),
                ("Ctrl+M", "The selection (one staff) into the motif bank"),
                ("F1", "This overview"),
                ("F9", "The floating keypad"),
            ],
        ),
        (
            "Byzantine chant",
            &[
                ("0 1 2 3 4 5", "Ison, oligon, kentima, +3, +4, +5"),
                ("A  E  Shift+E  C", "Apostrofos, elafron, −3, chamili"),
                ("Y  P  K", "Yporroi, petasti, kentimata"),
                ("Shift+K  Shift+I", "Kentimata under oligon; with ison"),
                (".  D", "Klasma; dipli, tripli"),
                ("G", "Gorgon, digorgon, trigorgon"),
                ("F", "Fthora on the neume's note"),
                ("M  Shift+M", "Martyria; the mode"),
                ("Space  Shift+D", "Sing from the caret; ison on / off"),
                ("Enter", "Line break"),
                ("Ctrl+L", "Syllables (space: next neume)"),
                ("Double-click", "Syllables from that neume"),
            ],
        ),
    ];
    let bold = iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT };
    let mut cols = row![].spacing(20);
    for (title, keys) in SECTIONS {
        let mut c = column![text(title.to_uppercase()).size(10).style(theme::faint)].spacing(5).width(200);
        for (k, what) in keys {
            c = c.push(row![text(*k).size(12).font(bold).style(theme::accent).width(92), text(*what).size(12)].spacing(8));
        }
        cols = cols.push(c);
    }
    let close = button(text("✕").size(12)).padding([1, 6]).style(theme::flat(false)).on_press(Message::Act(Action::Help));
    // The sections wrap onto a second row in a narrow window.
    // The sections wrap onto further rows in a narrow window, and scroll.
    let cols = iced::widget::scrollable(container(cols.wrap().vertical_spacing(18)).padding(iced::Padding { top: 0.0, right: 16.0, bottom: 0.0, left: 0.0 })).height(iced::Length::Fill);
    container(column![row![text("Keyboard shortcuts").size(16).font(bold), panels::spacer(), close], cols].spacing(14))
        .padding(20)
        .max_width(1180)
        .max_height(760)
        .style(theme::card)
        .into()
}
