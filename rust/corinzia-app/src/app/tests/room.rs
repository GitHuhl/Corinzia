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
    for (k, (m, _)) in mics.iter().enumerate() {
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

/// Soloing a tree microphone's channel: the ensemble heard through it
/// alone (the instruments still play into the room; their direct
/// microphones silent).
#[test]
fn a_tree_microphone_solos_with_the_ensemble_in_it() {
    let mut a = App::new(crate::demo::demo(3).unwrap().0, None, View::Page, String::new());
    let tree_l = a.editor.project.room.as_ref().unwrap().mics[0];
    a.editor.project.buses.iter_mut().find(|b| b.id == tree_l).unwrap().solo = true;
    let tracks = corinzia_audio::snapshot::mix(&a.editor.project);
    assert!(tracks.iter().all(|t| t.3 && !t.4), "every instrument heard in the room, its direct microphone not: {tracks:?}");
    let buses = corinzia_audio::snapshot::bus_mix(&a.editor.project);
    let heard: Vec<bool> = a.editor.project.room.as_ref().unwrap().mics.iter().map(|m| buses.iter().find(|b| b.0 == *m).unwrap().3).collect();
    assert_eq!(heard, [true, false, false], "Tree L alone");
    // An instrument soloed: on its direct microphone and in the room.
    a.editor.project.buses.iter_mut().for_each(|b| b.solo = false);
    a.editor.project.tracks[0].solo = true;
    let tracks = corinzia_audio::snapshot::mix(&a.editor.project);
    assert!(tracks[0].3 && tracks[0].4 && !tracks[1].3);
    let buses = corinzia_audio::snapshot::bus_mix(&a.editor.project);
    assert!(a.editor.project.room.as_ref().unwrap().mics.iter().all(|m| buses.iter().find(|b| b.0 == *m).unwrap().3));
}

/// A dynamic dragged to another note goes there (and the selection with
/// it); a lyric too, swapping with the one it lands on; both drawn in the
/// selection's colour when selected (lyrics are text).
#[test]
fn dynamics_and_lyrics_are_dragged_to_other_notes() {
    use corinzia_score::score::ids;
    let mut a = App::new(crate::demo::demo(1).unwrap().0, None, View::Page, String::new());
    a.sync();
    let evs = a.editor.project.movements[0].lanes[0].voices[0].events.clone();
    let notes: Vec<_> = evs.iter().filter(|e| !e.heads.is_empty()).cloned().collect();
    let (first, third) = (notes[0].clone(), notes[2].clone());
    // The first note's dynamic, dropped on the third.
    a.editor.select(Some(ids::dynamic(first.id)));
    let at = score_view::StaffPoint { page: 0, part: 0, quarter: quarters(third.start), step_below_top: 4 };
    let _ = a.update(Message::Canvas(ViewEvent::MarkDrop { id: ids::dynamic(first.id), at }));
    let ev = |a: &App, id| a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| e.id == id).unwrap().clone();
    assert_eq!(ev(&a, third.id).dynamic, first.dynamic);
    assert_eq!(ev(&a, first.id).dynamic, third.dynamic, "swapped (none there: none left)");
    assert_eq!(a.editor.selection, Some(ids::dynamic(third.id)));
    assert_eq!(a.editor.undo_label(), Some("Move dynamic"));
    // Its verse-1 lyric, onto the third note: they swap.
    let (l1, l3) = (first.lyrics.iter().find(|l| l.verse == 1).unwrap().text.clone(), third.lyrics.iter().find(|l| l.verse == 1).unwrap().text.clone());
    let _ = a.update(Message::Canvas(ViewEvent::MarkDrop { id: ids::lyric(first.id, 1), at }));
    let text = |a: &App, id| ev(a, id).lyrics.iter().find(|l| l.verse == 1).unwrap().text.clone();
    assert_eq!((text(&a, first.id), text(&a, third.id)), (l3, l1.clone()));
    // Selected: in the selection's set, drawn in its colour.
    a.sync();
    assert!(a.score.selected.contains(&ids::lyric(third.id, 1)));
}

/// "p<f", "<>" and the like in the dynamics popover: dynamics and the
/// hairpins they look like.
#[test]
fn hairpins_are_typed_as_they_look() {
    use corinzia_score::score::span;
    let shape = corinzia_edit::names::parse_dynamic_shape("p<f").unwrap().unwrap();
    assert_eq!((shape.start.is_some(), shape.hairpins.clone(), shape.end.is_some()), (true, vec![true], true));
    assert_eq!(corinzia_edit::names::parse_dynamic_shape("<>").unwrap().unwrap().hairpins, [true, false]);
    assert!(corinzia_edit::names::parse_dynamic_shape("mf").is_none());
    assert!(corinzia_edit::names::parse_dynamic_shape("q<f").unwrap().is_err());
    let mut a = App::new(crate::demo::demo(1).unwrap().0, None, View::Page, String::new());
    // Over the first four notes: p, a crescendo, f on the fourth.
    let notes: Vec<_> = a.editor.project.movements[0].lanes[0].voices[0].events.iter().filter(|e| !e.heads.is_empty()).cloned().collect();
    a.editor.range = Some(editor::Range { lane_from: 0, lane_to: 0, from: notes[0].start, to: notes[3].end() });
    a.editor.selection = None;
    a.editor.apply_popover(editor::PopoverKind::Dynamic, "p<f").unwrap();
    let evs = a.editor.project.movements[0].lanes[0].voices[0].events.clone();
    let ev = |id| evs.iter().find(|e| e.id == id).unwrap().clone();
    let p = corinzia_model::dynamic_index("p");
    let f = corinzia_model::dynamic_index("f");
    assert_eq!((ev(notes[0].id).dynamic, ev(notes[3].id).dynamic), (p, f));
    assert!(ev(notes[0].id).spans & span::CRESC_START != 0, "a crescendo from the first note");
    // A swell over the next four.
    a.editor.range = Some(editor::Range { lane_from: 0, lane_to: 0, from: notes[4].start, to: notes[7].end() });
    a.editor.selection = None;
    a.editor.apply_popover(editor::PopoverKind::Dynamic, "<>").unwrap();
    let evs = a.editor.project.movements[0].lanes[0].voices[0].events.clone();
    let spans: u16 = evs.iter().filter(|e| e.start >= notes[4].start && e.start < notes[7].end()).fold(0, |s, e| s | e.spans);
    assert!(spans & span::CRESC_START != 0 && spans & span::DIM_START != 0, "a crescendo, then a diminuendo");
}

/// A dynamic dropped on another staff stays where it was.
#[test]
fn a_dynamic_stays_on_its_staff() {
    use corinzia_score::score::ids;
    let mut a = App::new(crate::demo::demo(1).unwrap().0, None, View::Page, String::new());
    a.sync();
    let first = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| !e.heads.is_empty()).unwrap().clone();
    let other = a.editor.project.movements[0].lanes[1].voices[0].events.iter().find(|e| !e.heads.is_empty() && e.start > first.start).unwrap().clone();
    let at = score_view::StaffPoint { page: 0, part: 1, quarter: quarters(other.start), step_below_top: 4 };
    let _ = a.update(Message::Canvas(ViewEvent::MarkDrop { id: ids::dynamic(first.id), at }));
    let ev = |a: &App, li: usize, id| a.editor.project.movements[0].lanes[li].voices[0].events.iter().find(|e| e.id == id).unwrap().dynamic;
    assert_eq!((ev(&a, 0, first.id), ev(&a, 1, other.id)), (first.dynamic, other.dynamic));
    assert_eq!(a.editor.status, "A dynamic stays on its staff");
}

#[test]
fn players_moved_together_are_one_step_to_undo() {
    let p = crate::editor::instruments::new_project("Trio", "Violin, Viola, Cello", 2).unwrap();
    let mut a = App::new(p, None, View::Page, String::new());
    let ids: Vec<_> = a.editor.project.tracks.iter().filter(|t| !t.audio).take(3).map(|t| t.id).collect();
    let moves: Vec<_> = ids.iter().enumerate().map(|(k, id)| (*id, 3.0 + k as f64, 4.0)).collect();
    a.room(RoomMsg::Plan(RoomEvent::Seats(moves)));
    let room = a.editor.project.room.as_ref().unwrap();
    for (k, id) in ids.iter().enumerate() {
        let s = room.seats.iter().find(|s| s.track == *id).unwrap();
        assert_eq!((s.x, s.y), (3.0 + k as f64, 4.0));
    }
    assert_eq!(a.editor.undo_label(), Some("Move players"));
    a.editor.undo();
    assert!(a.editor.project.room.as_ref().unwrap().seats.is_empty(), "one undo puts them all back");
}

/// Microphones beyond the tree: each set adds its mics on channels of their
/// own (panned to their sides), heard in the plan; one dragged or aimed is
/// one undo step; removing its channel removes it; saved and loaded.
#[test]
fn outriggers_a_hall_pair_arrays_and_spots_join_the_tree() {
    use corinzia_model::MicSet;
    let mut a = App::new(crate::demo::demo(3).unwrap().0, None, View::Page, String::new());
    a.room(RoomMsg::AddMics(MicSet::Outriggers));
    a.room(RoomMsg::AddMics(MicSet::HallPair));
    a.room(RoomMsg::AddMics(MicSet::Blumlein));
    a.room(RoomMsg::AddMics(MicSet::SectionSpots));
    let room = a.editor.project.room.clone().unwrap();
    assert!(room.extra.len() >= 7, "{}", room.extra.len());
    let bus = |id| a.editor.project.buses.iter().find(|b| b.id == id).unwrap().clone();
    assert_eq!((bus(room.extra[0].bus).name.as_str(), bus(room.extra[0].bus).pan), ("Outrigger L", -1.0));
    assert!(room.extra[2].y > room.tree.1 + 2.0, "the hall pair behind the tree");
    let s = snap(&a);
    assert_eq!(s.room.as_ref().unwrap().1.len(), 3 + room.extra.len());
    assert!(s.nodes.iter().filter_map(|n| n.room.as_ref()).all(|p| p.taps.iter().any(|t| t.mic == 3)), "every player heard in the outrigger");
    // Moved, aimed: one step each.
    a.room(RoomMsg::Plan(RoomEvent::Mic { k: 2, x: 3.0, y: 20.0 }));
    a.room(RoomMsg::MicAim(2, 90.0));
    a.room(RoomMsg::MicAim(2, 100.0));
    a.room(RoomMsg::Released);
    let m = &a.editor.project.room.as_ref().unwrap().extra[2];
    assert_eq!((m.x, m.y, m.aim.to_degrees().round()), (3.0, 20.0, 100.0));
    a.editor.undo();
    assert_eq!(a.editor.project.room.as_ref().unwrap().extra[2].x, 3.0);
    // Removed with its channel.
    let gone = room.extra[0].bus;
    a.room(RoomMsg::RemoveMic(0));
    assert!(a.editor.project.buses.iter().all(|b| b.id != gone));
    assert_eq!(a.editor.project.room.as_ref().unwrap().extra.len(), room.extra.len() - 1);
    // Saved and loaded.
    let dir = std::env::temp_dir().join(format!("corinzia-mics-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("mics.project");
    corinzia_model::store::save(&a.editor.project, &path).unwrap();
    let back = corinzia_model::store::load(&path).unwrap();
    assert_eq!(back.room.unwrap().extra, a.editor.project.room.as_ref().unwrap().extra);
}

/// What the room costs at its busiest: the orchestral demo (its string
/// sections spread over their desks), every microphone the room can have
/// (32), blocks of 256 as a sound card asks; against the same with the
/// room off. Prints the time a second of audio takes, and the slowest block
/// against its deadline.
/// `cargo test --release -p corinzia-app room_at_full_load -- --ignored --nocapture`
#[test]
#[ignore]
fn room_at_full_load() {
    use corinzia_audio::{engine, pool::PluginPool, snapshot};
    let a = App::new(crate::demo::demo(0).unwrap().0, None, View::Page, String::new());
    let mut p = a.editor.project.clone();
    let mut room = p.room.clone().expect("a room");
    let (cx, cy) = room.tree;
    while 3 + room.extra.len() < corinzia_audio::room::MAX_MICS {
        let k = room.extra.len();
        let id = p.allocate_id();
        p.buses.push(corinzia_model::Bus { id, name: format!("Mic {k}"), inserts: vec![], gain_db: -20.0, pan: 0.0, mute: false, solo: false, output: None });
        room.extra.push(corinzia_model::Mic { name: format!("Mic {k}"), x: (cx - 7.0 + (k % 10) as f64 * 1.5).clamp(0.5, room.width - 0.5), y: (cy + (k / 10) as f64 * 3.0).min(room.depth - 0.5), height: 4.0, aim: 0.0, pattern: 0.5, bus: id });
    }
    p.room = Some(room.clone());
    let block = 256;
    let seconds = 8.0;
    let run = |p: &corinzia_model::Project| {
        let mut pool = PluginPool::new(48_000.0, block as u32);
        let (mut ui, mut eng) = engine::new(48_000.0, block as u32);
        ui.swap(snapshot::build_from_pool(p, 48_000.0, 1, &[0], &mut pool));
        ui.play();
        let (mut l, mut r) = (vec![0.0f32; block], vec![0.0f32; block]);
        let mut worst = 0.0f64;
        let t = std::time::Instant::now();
        for _ in 0..(48_000.0 * seconds) as usize / block {
            let b = std::time::Instant::now();
            eng.process(&mut l, &mut r);
            worst = worst.max(b.elapsed().as_secs_f64());
        }
        (t.elapsed().as_secs_f64() * 1000.0 / seconds, worst * 1000.0)
    };
    let s = snapshot::build_from_pool(&p, 48_000.0, 1, &[0], &mut PluginPool::new(48_000.0, block as u32));
    let spread: usize = s.nodes.iter().filter_map(|n| n.room.as_ref()).map(|r| r.spread.len()).sum();
    let paths: usize = s.nodes.iter().filter_map(|n| n.room.as_ref()).map(|r| r.taps.len() + r.spread.iter().map(|t| t.len()).sum::<usize>()).sum();
    let (with, worst) = run(&p);
    let mut dry = p.clone();
    dry.room.as_mut().unwrap().on = false;
    let (without, worst_dry) = run(&dry);
    let deadline = block as f64 / 48.0;
    println!("{} tracks, {} microphones, {spread} desk sources, {paths} paths", p.tracks.len(), corinzia_audio::room::all(&room).len());
    println!("room on:  {with:.0} ms a second, slowest block {worst:.2} ms of {deadline:.2}");
    println!("room off: {without:.0} ms a second, slowest block {worst_dry:.2} ms");
    println!("the room: {:.0} ms a second", with - without);
}

/// A choir is heard at the tree like any ensemble: its voices (sung
/// phrases rendered ahead, played as clips) are placed in the room, and a
/// tree microphone soloed carries them, as it does with every section's
/// direct microphone muted.
#[test]
fn singers_are_heard_at_the_tree() {
    use corinzia_audio::{engine, pool::PluginPool, snapshot};
    let a = App::new(crate::demo::demo(1).unwrap().0, None, View::Page, String::new());
    let room = a.editor.project.room.clone().unwrap();
    // (The tree's left microphone.)
    {
        let tree = room.mics[0];
        let mut p = a.editor.project.clone();
        p.instruments.iter_mut().for_each(|i| i.players = Some(1));
        // Its first two notes a voice: singing the whole hymn is slow.
        for l in p.movements.iter_mut().flat_map(|m| m.lanes.iter_mut()) {
            l.lines.clear();
            for v in l.voices.iter_mut() {
                v.events = std::sync::Arc::new(v.events.iter().take(2).cloned().collect());
                v.tuplets.clear();
            }
        }
        p.buses.iter_mut().find(|b| b.id == tree).unwrap().solo = true;
        p.tracks.iter_mut().for_each(|t| t.mute = true);
        let mut pool = PluginPool::new(48_000.0, 256);
        let s = snapshot::build_from_pool(&p, 48_000.0, 1, &[0], &mut pool);
        assert!(s.nodes.iter().all(|n| n.room.is_some()), "every voice placed in the room");
        let (mut ui, mut eng) = engine::new(48_000.0, 256);
        ui.swap(s);
        ui.play();
        let (mut l, mut r) = (vec![0.0f32; 256], vec![0.0f32; 256]);
        let mut energy = 0.0f64;
        for _ in 0..48_000 / 256 {
            eng.process(&mut l, &mut r);
            energy += l.iter().chain(&r).map(|x| (*x as f64).powi(2)).sum::<f64>();
        }
        assert!(energy > 1e-3, "the choir heard through tree microphone {tree:?}: {energy}");
    }
}
