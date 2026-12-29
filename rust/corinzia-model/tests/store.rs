use corinzia_model::store::{load, save};
use corinzia_model::*;
use corinzia_score::Frac;
use std::sync::Arc;

fn sample() -> Project {
    let mut p = Project { title: "Serenade".into(), composer: "Anon.".into(), sample_rate: 48000.0, next_id: 100, ..Default::default() };
    p.tracks.push(Track { id: 1, name: "Flute".into(), instrument_node: None, note_port: 0, output_bus: None, midi_channel: 0, gain_db: -3.0, pan: 0.0, mute: false, solo: false, inserts: vec![], sends: vec![], dynamics_cc: None, program: None, bank: None, techniques: vec![], color: None, folder: String::new(), audio: false, clips: vec![] });
    p.instruments.push(Instrument { capo: 0, id: 3, player: 2, name: "Flute".into(), engraver_name: "Fl.".into(), transposition: corinzia_model::Interval::default(), clef: "treble".into(), track: Some(1), drums: vec![], tuning: vec![], kind: None, players: None, lyrics: Default::default() });
    p.instruments[0].capo = 3;
    p.players.push(Player { id: 2, name: "Player 1".into(), instruments: vec![3] });
    let ev = |id, s, d, step, tie| Event { strings: vec![2],
        id,
        kind: EventKind::Note,
        start: s,
        duration: d,
        heads: vec![Head { id: id + 1, pitch: Pitch { step, alter: if step == 3 { 1 } else { 0 }, octave: 5 }, tie, velocity: 0 }],
        articulations: 1,
        dynamic: Some(5),
        spans: 4,
        lyrics: vec![Lyric { verse: 1, text: "Glo".into(), hyphen: true, extend: false }, Lyric { verse: 2, text: "Ah".into(), hyphen: false, extend: true }],
        graces: vec![Grace { id: id + 100, heads: vec![Head { id: id + 101, pitch: Pitch { step: 1, alter: 0, octave: 5 }, tie: false, velocity: 0 }], base: 16, slash: true, slur: true }],
        fingering: vec![3],
    };
    // Events across two storage chunks (chunk = 4 whole notes).
    let events = vec![ev(10, Frac::ZERO, Frac::new(1, 4), 0, true), ev(12, Frac::new(1, 4), Frac::new(3, 4), 3, false), ev(14, Frac::int(5), Frac::int(1), 4, false)];
    p.movements.push(Movement {
        id: 4,
        ordinal: 0,
        title: "I. Andante".into(),
        length: Frac::int(6),
        revision: 7,
        tempo: vec![Tempo { at: Frac::ZERO, bpm: 96.0, ramp: false, text: "Andante \"con moto\"".into(), hidden: false, mark_hidden: false }],
        meter: vec![Meter { at: Frac::ZERO, num: 4, den: 4, pickup: false, beams: [0; 8], hidden: false, common: true }, Meter { at: Frac::int(4), num: 7, den: 8, pickup: false, beams: [2, 2, 3, 0, 0, 0, 0, 0], hidden: true, common: false }],
        keys: vec![Key { at: Frac::ZERO, fifths: 1, minor: false }],
        barlines: vec![Barline { id: 20, at: Frac::int(2), kind: BarKind::RepeatEnd }],
        rehearsal: vec![RehearsalMark { id: 21, at: Frac::int(1) }],
        endings: vec![Ending { id: 22, from: Frac::int(1), to: Frac::int(2), passes: 1 }],
        navigation: vec![NavMark { id: 30, at: Frac::int(1), kind: Nav::Segno }, NavMark { id: 31, at: Frac::int(5), kind: Nav::DalSegno(NavTo::Coda) }],
        slurs: vec![],
        lanes: vec![Lane {
            player: 2,
            changes: vec![InstrumentChange { id: 23, at: Frac::ZERO, instrument: 3 }],
            clefs: vec![ClefChange { id: 24, at: Frac::int(3), clef: "bass".into() }],
            texts: vec![TextItem { id: 25, at: Frac::ZERO, text: "dolce".into(), kind: TextKind::Expression, shown: Shown::Parts }],
            chords: vec![ChordSymbol { id: 77, at: Frac::new(1, 4), text: "F♯m7♭5/E".into(), kind: SymbolKind::Fret }],
            lines: vec![LineSpan { id: 40, from: Frac::ZERO, to: Frac::int(1), kind: LineKind::Octave(1) }],
            voices: vec![Voice { id: 26, index: 1, events: Arc::new(events), tuplets: vec![Tuplet { start: Frac::int(5), length: Frac::new(1, 4), actual: 3, normal: 2 }] }], size: 1.0, ossia: false, division: 0, divisi: vec![] },
        // The same player's second staff (a grand staff): its own clef, pedal and voice.
        Lane {
            player: 2,
            changes: vec![InstrumentChange { id: 41, at: Frac::ZERO, instrument: 3 }],
            clefs: vec![ClefChange { id: 42, at: Frac::ZERO, clef: "bass".into() }],
            texts: vec![],
            chords: vec![],
            lines: vec![LineSpan { id: 43, from: Frac::ZERO, to: Frac::int(2), kind: LineKind::Pedal }],
            voices: vec![Voice { id: 44, index: 1, events: Arc::new(vec![]), tuplets: vec![] }], size: 1.0, ossia: false, division: 0, divisi: vec![] }], breaks: vec![], cross: vec![], automation: vec![], tweaks: vec![], frames: vec![], annotations: vec![],
    });
    p.instruments[0].drums = vec![DrumSound { name: "Snare drum".into(), position: Pitch { step: 0, alter: 0, octave: 5 }, key: 38, head: Notehead::X }];
    p.instruments[0].tuning = GUITAR_TUNING.to_vec();
    p.tracks[0].inserts = vec![500, 501];
    p.tracks[0].program = Some(40);
    p.tracks[0].bank = Some(129);
    p.tracks[0].sends = vec![SendLevel { bus: 60, gain_db: -6.0, pre: false }];
    p.tracks[0].output_bus = Some(60);
    p.buses = vec![Bus { id: 60, name: "Reverb".into(), inserts: vec![502], gain_db: -3.0, pan: 0.2, mute: false, solo: false, output: None }];
    p.master = Master { inserts: vec![503], gain_db: -1.5 };
    p.subtitle = "for flute".into();
    p.lyricist = "Words: N.N.".into();
    p.arranger = "arr. X".into();
    p.copyright = "© 2026".into();
    p.layout = Layout { page_width_mm: 215.9, page_height_mm: 279.4, landscape: true, staff_mm: 5.5, bars_per_system: 4, page_numbers: false, bar_numbers: BarNumbering::Every(5), bar_numbers_boxed: true, bar_numbers_below: true, header: "{title} · {part}".into(), footer: "{page}/{pages}".into(), title_page: true, music_font: "Leland".into(), text_font: "Campania".into(), text: { let mut t = TextStyles::default(); t.0[3] = TextStyle { scale: 1.25, italic: false, bold: true }; t }, ..Layout::default() };
    p.part_layout.spacing = 1.2;
    p.movements[0].cross = vec![(12, 1)];
    p.tracks[0].dynamics_cc = Some(11);
    p.tracks[0].techniques = vec![
        TechniqueSwitch { technique: "pizz.".into(), action: SwitchAction::Keyswitch(24) },
        TechniqueSwitch { technique: "staccato".into(), action: SwitchAction::Cc(32, 5) },
        TechniqueSwitch { technique: "con sord.".into(), action: SwitchAction::Channel(3) },
        TechniqueSwitch { technique: "arco".into(), action: SwitchAction::Program(40) },
    ];
    p.movements[0].automation = vec![
        AutoLane { id: 95, target: AutoTarget::Gain(1), points: vec![AutoPoint { at: Frac::ZERO, value: 0.0, hold: false }, AutoPoint { at: Frac::int(1), value: -12.0, hold: false }] },
        AutoLane { id: 96, target: AutoTarget::Param { node: 500, param: 2 }, points: vec![AutoPoint { at: Frac::new(1, 2), value: 0.25, hold: false }] },
    ];
    p.movements[0].breaks = vec![Break { id: 90, at: Frac::int(2), page: false, part: None }, Break { id: 91, at: Frac::int(4), page: true, part: Some(2) }];
    p
}

#[test]
fn save_and_load_round_trip() {
    let dir = std::env::temp_dir().join(format!("corinzia-model-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t.project");
    let _ = std::fs::remove_file(&path);
    let a = sample();
    save(&a, &path).unwrap();
    let b = load(&path).unwrap();
    assert_eq!((b.title.as_str(), b.composer.as_str(), b.next_id), ("Serenade", "Anon.", 100));
    assert_eq!(b.tracks[0].gain_db, -3.0);
    assert_eq!(b.instruments[0].track, Some(1));
    assert_eq!((b.subtitle.as_str(), b.lyricist.as_str(), b.arranger.as_str(), b.copyright.as_str()), ("for flute", "Words: N.N.", "arr. X", "© 2026"));
    assert_eq!(b.layout, a.layout);
    assert_eq!(b.part_layout, a.part_layout);
    assert_eq!(b.part_layout.staff_mm, 7.0);
    assert_eq!(b.movements[0].breaks, a.movements[0].breaks);
    assert_eq!(b.movements[0].cross, [(12, 1)]);
    assert_eq!(b.movements[0].automation, a.movements[0].automation);
    assert_eq!(b.tracks[0].dynamics_cc, Some(11));
    assert_eq!(b.tracks[0].techniques, a.tracks[0].techniques);
    assert_eq!(a.movements[0].automation[0].value_at(2.0), Some(-6.0), "halfway down");
    assert_eq!(b.movements[0].lanes[0].texts[0].shown, Shown::Parts);
    assert_eq!(b.instruments[0].drums, a.instruments[0].drums);
    assert_eq!(b.instruments[0].tuning, GUITAR_TUNING);
    assert_eq!((&b.tracks[0].inserts, &b.tracks[0].sends), (&a.tracks[0].inserts, &a.tracks[0].sends));
    assert_eq!((b.tracks[0].program, b.tracks[0].bank), (Some(40), Some(129)));
    assert_eq!(b.tracks[0].output_bus, Some(60), "a track into a bus stays there");
    assert_eq!((&b.buses, &b.master), (&a.buses, &a.master));
    let (ma, mb) = (&a.movements[0], &b.movements[0]);
    assert_eq!(mb.lanes[0].chords, ma.lanes[0].chords);
    assert_eq!(mb.lanes[0].voices[0].events[0].lyrics, ma.lanes[0].voices[0].events[0].lyrics);
    assert_eq!(mb.tempo, ma.tempo);
    assert_eq!(mb.meter, ma.meter);
    assert_eq!(mb.keys, ma.keys);
    assert_eq!(mb.barlines, ma.barlines);
    assert_eq!(mb.rehearsal, ma.rehearsal);
    assert_eq!(mb.endings, ma.endings);
    assert_eq!(mb.lanes[0].clefs, ma.lanes[0].clefs);
    assert_eq!(mb.lanes[0].texts, ma.lanes[0].texts);
    assert_eq!(mb.lanes[0].changes, ma.lanes[0].changes);
    assert_eq!(*mb.lanes[0].voices[0].events, *ma.lanes[0].voices[0].events);
    assert_eq!(mb.navigation, ma.navigation);
    assert_eq!(mb.lanes[0].voices[0].tuplets, ma.lanes[0].voices[0].tuplets);
    assert_eq!(*mb.lanes[0].voices[0].events[0].graces, *ma.lanes[0].voices[0].events[0].graces);
    assert_eq!(mb.lanes[0].voices[0].events[0].fingering, [3]);
    assert_eq!(mb.lanes[0].voices[0].events[0].strings, [2]);
    assert_eq!(b.instruments[0].capo, 3);
    // A player's two staves stay two, each with its own clef and lines.
    assert_eq!(mb.lanes.len(), 2);
    assert_eq!((mb.lanes[0].clefs.len(), mb.lanes[1].clefs[0].clef.as_str()), (1, "bass"));
    assert_eq!((mb.lanes[0].lines.clone(), mb.lanes[1].lines.clone()), (ma.lanes[0].lines.clone(), ma.lanes[1].lines.clone()));
    assert_eq!(mb.lanes[1].voices[0].id, 44);
    // Saving again after a change keeps everything consistent (no stale rows).
    let mut c = b.clone();
    c.movements[0].lanes[0].voices[0].events = Arc::new(vec![]);
    save(&c, &path).unwrap();
    assert!(load(&path).unwrap().movements[0].lanes[0].voices[0].events.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn notation_matches_the_model() {
    let p = sample();
    let s = corinzia_model::notation::score(&p, &p.movements[0]);
    assert_eq!(s.parts.len(), 2);
    assert!(s.parts[0].brace, "one player's two staves");
    assert_eq!(s.parts[0].name, "Flute");
    assert_eq!(s.parts[0].abbr, "Fl.");
    let e = &s.parts[0].voices[0].events[1];
    assert_eq!((e.pitches[0].step, e.pitches[0].alter, e.dynamic.as_deref()), (3, 1, Some("f")));
    assert_eq!(s.endings[0].numbers, vec![1]);
}

#[test]
fn audio_graph_round_trip() {
    let dir = std::env::temp_dir().join(format!("corinzia-model-graph-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("g.project");
    let _ = std::fs::remove_file(&path);
    let mut a = sample();
    a.nodes = vec![
        AudioNode { id: 500, kind: NodeKind::Plugin, name: "Sine".into(), bundle: "builtin:corinzia-sine".into(), plugin_id: "org.corinzia.sine".into(), bypassed: false },
        AudioNode { id: 501, kind: NodeKind::Master, name: "Master".into(), bundle: String::new(), plugin_id: String::new(), bypassed: false },
    ];
    a.edges = vec![AudioEdge { from: 500, from_port: 0, to: 501, to_port: 0, gain: 0.5 }];
    a.plugin_state.insert(500, std::sync::Arc::new(b"CZS1\0\0\0?".to_vec()));
    a.tracks[0].instrument_node = Some(500);
    save(&a, &path).unwrap();
    let b = load(&path).unwrap();
    assert_eq!(b.nodes, a.nodes);
    assert_eq!(b.edges, a.edges);
    assert_eq!(b.plugin_state.get(&500).map(|s| s.as_slice()), Some(&b"CZS1\0\0\0?"[..]));
    assert_eq!(b.tracks[0].instrument_node, Some(500));
    // Removing the plugin: node, edge and state go; the track falls back to the built-in sound.
    let mut c = b.clone();
    c.nodes.retain(|n| n.id != 500);
    c.edges.clear();
    c.plugin_state.clear();
    c.tracks[0].instrument_node = None;
    save(&c, &path).unwrap();
    let d = load(&path).unwrap();
    assert_eq!(d.nodes.len(), 1);
    assert!(d.edges.is_empty() && d.plugin_state.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}


#[test]
fn audio_tracks_and_clips_round_trip() {
    let dir = std::env::temp_dir().join(format!("corinzia-model-clips-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("c.project");
    let _ = std::fs::remove_file(&path);
    let mut a = sample();
    let mut clip = AudioClip::new(60, "Tape 1", "audio/rain.wav", 4, 12.5);
    (clip.offset, clip.length, clip.fade_in, clip.fade_out, clip.gain_db, clip.mute, clip.cue, clip.cue_line) = (0.25, 8.0, 0.1, 1.5, -4.0, true, Some(2), true);
    clip.warp = vec![WarpMarker { file: 1.0, played: 1.25 }, WarpMarker { file: 2.5, played: 2.5 }];
    clip.warp_mode = WarpMode::Varispeed;
    a.tracks.push(Track { id: 50, name: "Tape".into(), instrument_node: None, note_port: 0, output_bus: None, midi_channel: 0, gain_db: -2.0, pan: 0.5, mute: false, solo: false, inserts: vec![], sends: vec![], dynamics_cc: None, program: None, bank: None, techniques: vec![], color: None, folder: String::new(), audio: true, clips: vec![clip, AudioClip::new(61, "Tape 2", "/abs/b.flac", 4, 30.0)] });
    save(&a, &path).unwrap();
    let b = load(&path).unwrap();
    let t = b.tracks.iter().find(|t| t.id == 50).unwrap();
    assert!(t.audio && (t.gain_db, t.pan) == (-2.0, 0.5));
    assert_eq!(t.clips, a.tracks[1].clips);
    assert!(!b.tracks[0].audio && b.tracks[0].clips.is_empty());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn automation_targets_and_steps_round_trip() {
    let dir = std::env::temp_dir().join(format!("corinzia-model-auto-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("a.project");
    let _ = std::fs::remove_file(&path);
    let mut a = sample();
    let pts = vec![AutoPoint { at: Frac::ZERO, value: 1.0, hold: true }, AutoPoint { at: Frac::new(1, 2), value: 64.0, hold: false }];
    a.movements[0].automation = [AutoTarget::Gain(MASTER), AutoTarget::Send { track: 1, bus: 60 }, AutoTarget::Cc { track: 1, cc: 21 }, AutoTarget::PitchBend(1)]
        .into_iter()
        .enumerate()
        .map(|(i, target)| AutoLane { id: 80 + i as u64, target, points: pts.clone() })
        .collect();
    save(&a, &path).unwrap();
    let b = load(&path).unwrap();
    assert_eq!(b.movements[0].automation, a.movements[0].automation);
    // A held point keeps its value up to the next.
    let l = &b.movements[0].automation[0];
    assert_eq!((l.value_at(0.0), l.value_at(1.99), l.value_at(2.0)), (Some(1.0), Some(1.0), Some(64.0)));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn tweaks_round_trip() {
    let dir = std::env::temp_dir().join(format!("corinzia-model-tweaks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t.project");
    let _ = std::fs::remove_file(&path);
    let mut a = sample();
    a.movements[0].tweaks = vec![Tweak { head: 11, velocity: Some(0.3), shift: -0.0625, length: None }, Tweak { head: 13, velocity: None, shift: 0.0, length: Some(1.5) }];
    save(&a, &path).unwrap();
    assert_eq!(load(&path).unwrap().movements[0].tweaks, a.movements[0].tweaks);
    std::fs::remove_dir_all(&dir).ok();
}

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("corinzia-store-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("p.project")
}

#[test]
fn chants_round_trip() {
    let path = temp("chants");
    let mut p = sample();
    let mut c = corinzia_byz::demo();
    c.ison = false;
    c.mode = corinzia_byz::ModeKey::new(corinzia_byz::Echos::PlagalSecond);
    p.chants = vec![c.clone(), corinzia_byz::Chant::new("Empty", corinzia_byz::Echos::Varys)];
    save(&p, &path).unwrap();
    let back = load(&path).unwrap();
    assert_eq!(back.chants.len(), 2);
    assert_eq!(back.chants[0], c);
    assert_eq!(back.chants[1].title, "Empty");
    // Saved again without them: they are gone.
    save(&Project { chants: vec![], ..back }, &path).unwrap();
    assert!(load(&path).unwrap().chants.is_empty());
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn files_of_another_format_or_kind_are_refused_untouched() {
    use corinzia_model::store::{format_version, FORMAT_VERSION};
    let path = temp("versions");
    save(&sample(), &path).unwrap();
    assert_eq!(format_version(&path), Some(FORMAT_VERSION));
    let stamp = |v: i64| {
        let db = rusqlite::Connection::open(&path).unwrap();
        db.pragma_update(None, "user_version", v).unwrap();
    };
    stamp(FORMAT_VERSION + 1);
    let e = load(&path).unwrap_err().to_string();
    assert!(e.contains("newer Corinzia"), "{e}");
    assert!(save(&sample(), &path).is_err(), "not overwritten either");
    assert_eq!(format_version(&path), Some(FORMAT_VERSION + 1));
    stamp(1);
    let e = load(&path).unwrap_err().to_string();
    assert!(e.contains("early Corinzia preview"), "{e}");
    // Another SQLite database, and a file that is not a database at all.
    let other = path.with_file_name("other.db");
    rusqlite::Connection::open(&other).unwrap().execute_batch("CREATE TABLE t(x)").unwrap();
    assert!(load(&other).unwrap_err().to_string().contains("not a Corinzia project"));
    assert!(save(&sample(), &other).is_err());
    let text = path.with_file_name("notes.project");
    std::fs::write(&text, "not a database, just some notes that should stay").unwrap();
    assert!(load(&text).is_err() && save(&sample(), &text).is_err());
    assert_eq!(std::fs::read_to_string(&text).unwrap(), "not a database, just some notes that should stay");
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

#[test]
fn the_phrasing_choice_is_saved() {
    let dir = std::env::temp_dir().join(format!("corinzia-phrasing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("p.project");
    for on in [true, false] {
        let p = corinzia_model::Project { phrasing: on, ..Default::default() };
        corinzia_model::store::save(&p, &path).unwrap();
        assert_eq!(corinzia_model::store::load(&path).unwrap().phrasing, on);
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn instruments_keep_their_kind_and_older_projects_find_theirs() {
    let dir = std::env::temp_dir().join(format!("corinzia-model-kinds-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("kinds.project");
    // A cello section renamed "Leader": still a cello section.
    let mut p = sample();
    p.instruments[0].name = "Leader".into();
    p.instruments[0].kind = catalog::kind("cello");
    p.instruments[0].players = Some(12);
    save(&p, &path).unwrap();
    let q = load(&path).unwrap();
    assert_eq!((q.instruments[0].kind.map(|k| k.id), q.instruments[0].players), (Some("cello"), Some(12)));
    // Saved before kinds: found from the name, once.
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute("DELETE FROM setting WHERE key = 'kinds'", []).unwrap();
    db.execute("UPDATE instrument SET name = 'Violins 1'", []).unwrap();
    drop(db);
    let r = load(&path).unwrap();
    assert_eq!((r.instruments[0].kind.map(|k| k.id), r.instruments[0].players), (Some("violin"), Some(14)));
    // Saved before section sizes: a section of the usual size, or one player.
    for (flag, players) in [("true", Some(8)), ("false", Some(1))] {
        let db = rusqlite::Connection::open(&path).unwrap();
        let id = r.instruments[0].id;
        db.execute(&format!("INSERT OR REPLACE INTO setting(key, value) VALUES ('kinds', jsonb('{{\"{id}\": {{\"kind\": \"cello\", \"section\": {flag}}}}}'))"), []).unwrap();
        drop(db);
        assert_eq!(load(&path).unwrap().instruments[0].players, players, "section: {flag}");
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn the_motif_bank_is_saved_with_the_project() {
    use corinzia_model::motif::{self, Role};
    let dir = std::env::temp_dir().join(format!("corinzia-model-motifs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("motifs.project");
    let mut p = sample();
    let m = p.movements[0].clone();
    let mut motif = motif::capture(&p, &m, 0, Frac::ZERO, Frac::int(1), (1, 1), 77).expect("notes in bar 1");
    motif.name = "Opening".into();
    motif.roles = vec![Role::Melody, Role::Call];
    motif.tags = vec!["bright".into()];
    motif.comment = "answered by the cellos".into();
    p.motifs.push(motif.clone());
    save(&p, &path).unwrap();
    let q = load(&path).unwrap();
    assert_eq!(q.motifs, vec![motif]);
    std::fs::remove_dir_all(&dir).ok();
}

/// A project saved in an older format (2, before span marks went to 16
/// bits) opens as it was, the file left as it is; saving writes the
/// current format.
#[test]
fn older_formats_open_and_are_upgraded_when_saved() {
    use corinzia_model::store::{format_version, FORMAT_VERSION, OLDEST_FORMAT};
    let path = temp("older");
    let a = sample();
    save(&a, &path).unwrap();
    rusqlite::Connection::open(&path).unwrap().pragma_update(None, "user_version", OLDEST_FORMAT).unwrap();
    let before = std::fs::read(&path).unwrap();
    let b = load(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "opening changes nothing");
    assert_eq!(format_version(&path), Some(OLDEST_FORMAT));
    assert_eq!((b.title.as_str(), b.movements.len()), (a.title.as_str(), a.movements.len()));
    assert_eq!(b.movements[0].meter, a.movements[0].meter);
    assert_eq!(b.movements[0].lanes[0].voices[0].events, a.movements[0].lanes[0].voices[0].events);
    save(&b, &path).unwrap();
    assert_eq!(format_version(&path), Some(FORMAT_VERSION), "saved in the current format");
    assert_eq!(load(&path).unwrap().movements[0].lanes[0].voices[0].events, a.movements[0].lanes[0].voices[0].events);
    std::fs::remove_dir_all(path.parent().unwrap()).ok();
}

/// Frames (text, a picture's bytes, a blank page) are saved with their
/// movement.
#[test]
fn frames_are_saved_with_their_movement() {
    let dir = std::env::temp_dir().join(format!("corinzia-frames-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("f.project");
    let mut p = sample();
    p.movements[0].frames = vec![
        Frame { id: 1, at: Frac::ZERO, kind: FrameKind::Text { text: "Act I\nScene 2".into(), size: 2.5 } },
        Frame { id: 2, at: Frac::int(2), kind: FrameKind::Picture { data: std::sync::Arc::new((0..=255u8).cycle().take(1000).collect()), height_mm: 33.0 } },
        Frame { id: 3, at: Frac::int(4), kind: FrameKind::Blank },
    ];
    save(&p, &path).unwrap();
    assert_eq!(load(&path).unwrap().movements[0].frames, p.movements[0].frames);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn text_boxes_are_saved_with_their_movement() {
    let dir = std::env::temp_dir().join(format!("corinzia-boxes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("b.project");
    let mut p = sample();
    p.movements[0].annotations = vec![corinzia_model::Annotation { id: 77, page: 1, x: 12.5, y: 40.0, width: 25.0, size: 2.6, text: "Edited from the 1801 parts\nsecond line".into() }];
    save(&p, &path).unwrap();
    assert_eq!(load(&path).unwrap().movements[0].annotations, p.movements[0].annotations);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_room_is_saved_with_the_project() {
    let dir = std::env::temp_dir().join(format!("corinzia-room-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("r.project");
    let mut p = sample();
    let mut room = corinzia_model::Room::of_kind(2);
    room.mics = [101, 102, 103];
    room.seats = vec![corinzia_model::Seat { track: 7, x: 4.5, y: 12.25 }];
    room.on = false;
    p.room = Some(room);
    save(&p, &path).unwrap();
    assert_eq!(load(&path).unwrap().room, p.room);
    // A project without a room has none.
    p.room = None;
    save(&p, &path).unwrap();
    assert_eq!(load(&path).unwrap().room, None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The language a staff's lyrics are sung in is kept; projects saved
/// before it (and staves left in English) read as English.
#[test]
fn the_lyrics_language_is_saved_and_older_projects_sing_english() {
    let dir = std::env::temp_dir().join(format!("corinzia-lyrics-lang-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("song.corinzia");
    let mut p = sample();
    assert_eq!(p.instruments[0].lyrics, LyricLanguage::English);
    save(&p, &path).unwrap();
    assert_eq!(load(&path).unwrap().instruments[0].lyrics, LyricLanguage::English);
    p.instruments[0].lyrics = LyricLanguage::Finnish;
    save(&p, &path).unwrap();
    assert_eq!(load(&path).unwrap().instruments[0].lyrics, LyricLanguage::Finnish);
    assert_eq!(LyricLanguage::parse("suomi"), Some(LyricLanguage::Finnish));
    assert_eq!(LyricLanguage::parse("TR"), Some(LyricLanguage::Turkish));
    assert_eq!(LyricLanguage::parse("Klingon"), None);
    let _ = std::fs::remove_dir_all(&dir);
}
