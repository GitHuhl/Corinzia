//! The motif bank: taken from the score, named and described, kept,
//! shown, heard and removed.

use super::*;
use corinzia_model::motif::Role;

#[test]
fn a_passage_on_one_staff_becomes_a_motif() {
    let mut a = app(View::Page);
    let mm = Message::Motif;
    // Two bars of the first staff.
    a.editor.select_bar(0, Frac::ZERO, false);
    a.editor.select_bar(0, Frac::int(1), true);
    let _ = a.update(Message::Act(Action::AddMotif));
    let d = a.dialogs.motif.as_ref().expect("the card asks what it is");
    assert!(d.new && !d.draft.notes.is_empty() && d.draft.roles.is_empty());
    assert!(d.name.contains("bars 1–2"), "{}", d.name);
    assert!(d.facts.iter().any(|f| f.0 == "Range"));
    // Named, a melody and a call, tagged.
    let _ = a.update(mm(MotifMsg::Name("Opening call".into())));
    let _ = a.update(mm(MotifMsg::Role(Role::Melody)));
    let _ = a.update(mm(MotifMsg::Role(Role::Call)));
    let _ = a.update(mm(MotifMsg::Tags("lyrical, rising ,".into())));
    let _ = a.update(mm(MotifMsg::Save));
    assert!(a.dialogs.motif.is_none());
    let bank = &a.editor.project.motifs;
    assert_eq!(bank.len(), 1);
    let m = &bank[0];
    assert_eq!((m.name.as_str(), m.roles.clone(), m.tags.clone()), ("Opening call", vec![Role::Melody, Role::Call], vec!["lyrical".to_string(), "rising".to_string()]));
    assert_eq!(m.source.as_ref().map(|s| (s.lane, s.bars)), Some((0, (1, 2))));
    let id = m.id;
    // One undo step, and back.
    let _ = a.update(Message::Act(Action::Undo));
    assert!(a.editor.project.motifs.is_empty());
    let _ = a.update(Message::Act(Action::Redo));
    assert_eq!(a.editor.project.motifs.len(), 1);
    // Edited: renamed, a role dropped.
    let _ = a.update(Message::Act(Action::EditMotif(id)));
    assert!(!a.dialogs.motif.as_ref().unwrap().new);
    let _ = a.update(mm(MotifMsg::Name("Call".into())));
    let _ = a.update(mm(MotifMsg::Role(Role::Melody)));
    let _ = a.update(mm(MotifMsg::Save));
    assert_eq!((a.editor.project.motifs[0].name.as_str(), a.editor.project.motifs[0].roles.clone()), ("Call", vec![Role::Call]));
    // Shown: its passage selected in the score.
    a.editor.clear_selection();
    let _ = a.update(Message::Act(Action::ShowExplore));
    let _ = a.update(Message::Act(Action::ShowMotif(id)));
    assert_eq!(a.tab, Tab::Score);
    let r = a.editor.range.unwrap();
    assert_eq!((r.lane_from, r.lane_to, r.from, r.to), (0, 0, Frac::ZERO, Frac::int(2)));
    // Heard on its instrument.
    let _ = a.update(Message::Act(Action::AuditionMotif(id)));
    render(&mut a, 4800);
    assert!(a.playback.is_playing());
    let _ = a.update(Message::Act(Action::PlayStop));
    // Deleted from its card.
    let _ = a.update(Message::Act(Action::EditMotif(id)));
    let _ = a.update(mm(MotifMsg::Delete));
    assert!(a.editor.project.motifs.is_empty());
}

#[test]
fn a_motif_needs_one_staff_and_a_name() {
    let mut a = app(View::Page);
    // Nothing selected, or two staves: refused with a reason.
    a.editor.clear_selection();
    let _ = a.update(Message::Act(Action::AddMotif));
    assert!(a.dialogs.motif.is_none() && a.editor.status.contains("one staff"), "{}", a.editor.status);
    a.editor.select_bar(0, Frac::ZERO, false);
    a.editor.select_bar(1, Frac::ZERO, true);
    let _ = a.update(Message::Act(Action::AddMotif));
    assert!(a.dialogs.motif.is_none() && a.editor.status.contains("one staff"));
    // An unnamed motif is not filed.
    a.editor.select_bar(0, Frac::ZERO, false);
    let _ = a.update(Message::Act(Action::AddMotif));
    let _ = a.update(Message::Motif(MotifMsg::Name("  ".into())));
    let _ = a.update(Message::Motif(MotifMsg::Save));
    assert!(a.dialogs.motif.as_ref().is_some_and(|d| d.error.is_some()));
    assert!(a.editor.project.motifs.is_empty());
    // The keys: Ctrl+M adds, Ctrl+3 shows Explore.
    let ctrl = |c: &str| keys::map(&iced::keyboard::Key::Character(c.into()), iced::keyboard::Modifiers::CTRL, false);
    assert_eq!((ctrl("m"), ctrl("3")), (Some(Action::AddMotif), Some(Action::ShowExplore)));
}

/// Playing along: a motif of the bank on the cello, started by the first
/// chord played, follows the chords (the notes sent are the chord's), in
/// tempo on the engine's clock, and stops clean.
#[test]
fn playing_along_follows_the_chords_played() {
    use corinzia_model::motif::{Motif, MotifNote};
    let mut a = app(View::Page);
    // C3 E3 G3 E3, quarters: an arpeggio.
    let notes = [(0, 2), (2, 2), (4, 2), (2, 2)]
        .iter()
        .enumerate()
        .map(|(i, &(step, octave))| MotifNote { start: (i as i64, 4), duration: (1, 4), step, alter: 0, octave: octave + 1, voice: 1, arts: 0, tie: false, dynamic: None })
        .collect();
    a.editor.project.motifs.push(Motif { id: 900, name: "Arpeggio".into(), notes, length: (1, 1), meter: (4, 4), fifths: 0, minor: false, bpm: 120.0, source: None, roles: vec![Role::Arpeggio], tags: vec![], comment: String::new() });
    let cello = a.editor.project.tracks.iter().find(|t| t.name == "Cello").unwrap().id;
    let _ = a.update(Message::Along(along::AlongMsg::AddPart));
    assert_eq!(a.along.parts.len(), 1);
    let _ = a.update(Message::Along(along::AlongMsg::Track(0, "Cello".into())));
    assert_eq!(a.along.parts[0].track, cello);
    let _ = a.update(Message::Along(along::AlongMsg::Toggle));
    assert!(a.along.on);
    // Nothing before a chord.
    render(&mut a, 4800);
    a.along_tick();
    assert!(a.along.sent.is_empty(), "waits for a chord");
    // A C chord: heard, and the arpeggio starts on C.
    for k in [48u8, 64, 67] {
        a.along_key(k, Some(90));
    }
    assert_eq!(a.along.chord_label().map(|c| c.0), Some("C".into()));
    let mut level = 0.0f32;
    for _ in 0..30 {
        a.along_tick();
        level = level.max(render(&mut a, 1024));
    }
    let pcs = |a: &App| a.along.sent.iter().map(|s| s.4 % 12).collect::<Vec<_>>();
    assert!(!a.along.sent.is_empty() && pcs(&a).iter().all(|pc| [0, 4, 7].contains(pc)), "C's tones: {:?}", pcs(&a));
    assert!(a.along.sent.iter().all(|s| s.2 == cello));
    assert!(level > 0.0, "the cello plays");
    // Notes a quarter apart at 100: 0.6 s.
    let ons: Vec<u64> = a.along.sent.iter().map(|s| s.0).collect();
    if ons.len() > 1 {
        assert_eq!(ons[1] - ons[0], (0.6 * a.playback.sample_rate) as u64);
    }
    // F A C: the notes sent from now are F's.
    for k in [48u8, 64, 67] {
        a.along_key(k, None);
    }
    for k in [53u8, 65, 69, 72] {
        a.along_key(k, Some(90));
    }
    for _ in 0..12 {
        a.along_tick();
        render(&mut a, 1024);
    }
    assert_eq!(a.along.chord_label().map(|c| c.0), Some("F".into()));
    a.along.sent.clear();
    for _ in 0..40 {
        a.along_tick();
        render(&mut a, 1024);
    }
    assert!(!a.along.sent.is_empty() && pcs(&a).iter().all(|pc| [5, 9, 0].contains(pc)), "F's tones: {:?}", pcs(&a));
    // Stopped: nothing more sent.
    let _ = a.update(Message::Along(along::AlongMsg::Toggle));
    assert!(!a.along.on && a.along.sent.is_empty());
    a.along_tick();
    assert!(a.along.sent.is_empty());
}

/// Writes a play-along to hear (run by hand: CORINZIA_DEMO=out.wav cargo
/// test --release -p corinzia-app write_play_along -- --ignored): the
/// Festival Prelude's pizzicato bass and viola eighths over D, G, A7, D.
#[test]
#[ignore]
fn write_play_along() {
    let Ok(path) = std::env::var("CORINZIA_DEMO") else { return };
    let mut a = App::new(crate::demo::orchestra(), None, View::Page, String::new());
    assert!(a.run_commands(["select bar 9-10 staff 13", "motif add \"Pizzicato bass\" as bass", "select bar 17 staff 12", "motif add \"Viola eighths\" as accompaniment", "along part 1", "along part 2", "along tempo 100", "along on"].map(String::from), true));
    let sr = a.playback.sample_rate;
    let mut out: Vec<f32> = Vec::new();
    let run = |a: &mut App, seconds: f64, out: &mut Vec<f32>| {
        let n = (seconds * sr / 512.0) as usize;
        for _ in 0..n {
            a.along_tick();
            let (l, _) = a.playback.offline.as_mut().unwrap().render_offline(512);
            out.extend(l);
        }
    };
    let bar = 4.0 * 60.0 / 100.0;
    for chord in [[50u8, 62, 66, 69], [43, 59, 62, 67], [45, 61, 64, 67], [50, 62, 66, 69]] {
        for &k in &chord {
            a.along_key(k, Some(90));
        }
        run(&mut a, 2.0 * bar - 0.05, &mut out);
        for &k in &chord {
            a.along_key(k, None);
        }
        run(&mut a, 0.05, &mut out);
    }
    a.along_stop();
    run(&mut a, 1.5, &mut out);
    let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
    let mut bytes = Vec::new();
    let data = (out.len() * 2) as u32;
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    for v in [1u16, 1] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    for v in [sr as u32, sr as u32 * 2] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    for v in [2u16, 16] {
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for x in out {
        bytes.extend_from_slice(&((x / peak * 0.7 * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}
