//! A small built-in project, so the app opens with music (`corinzia`
//! without a file): two players over eight bars, written in the engraver's
//! test notation and converted into the model.

use corinzia_layout::notation;
use corinzia_model::*;
use corinzia_score::Frac;
use std::sync::Arc;

pub fn project() -> Project {
    let mut p = Project { title: "Serenade (demo)".into(), composer: "Corinzia".into(), sample_rate: 48000.0, next_id: 1, ..Default::default() };
    let staves = [
        ("Flute", "Fl.", "treble", "e''4(\\mp d''8 c'' b'4 c''8 d'' e''2 g''4 e'') d''4.( c''8 b'4 a' g'2.) r4 c'''4(\\f b''8 a'' g''4 e'' f''2 d''4 b') c''1\\fermata"),
        ("Cello", "Vc.", "bass", "c2\\p g, a, e, f, c f, g, c4( e g c') a,( c e a) f,2 g, c1\\fermata"),
    ];
    let mut lanes = Vec::new();
    let mut slurs = Vec::new();
    let mut id = 1000u64;
    for (k, (name, abbr, clef, music)) in staves.iter().enumerate() {
        let track = 10 + k as u64;
        let player = 20 + k as u64;
        let inst = 30 + k as u64;
        p.tracks.push(Track { id: track, name: name.to_string(), instrument_node: None, note_port: 0, output_bus: None, midi_channel: k as u8, gain_db: 0.0, pan: 0.0, mute: false, solo: false, inserts: vec![], sends: vec![], dynamics_cc: None, program: None, bank: None, techniques: vec![], color: None, folder: String::new(), audio: false, clips: vec![] });
        let (kind, players) = Instrument::kind_from_name(name);
        p.instruments.push(Instrument { capo: 0, id: inst, player, name: name.to_string(), engraver_name: abbr.to_string(), transposition: corinzia_model::Interval::default(), clef: clef.to_string(), track: Some(track), drums: vec![], tuning: vec![], kind, players, lyrics: Default::default() });
        p.players.push(Player { id: player, name: format!("Player {}", k + 1), instruments: vec![inst] });
        let (v, s) = notation::voice_and_slurs(music, 1, &mut id);
        slurs.extend(s);
        let events = v
            .events
            .into_iter()
            .map(|e| Event { strings: vec![],
                id: e.id,
                kind: if e.pitches.is_empty() { EventKind::Rest } else if e.pitches.len() > 1 { EventKind::Chord } else { EventKind::Note },
                start: e.start,
                duration: e.dur,
                heads: e
                    .pitches
                    .iter()
                    .map(|h| Head { id: h.id, pitch: Pitch { step: h.step as i8, alter: h.alter, octave: h.octave }, tie: h.tie, velocity: 0 })
                    .collect(),
                articulations: e.art,
                dynamic: e.dynamic.as_deref().and_then(|d| DYNAMICS.iter().position(|x| *x == d)).map(|i| i as u8),
                spans: e.spans,
                lyrics: e.lyrics,
                fingering: e.fingering,
                graces: e
                    .graces
                    .iter()
                    .map(|g| Grace {
                        id: g.id,
                        heads: g.pitches.iter().map(|h| Head { id: h.id, pitch: Pitch { step: h.step as i8, alter: h.alter, octave: h.octave }, tie: false, velocity: 0 }).collect(),
                        base: g.base,
                        slash: g.slash,
                        slur: g.slur,
                    })
                    .collect(),
            })
            .collect();
        lanes.push(Lane {
            player,
            changes: vec![InstrumentChange { id: 40 + k as u64, at: Frac::ZERO, instrument: inst }],
            clefs: vec![],
            texts: if k == 0 { vec![TextItem { id: 50, at: Frac::ZERO, text: "dolce".into(), kind: TextKind::Expression, shown: Shown::Both }] } else { vec![] },
            chords: vec![],
            lines: vec![],
            voices: vec![Voice { id: 60 + k as u64, index: 1, events: Arc::new(events), tuplets: vec![] }], size: 1.0, ossia: false, division: 0, divisi: vec![] });
    }
    p.movements.push(Movement {
        id: 2,
        ordinal: 0,
        title: "I. Andante".into(),
        length: Frac::int(8),
        revision: 0,
        tempo: vec![Tempo { at: Frac::ZERO, bpm: 84.0, ramp: false, text: "Andante".into(), hidden: false, mark_hidden: false }],
        meter: vec![Meter { at: Frac::ZERO, num: 4, den: 4, pickup: false, beams: [0; 8], hidden: false, common: false }],
        keys: vec![Key { at: Frac::ZERO, fifths: 0, minor: false }],
        barlines: vec![Barline { id: 70, at: Frac::int(4), kind: BarKind::Double }],
        rehearsal: vec![RehearsalMark { id: 71, at: Frac::int(4) }],
        navigation: vec![],
        slurs,
        endings: vec![],
        lanes, breaks: vec![], cross: vec![], automation: vec![], tweaks: vec![], frames: vec![], annotations: vec![],
    });
    p.next_id = id + 1;
    p.chants.push(corinzia_byz::demo());
    p
}



/// The piece the app opens on: "A Festival Prelude", an original piece
/// for full orchestra (assets/demo, written by scripts/festival-prelude.py)
/// that shows the built-in instruments: long and short string writing,
/// woodwind solos, brass fanfares and chorale. Phrasing on; the sections
/// recorded in a concert hall (the session every project gets: no reverb on
/// the master, the room is the ambience); on the master a little gain off
/// and a limiter (an orchestra's ff, summed, goes past full scale).
pub fn orchestra() -> Project {
    const XML: &str = include_str!("../../../assets/demo/festival-prelude.musicxml");
    let mut p = corinzia_import::musicxml_str(XML).expect("the demo piece");
    p.sample_rate = 48000.0;
    p.phrasing = true;
    // Seating: violins left, violas and cellos right, basses behind them;
    // woodwinds in the middle, horns left, brass right.
    for t in p.tracks.iter_mut() {
        t.pan = match t.name.as_str() {
            "Violins I" => -0.5,
            "Violins II" => -0.25,
            "Violas" => 0.15,
            "Cellos" => 0.35,
            "Basses" => 0.5,
            "Flutes" => -0.15,
            "Oboes" => 0.1,
            "Clarinets" => -0.1,
            "Bassoons" => 0.15,
            "Horns" => -0.35,
            "Trumpets" => 0.2,
            "Trombones" => 0.35,
            "Tuba" => 0.45,
            _ => 0.0,
        };
    }
    // The master: gain and limiter, no reverb (built-in effects, their parameters
    // as their state stores them: "CZF1" and each value).
    let effect = |p: &mut Project, name: &str, id: &str, params: &[f64]| {
        let node = p.allocate_id();
        p.nodes.push(corinzia_model::AudioNode { id: node, kind: corinzia_model::NodeKind::Plugin, name: name.into(), bundle: "builtin:corinzia-ensemble".into(), plugin_id: id.into(), bypassed: false });
        let mut state = b"CZF1".to_vec();
        for v in params {
            state.extend_from_slice(&v.to_le_bytes());
        }
        p.plugin_state.insert(node, std::sync::Arc::new(state));
        p.master.inserts.push(node);
    };
    // The concert hall the session would give it, recorded the way an
    // orchestra is: the tree, outriggers wide of it and a hall pair out
    // in the hall, each on a channel of its own (the outriggers and hall
    // pair under the tree).
    let mut room = Room::of_kind(2);
    for t in p.tracks.iter_mut().filter(|t| !t.audio) {
        t.gain_db += Room::DIRECT_MIC_DB;
    }
    for (set, db) in [(MicSet::Outriggers, -6.0), (MicSet::HallPair, -9.0)] {
        for (mut m, pan) in room.mic_set(&p, set) {
            let id = p.allocate_id();
            p.buses.push(Bus { id, name: m.name.clone(), inserts: vec![], gain_db: db, pan, mute: false, solo: false, output: None });
            m.bus = id;
            room.extra.push(m);
        }
    }
    p.room = Some(room);
    effect(&mut p, "Gain", "org.corinzia.gain", &[-3.0, 0.0]);
    effect(&mut p, "Limiter", "org.corinzia.limiter", &[0.0, -1.0, 120.0]);
    p
}

/// The demo pieces, as the Demos menu lists them: a piece in each style
/// the built-in instruments and voices play (assets/demo, written by
/// scripts/festival-prelude.py and scripts/demo-pieces.py), a Beethoven
/// quartet movement, a chant, and a rock piece for the drum kit and
/// electric bass.
/// In `demo`'s order: entry n is demo n.
pub const DEMOS: [&str; 8] = [
    "A Festival Prelude · orchestra",
    "Old Hundredth · SATB choir",
    "Who Has Seen the Wind? · boy soprano and piano",
    "Scherzino · string quartet",
    "Café at Dusk · bossa nova",
    "Beethoven: String Quartet Op. 18 No. 1, I",
    "Byzantine chant · first mode",
    "Night Drive · rock bass and drums",
];

/// Demo `n` (of `DEMOS`), and whether it is shown as a chant.
pub fn demo(n: usize) -> Option<(Project, bool)> {
    let piece = |xml: &str| {
        let mut p = corinzia_import::musicxml_str(xml).expect("a demo piece");
        p.sample_rate = 48000.0;
        p.phrasing = true;
        p
    };
    Some(match n {
        0 => (orchestra(), false),
        1 => {
            // A chamber choir: three singers a part.
            let mut p = piece(include_str!("../../../assets/demo/old-hundredth.musicxml"));
            for i in p.instruments.iter_mut() {
                i.players = Some(3);
            }
            (p, false)
        }
        2 => (piece(include_str!("../../../assets/demo/who-has-seen-the-wind.musicxml")), false),
        3 => (piece(include_str!("../../../assets/demo/scherzino.musicxml")), false),
        4 => {
            // The jazz house style: MuseJazz and its text font.
            let mut p = piece(include_str!("../../../assets/demo/cafe-at-dusk.musicxml"));
            for l in [&mut p.layout, &mut p.part_layout] {
                l.music_font = "MuseJazz".into();
                l.text_font = "MuseJazz Text".into();
            }
            (p, false)
        }
        // A known piece: from the music21 corpus (see THIRD-PARTY-NOTICES).
        5 => (piece(include_str!("../../../assets/demo/beethoven-op18-1.musicxml")), false),
        6 => (project(), true),
        7 => (piece(include_str!("../../../assets/demo/night-drive.musicxml")), false),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_demo_opens_with_its_instruments() {
        let names = |n: usize| super::demo(n).unwrap().0.instruments.iter().map(|i| i.kind.map(|k| k.id).unwrap_or("?")).collect::<Vec<_>>();
        assert_eq!(names(1), ["soprano", "alto", "tenor", "bass-voice"]);
        assert_eq!(names(2), ["boy-soprano", "piano"]);
        assert_eq!(names(3), ["violin", "violin", "viola", "cello"]);
        assert_eq!(names(4)[..3], ["flute", "piano", "double-bass"]);
        let cafe = super::demo(4).unwrap().0;
        assert_eq!(cafe.layout.music_font, "MuseJazz");
        assert_eq!(names(5), ["violin", "violin", "viola", "cello"]);
        assert!(super::demo(6).unwrap().1 && super::demo(8).is_none());
        assert_eq!(names(7), ["electric-guitar", "bass-guitar", "drum-set"]);
        // The hymn: two verses of lyrics, under a repeat; the song's poem.
        let hymn = super::demo(1).unwrap().0;
        let lyrics: Vec<&corinzia_model::Lyric> = hymn.movements[0].lanes[0].voices[0].events.iter().flat_map(|e| e.lyrics.iter()).collect();
        assert_eq!(lyrics.iter().filter(|l| l.verse == 1).count(), 32);
        assert_eq!(lyrics.iter().filter(|l| l.verse == 2).count(), 32);
        assert!(lyrics.iter().any(|l| l.text == "peo" && l.hyphen));
        // Every piece plays: notes in each part.
        for n in [1, 2, 3, 4, 5, 7] {
            let p = super::demo(n).unwrap().0;
            let perf = corinzia_perform::perform(&p.movements[0]);
            for i in &p.instruments {
                assert!(perf.notes.iter().any(|x| x.instrument == i.id), "demo {n}: {} plays", i.name);
            }
        }
    }

    #[test]
    fn each_name_in_the_menu_opens_that_piece() {
        // A word of each name, found in the piece's title or composer.
        for (n, word) in [(0, "Festival"), (1, "Hundredth"), (2, "Wind"), (3, "Scherzino"), (4, "Dusk"), (5, "Beethoven"), (7, "Night Drive")] {
            assert!(super::DEMOS[n].contains(word), "menu entry {n}: {}", super::DEMOS[n]);
            let p = super::demo(n).unwrap().0;
            assert!(p.title.contains(word) || p.composer.contains(word), "demo {n} ({}) opened {} by {}", super::DEMOS[n], p.title, p.composer);
        }
        assert!(super::DEMOS[6].contains("chant") && super::demo(6).unwrap().1);
    }

    #[test]
    fn the_orchestral_demo_is_recorded_with_outriggers_and_a_hall_pair() {
        let ed = corinzia_editor::Editor::new(super::orchestra());
        let room = ed.project.room.as_ref().expect("the hall");
        let names: Vec<&str> = room.extra.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["Outrigger L", "Outrigger R", "Hall L", "Hall R"]);
        for (m, pan) in room.extra.iter().zip([-1.0, 1.0, -1.0, 1.0]) {
            assert!(ed.project.buses.iter().any(|b| b.id == m.bus && b.pan == pan), "{} on its own channel", m.name);
        }
        assert_eq!(ed.project.buses.iter().filter(|b| b.name.starts_with("Tree")).count(), 3);
    }

    #[test]
    fn the_rock_demo_plays_the_whole_kit_and_chokes_its_cymbals() {
        let p = super::demo(7).unwrap().0;
        let perf = corinzia_perform::perform_with(&p.movements[0], corinzia_perform::Style::of(&p));
        let kit = &p.instruments[2];
        // Kick, snare, floor, low and high toms, ride, hi-hat open and
        // closed, crash and china (General MIDI keys), each played (at its
        // staff position).
        let mut keys: Vec<u8> = kit.drums.iter().map(|d| d.key).collect();
        keys.sort();
        assert_eq!(keys, [36, 38, 41, 42, 45, 46, 48, 49, 51, 52]);
        for d in &kit.drums {
            assert!(perf.notes.iter().any(|n| n.instrument == kit.id && n.key == d.position.midi_key()), "{} played", d.name);
        }
        let chokes = p.movements[0].lanes[2].voices.iter().flat_map(|v| v.events.iter()).filter(|e| e.articulations & corinzia_score::score::art::CHOKE != 0).count();
        assert_eq!(chokes, 3, "the intro hit, the chorus stop and the last hit choked");
        // The bass sounds an octave below its written notes: its low E is E1.
        // The guitar strums: each chord's notes on their own strings, a
        // little apart.
        let gtr = p.instruments[0].id;
        let chord: Vec<_> = perf.notes.iter().filter(|n| n.instrument == gtr && n.on_q == 8.0).collect();
        assert_eq!(chord.len(), 6);
        assert!(chord.iter().all(|n| n.string.is_some()) && chord.iter().any(|n| n.roll_sec != chord[0].roll_sec));
        let bass = p.instruments[1].id;
        assert_eq!(perf.notes.iter().filter(|n| n.instrument == bass).map(|n| n.key).min(), Some(28));
        // Its kit opens in the drum room.
        let ed = corinzia_editor::Editor::new(p);
        assert!(ed.project.drum_room.as_ref().is_some_and(|r| r.on));
    }

    #[test]
    fn the_orchestral_demo_loads_whole() {
        let p = super::orchestra();
        assert_eq!(p.title, "A Festival Prelude");
        let names: Vec<&str> = p.players.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Flutes", "Oboes", "Clarinets", "Bassoons", "Horns", "Trumpets", "Trombones", "Tuba", "Timpani", "Violins I", "Violins II", "Violas", "Cellos", "Basses"]);
        assert_eq!(corinzia_edit::bar_starts(&p.movements[0]).len(), 40);
        assert!(p.phrasing && p.master.inserts.len() == 2);
        assert!(p.tracks.iter().any(|t| t.pan < 0.0) && p.tracks.iter().any(|t| t.pan > 0.0));
    }
}

#[cfg(test)]
mod lyric_room {
    /// The song's syllables never touch, at the default layout: at least
    /// LilyPond's LyricHyphen minimum-distance (0.1) apart inside a word
    /// (LyricSpace's 0.45 between words).
    #[test]
    fn the_songs_syllables_keep_a_word_space() {
        use corinzia_layout::display::Item;
        let (p, _) = super::demo(2).unwrap();
        let pages = crate::files::work_pages(&p, false);
        let mut worst = (f32::MAX, String::new());
        for page in &pages {
            // Per lyric line (its y): each syllable's text, left and right.
            type Row = (f32, Vec<(String, f32, f32)>);
            let mut rows: Vec<Row> = Vec::new();
            for i in &page.items {
                if let Item::Text { text, at, size, anchor: 1, .. } = i {
                    if text == "-" || *size > 2.5 || at.y < 20.0 {
                        continue;
                    }
                    let w = corinzia_layout::display::text_width(text, *size, false);
                    match rows.iter_mut().find(|r| (r.0 - at.y).abs() < 1e-3) {
                        Some(r) => r.1.push((text.clone(), at.x - w / 2.0, at.x + w / 2.0)),
                        None => rows.push((at.y, vec![(text.clone(), at.x - w / 2.0, at.x + w / 2.0)])),
                    }
                }
            }
            for (_, mut r) in rows {
                r.sort_by(|a, b| a.1.total_cmp(&b.1));
                for w in r.windows(2) {
                    let gap = w[1].1 - w[0].2;
                    if gap < worst.0 {
                        worst = (gap, format!("{} / {}", w[0].0, w[1].0));
                    }
                }
            }
        }
        eprintln!("narrowest: {worst:?}");
        assert!(worst.0 >= 0.1 - 1e-3, "{worst:?}");
    }
}
