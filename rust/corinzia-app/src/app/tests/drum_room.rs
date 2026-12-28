use super::*;
use crate::app::DrumMsg;
use crate::drum_view::DrumEvent;

fn snap(a: &App) -> corinzia_audio::snapshot::Snapshot {
    corinzia_audio::snapshot::build_from_pool(&a.editor.project, 48_000.0, 1, &[0], &mut corinzia_audio::pool::PluginPool::new(48_000.0, 256))
}

/// The quartet demo with its last player made a drum kit.
fn with_kit() -> (App, corinzia_model::Id) {
    let mut p = crate::demo::demo(3).unwrap().0;
    let i = p.instruments.last_mut().unwrap();
    i.kind = corinzia_model::catalog::kind("drum-set");
    let track = i.track.unwrap();
    (App::new(p, None, View::Page, String::new()), track)
}

/// The bossa nova demo opens with its kit in a drum room, miked, with
/// nothing to set up first.
#[test]
fn the_bossa_nova_kit_opens_in_its_drum_room() {
    let a = App::new(crate::demo::demo(4).unwrap().0, None, View::Page, String::new());
    let p = &a.editor.project;
    assert!(!p.drum_kits().is_empty());
    let room = p.drum_room.as_ref().expect("a drum room");
    assert!(room.on);
    assert_eq!(room.mics.len(), 9);
    assert_eq!(p.in_drum_room(), p.drum_kits());
    assert!(!a.editor.modified, "not an edit");
}

/// Without a drum kit there is no Drum Room tab to go to.
#[test]
fn no_drum_room_without_a_drum_kit() {
    let mut a = App::new(crate::demo::demo(3).unwrap().0, None, View::Page, String::new());
    assert!(a.editor.project.drum_kits().is_empty());
    let _ = a.act(Action::ShowDrumRoom);
    assert_ne!(a.tab, Tab::DrumRoom);
}

/// A drum room chosen: the kit is recorded there through its own
/// microphones (each a channel), no longer in the main room; the close
/// microphones hear it drier than the room pair; it is saved; and off,
/// the kit is back in the main room.
#[test]
fn the_drum_kit_is_recorded_in_its_own_room() {
    let (mut a, kit) = with_kit();
    let _ = a.act(Action::ShowDrumRoom);
    assert_eq!(a.tab, Tab::DrumRoom);
    assert!(a.editor.project.drum_room.is_some(), "a kit opens in a drum room of its own");
    a.drum_room(DrumMsg::Kind(1));
    let room = a.editor.project.drum_room.clone().expect("a drum room");
    assert_eq!(a.editor.undo_label(), Some("Drum room"));
    let names: Vec<&str> = room.mics.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Kick", "Snare", "Hi-hat", "Rack tom", "Floor tom", "Overhead L", "Overhead R", "Room L", "Room R"]);
    for m in &room.mics {
        assert!(a.editor.project.buses.iter().any(|b| b.id == m.bus && b.name == m.name), "{} on a channel of its own", m.name);
    }
    // Out of the main room's seats; placed in the drum room.
    let main = a.editor.project.room.clone().unwrap();
    assert!(!main.seats_in(&a.editor.project).iter().any(|(t, _)| *t == kit));
    let s = snap(&a);
    let (_, mics) = s.drum_room.as_ref().expect("the drum room heard");
    assert_eq!(mics.len(), room.mics.len());
    let node = s.nodes.iter().find(|n| n.track == kit).unwrap();
    assert!(node.drum && node.room.is_some());
    assert!(s.nodes.iter().filter(|n| n.track != kit).all(|n| !n.drum));
    // The kick microphone: sooner and much louder than the room pair.
    let p = node.room.as_ref().unwrap();
    let first = |m: u8| p.taps.iter().filter(|t| t.mic == m).min_by_key(|t| t.delay).copied().unwrap();
    let (kick, room_l) = (first(0), first(7));
    assert!(kick.delay < room_l.delay && kick.gain > 4.0 * room_l.gain, "{kick:?} {room_l:?}");
    // The kit dragged: its microphones come along.
    let (x, y) = (room.kit.0 + 1.0, room.kit.1 + 0.5);
    a.drum_room(DrumMsg::Plan(DrumEvent::Kit { x, y }));
    let moved = a.editor.project.drum_room.clone().unwrap();
    assert_eq!(moved.kit, (x, y));
    assert!((moved.mics[0].x - room.mics[0].x - 1.0).abs() < 1e-9);
    // Saved and opened again.
    let path = std::env::temp_dir().join(format!("corinzia-drum-room-{}.corinzia", std::process::id()));
    corinzia_model::store::save(&a.editor.project, &path).unwrap();
    let back = corinzia_model::store::load(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(back.drum_room, a.editor.project.drum_room);
    // Off: the kit in the main room again.
    a.drum_room(DrumMsg::On(false));
    let s = snap(&a);
    assert!(s.drum_room.is_none());
    let node = s.nodes.iter().find(|n| n.track == kit).unwrap();
    assert!(!node.drum && node.room.is_some());
}
