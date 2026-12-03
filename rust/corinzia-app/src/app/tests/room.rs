use super::*;
use crate::app::RoomMsg;
use crate::room_view::RoomEvent;

fn snap(a: &App) -> corinzia_audio::snapshot::Snapshot {
    corinzia_audio::snapshot::build_from_pool(&a.editor.project, 48_000.0, 1, &[0], &mut corinzia_audio::pool::PluginPool::new(48_000.0, 256))
}

/// Every project is a recording session: a room, its tree's three
/// microphones each a channel of the mixer (once), every instrument placed
/// in it and still on its own (direct) channel. A player dragged moves (one
/// undo step); another kind of room keeps the seats and microphones.
#[test]
fn every_project_is_a_session_with_a_room_and_its_tree() {
    let mut a = App::new(crate::demo::demo(3).unwrap().0, None, View::Page, String::new());
    let room = a.editor.project.room.clone().expect("a room from the start");
    assert_eq!(room.width, corinzia_model::Room::KINDS[1].1, "a quartet: a chamber hall");
    let names: Vec<String> = room.mics.iter().map(|m| a.editor.project.buses.iter().find(|b| b.id == *m).unwrap().name.clone()).collect();
    assert_eq!(names, ["Tree L", "Tree C", "Tree R"]);
    assert_eq!(a.editor.project.buses.iter().filter(|b| b.name.starts_with("Tree")).count(), 3, "one channel per microphone");
    assert!(!a.editor.can_undo(), "part of opening it, not an edit");
    let _ = a.act(Action::ShowRoom);
    assert_eq!(a.tab, Tab::Room);
    // The plan: every instrument placed, its own output kept (its direct
    // microphone).
    let s = snap(&a);
    let (_, mics) = s.room.as_ref().expect("the room heard");
    for (k, m) in mics.iter().enumerate() {
        assert_eq!(s.buses[*m as usize].id, room.mics[k]);
    }
    assert_eq!(s.nodes.iter().filter(|n| n.room.is_some()).count(), a.editor.project.tracks.iter().filter(|t| !t.audio).count());
    assert!(s.nodes.iter().all(|n| n.out.is_none()), "each instrument still to the master");
    // The first violin, dragged to the left wall: heard first, and louder,
    // in the left microphone. (A spaced pair places by time more than by
    // level.)
    let violin = a.editor.project.tracks[0].id;
    a.room(RoomMsg::Plan(RoomEvent::Seat { track: violin, x: 1.0, y: room.tree.1 - 4.0 }));
    assert_eq!(a.editor.project.room.as_ref().unwrap().seats.len(), 1);
    assert_eq!(a.editor.undo_label(), Some("Move player"));
    let p = snap(&a).nodes.iter().find(|n| n.track == violin).unwrap().room.clone().unwrap();
    let e = |m: u8| p.taps.iter().filter(|t| t.mic == m).map(|t| t.gain * t.gain).sum::<f32>();
    assert!(e(0) > 1.15 * e(2), "{} {}", e(0), e(2));
    let first = |m: u8| p.taps.iter().filter(|t| t.mic == m).map(|t| t.delay).min().unwrap();
    assert!(first(2) > first(0) + 48, "the right microphone hears it over a millisecond later");
    a.editor.undo();
    assert!(a.editor.project.room.as_ref().unwrap().seats.is_empty());
    a.editor.redo();
    // Another kind: the seats and microphones stay; no more microphones.
    let buses = a.editor.project.buses.len();
    a.room(RoomMsg::Kind(3));
    let church = a.editor.project.room.clone().unwrap();
    assert_eq!((church.mics, church.seats.len()), (room.mics, 1));
    assert_eq!(a.editor.project.buses.len(), buses);
    // Its reverberation time slid: one undo step for the drag.
    a.room(RoomMsg::Reverb(2.5));
    a.room(RoomMsg::Reverb(3.0));
    a.room(RoomMsg::Released);
    assert_eq!(a.editor.project.room.as_ref().unwrap().reverb_time, 3.0);
    a.editor.undo();
    assert_eq!(a.editor.project.room.as_ref().unwrap().reverb_time, church.reverb_time);
    // A microphone's bus removed by hand comes back when the project opens.
    let gone = room.mics[1];
    a.editor.remove_bus(gone);
    let b = App::new(a.editor.project.clone(), None, View::Page, String::new());
    let mics = b.editor.project.room.as_ref().unwrap().mics;
    assert!(mics.iter().all(|m| b.editor.project.buses.iter().any(|x| x.id == *m)));
}

/// The orchestra demo sits in a concert hall, its sections where an
/// orchestra sits, with no reverb on the master: the room is the ambience.
#[test]
fn the_orchestra_is_seated_by_the_chart_in_a_hall_without_a_master_reverb() {
    let a = App::new(crate::demo::orchestra(), None, View::Page, String::new());
    let p = &a.editor.project;
    let master: Vec<&str> = p.master.inserts.iter().filter_map(|n| p.node(*n)).map(|n| n.plugin_id.as_str()).collect();
    assert!(!master.contains(&"org.corinzia.reverb"), "{master:?}");
    let room = p.room.as_ref().expect("a hall");
    assert_eq!(room.width, corinzia_model::Room::KINDS[2].1, "an orchestra: a concert hall");
    // Seated by the chart, none by hand.
    assert!(room.seats.is_empty());
    let seats = room.seats_in(p);
    assert_eq!(seats.len(), p.tracks.len());
    let seat = |name: &str| {
        let t = p.tracks.iter().find(|t| t.name == name).unwrap().id;
        seats.iter().find(|s| s.0 == t).unwrap().1
    };
    // Strings in front of the woodwinds, them in front of the brass, the
    // timpani at the back; first violins at the left, then the seconds,
    // violas and cellos to the right, basses behind the cellos; flutes
    // before clarinets; horns left of the trumpets. (Rows by the distance
    // from the podium; the stage is at y = 0.)
    let (x, y) = (|n: &str| seat(n).0, |n: &str| -seat(n).1);
    assert!(y("Violins I") < y("Flutes") && y("Flutes") < y("Clarinets") && y("Clarinets") < y("Trumpets") && y("Trumpets") < y("Timpani"));
    assert!(x("Violins I") < x("Violins II") && x("Violins II") < x("Violas") && x("Violas") < x("Cellos"));
    assert!(y("Basses") > y("Cellos") && x("Basses") > room.tree.0);
    assert!(x("Horns") < x("Trumpets") && x("Trumpets") < x("Trombones") && x("Trombones") < x("Tuba"));
    assert!(seats.iter().all(|s| s.1 .1 < room.tree.1), "everyone on the stage side of the tree");
    // No two sections on one spot.
    for (i, a) in seats.iter().enumerate() {
        for b in &seats[i + 1..] {
            let d = ((a.1 .0 - b.1 .0).powi(2) + (a.1 .1 - b.1 .1).powi(2)).sqrt();
            assert!(d > 1.0, "{} and {} {d:.2} m apart", p.track(a.0).unwrap().name, p.track(b.0).unwrap().name);
        }
    }
}

/// Direct microphones start 10 dB under the tree: a project's when it
/// gets its room (its balance kept), an instrument's added later; a saved
/// session's levels are kept.
#[test]
fn direct_microphones_start_ten_db_down() {
    let mut p = crate::demo::demo(3).unwrap().0;
    p.tracks[1].gain_db = -4.0;
    let a = App::new(p, None, View::Page, String::new());
    let gains: Vec<f64> = a.editor.project.tracks.iter().map(|t| t.gain_db).collect();
    assert_eq!(gains, [-10.0, -14.0, -10.0, -10.0]);
    // Opened again (it has its room now): as saved.
    let b = App::new(a.editor.project.clone(), None, View::Page, String::new());
    assert_eq!(b.editor.project.tracks.iter().map(|t| t.gain_db).collect::<Vec<_>>(), gains);
    // An instrument added: its direct microphone at -10 dB.
    let mut a = a;
    let before = a.editor.project.tracks.len();
    // (As the Players dialog does: everyone kept, a flautist added.)
    let ed = &a.editor;
    let mut slots: Vec<editor::PlayerSlot> = ed
        .project
        .players
        .iter()
        .map(|pl| {
            let names: Vec<String> = pl.instruments.iter().filter_map(|i| ed.project.instrument(*i)).map(|i| i.name.clone()).collect();
            editor::PlayerSlot::Keep { id: pl.id, instruments: crate::editor::instruments::parse_instrument_list(&names.join(", ")).unwrap() }
        })
        .collect();
    slots.push(editor::PlayerSlot::New { instruments: crate::editor::instruments::parse_instrument_list("Flute").unwrap() });
    a.editor.set_players(&slots).unwrap();
    assert_eq!(a.editor.project.tracks.len(), before + 1);
    assert_eq!(a.editor.project.tracks.last().unwrap().gain_db, -10.0);
}

/// Two players of one name (two sopranos): the part menu numbers them, so
/// each part can be chosen, and each shows its own staff's lyrics.
#[test]
fn same_named_players_each_have_their_part() {
    let mut a = App::new(crate::demo::demo(1).unwrap().0, None, View::Page, String::new());
    // The altos renamed sopranos.
    let alto = a.editor.project.players[1].id;
    for i in a.editor.project.instruments.iter_mut().filter(|i| i.player == alto) {
        i.name = "Soprano".into();
    }
    a.editor.project.players[1].name = "Soprano".into();
    let entries = a.part_entries();
    let names: Vec<&str> = entries.iter().map(|e| e.0.as_str()).collect();
    assert_eq!(names[..3], ["Full score", "Soprano (1)", "Soprano (2)"]);
    // The second, chosen: its own part.
    let (_, second) = entries[2].clone();
    assert_eq!(second, Some(alto));
    let _ = a.update(Message::SetPart(second));
    a.sync();
    assert_eq!(a.score.part, Some(alto));
}
