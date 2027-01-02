use corinzia_import::musicxml;
use corinzia_model::{BarKind, Event, Project};
use corinzia_score::score::{art, span};
use corinzia_score::Frac;

fn f(n: i64, d: i64) -> Frac {
    Frac::new(n, d)
}

fn load() -> Project {
    musicxml(include_bytes!("data/features.musicxml")).expect("imports")
}

fn names(evs: &[Event]) -> Vec<String> {
    evs.iter()
        .map(|e| {
            if e.is_rest() {
                "r".into()
            } else {
                e.heads.iter().map(|h| format!("{}{}{}", "CDEFGAB".as_bytes()[h.pitch.step as usize] as char, ["bb", "b", "", "#", "##"][(h.pitch.alter + 2) as usize], h.pitch.octave)).collect::<Vec<_>>().join("+")
            }
        })
        .collect()
}

#[test]
fn parts_staves_and_header() {
    let p = load();
    assert_eq!(p.title, "Import Test");
    assert_eq!(p.composer, "A. Tester");
    assert_eq!(p.players.len(), 2);
    assert_eq!(p.tracks.len(), 2);
    assert_eq!(p.instruments[1].name, "Piano");
    assert_eq!(p.instruments[1].engraver_name, "Pno.");
    let m = &p.movements[0];
    // Voice, piano right hand, piano left hand.
    assert_eq!(m.lanes.len(), 3);
    assert_eq!(m.lanes[1].player, m.lanes[2].player);
    // The left hand starts in the bass clef and changes to treble in bar 3.
    assert_eq!(m.lanes[2].clefs[0].clef, "bass");
    assert_eq!(m.lanes[2].clefs[0].at, Frac::ZERO);
    assert!(m.lanes[2].clefs.iter().any(|c| c.clef == "treble" && c.at == f(4, 4)));
}

#[test]
fn bars_keys_meter_tempo_and_the_pickup() {
    let m = &load().movements[0];
    // A quarter pickup, then three bars of 3/4.
    assert_eq!(m.length, f(10, 4));
    assert!(m.meter[0].pickup);
    assert_eq!((m.meter[0].at, m.meter[0].num, m.meter[0].den), (Frac::ZERO, 1, 4));
    assert_eq!((m.meter[1].at, m.meter[1].num, m.meter[1].den, m.meter[1].pickup), (f(1, 4), 3, 4, false));
    assert_eq!(m.keys[0].fifths, -1);
    assert_eq!(m.tempo[0].bpm, 72.0);
    assert_eq!(m.tempo[0].text, "Andante");
    let voice = &m.lanes[0].voices[0].events;
    assert_eq!(names(&voice[..1]), ["C5"]);
    assert_eq!(voice[0].start, Frac::ZERO);
}

#[test]
fn notes_chords_ties_marks_and_lyrics() {
    let m = &load().movements[0];
    let v = &m.lanes[0].voices[0].events;
    assert_eq!(names(v), ["C5", "F4", "G4", "A4", "Bb4", "Bb4", "r", "C5"]);
    assert_eq!(v[0].lyrics[0].text, "Oh");
    assert!(v[1].lyrics[0].hyphen && !v[2].lyrics[0].hyphen);
    assert_eq!(m.slurs.iter().map(|s| (s.from, s.to)).collect::<Vec<_>>(), [(v[1].id, v[3].id)]);
    assert!(v[3].articulations & art::STACCATO != 0);
    assert_eq!(v[1].dynamic, Some(2)); // p
    assert!(v[1].spans & span::CRESC_START != 0);
    // The stop after the bar's last note: the hairpin ends on the next note
    // (as LilyPond's \! there; it is drawn to the barline).
    assert!(v[4].spans & span::HAIRPIN_END != 0 && v[3].spans & span::HAIRPIN_END == 0);
    assert_eq!(v[4].dynamic, Some(5)); // f
    assert!(v[4].heads[0].tie && !v[5].heads[0].tie);
    assert!(v[5].articulations & art::FERMATA != 0);
    // Chord symbols in Corinzia's spelling.
    let chords: Vec<&str> = m.lanes[0].chords.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(chords, ["F", "Bb7/D"]);
    // The piano: a chord in the right hand; two voices in the left.
    let rh = &m.lanes[1].voices[0].events;
    // (the pickup's rest, then bar 1)
    assert_eq!(names(rh)[..2], ["r", "F4+A4+C5"]);
    let lh = &m.lanes[2];
    assert_eq!(lh.voices.len(), 2);
    assert_eq!(names(&lh.voices[0].events)[..5], ["r", "F2", "C3", "A3", "F3"]);
    assert_eq!(names(&lh.voices[1].events), ["F3"]);
    assert_eq!(lh.voices[1].events[0].start, f(1, 4));
}

#[test]
fn repeats_and_endings() {
    let m = &load().movements[0];
    let kinds: Vec<(Frac, BarKind)> = m.barlines.iter().map(|b| (b.at, b.kind)).collect();
    assert!(kinds.contains(&(f(1, 4), BarKind::RepeatStart)), "{kinds:?}");
    assert!(kinds.contains(&(f(7, 4), BarKind::RepeatEnd)), "{kinds:?}");
    assert!(kinds.contains(&(f(10, 4), BarKind::Final)), "{kinds:?}");
    let endings: Vec<(Frac, Frac, u8)> = m.endings.iter().map(|e| (e.from, e.to, e.passes)).collect();
    assert_eq!(endings, [(f(4, 4), f(7, 4), 1), (f(7, 4), f(10, 4), 2)]);
}

#[test]
fn compressed_mxl_and_bad_input() {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        z.start_file("META-INF/container.xml", o).unwrap();
        z.write_all(br#"<?xml version="1.0"?><container><rootfiles><rootfile full-path="score.xml"/></rootfiles></container>"#).unwrap();
        z.start_file("score.xml", o).unwrap();
        z.write_all(include_bytes!("data/features.musicxml")).unwrap();
        z.finish().unwrap();
    }
    let p = musicxml(buf.get_ref()).expect("mxl imports");
    assert_eq!(p.title, "Import Test");
    assert!(musicxml(b"<html/>").is_err());
    assert!(musicxml(b"not xml").is_err());
}

/// Imports and engraves every MusicXML file in $CORINZIA_MUSICXML_DIR
/// (e.g. the W3C examples); skipped when it is unset.
#[test]
fn corpus_imports_and_engraves() {
    let Ok(dir) = std::env::var("CORINZIA_MUSICXML_DIR") else { return };
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    fn walk(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if matches!(p.extension().and_then(|x| x.to_str()), Some("musicxml" | "xml" | "mxl")) {
                out.push(p);
            }
        }
    }
    walk(std::path::Path::new(&dir), &mut files);
    files.sort();
    let (mut ok, mut failed) = (0, Vec::new());
    for f in &files {
        match musicxml(&std::fs::read(f).unwrap()) {
            Ok(p) => {
                for m in &p.movements {
                    let s = corinzia_model::notation::score(&p, m);
                    let pages = corinzia_layout::layout_pages(&s, &corinzia_layout::Options::default(), &corinzia_layout::PageSpec::default());
                    let notes: usize = m.lanes.iter().flat_map(|l| l.voices.iter()).map(|v| v.events.iter().filter(|e| !e.is_rest()).count()).sum();
                    eprintln!("{:60} {} staves, {notes} notes, {} pages", f.file_name().unwrap().to_string_lossy(), m.lanes.len(), pages.len());
                }
                ok += 1;
            }
            Err(e) => failed.push(format!("{}: {e}", f.display())),
        }
    }
    eprintln!("imported {ok} of {}", files.len());
    for f in &failed {
        eprintln!("  {f}");
    }
}

#[test]
fn transposing_parts_come_in_at_concert_pitch() {
    // A B-flat clarinet written in D major: written E5 sounds D5.
    let xml = r#"<?xml version="1.0"?>
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Clarinet in Bb</part-name></score-part></part-list>
<part id="P1"><measure number="1">
  <attributes><divisions>1</divisions><key><fifths>2</fifths></key><time><beats>4</beats><beat-type>4</beat-type></time>
    <clef><sign>G</sign><line>2</line></clef><transpose><diatonic>-1</diatonic><chromatic>-2</chromatic></transpose></attributes>
  <harmony><root><root-step>E</root-step></root><kind>minor</kind></harmony>
  <note><pitch><step>E</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note>
</measure></part></score-partwise>"#;
    let p = musicxml(xml.as_bytes()).unwrap();
    let m = &p.movements[0];
    assert_eq!(p.instruments[0].transposition, corinzia_model::Interval::new(1, 2));
    assert_eq!(m.keys[0].fifths, 0, "D major written is C major at concert pitch");
    assert_eq!(names(&m.lanes[0].voices[0].events), ["D5"]);
    assert_eq!(m.lanes[0].chords[0].text, "Dm");
    // Out again: written in D major with the same <transpose>, and back in.
    let out = corinzia_perform::musicxml(&p, m).unwrap();
    assert!(out.contains("<transpose><diatonic>-1</diatonic><chromatic>-2</chromatic></transpose>"), "{out}");
    assert!(out.contains("<fifths>2</fifths>"));
    assert!(out.contains("<step>E</step><octave>5</octave>"), "written E5");
    let q = musicxml(out.as_bytes()).unwrap();
    assert_eq!(q.instruments[0].transposition, corinzia_model::Interval::new(1, 2));
    assert_eq!(names(&q.movements[0].lanes[0].voices[0].events), ["D5"]);
    assert_eq!(q.movements[0].keys[0].fifths, 0);
    assert_eq!(q.movements[0].lanes[0].chords[0].text, "Dm");
}

#[test]
fn tuplets_import_and_survive_a_round_trip() {
    // Beat 1: an eighth triplet; beat 2: a sixteenth quintuplet; then a half.
    let n = |step: &str, dur: i64, ty: &str, tm: (i64, i64), mark: &str| {
        format!(
            "<note><pitch><step>{step}</step><octave>5</octave></pitch><duration>{dur}</duration><voice>1</voice><type>{ty}</type>\
             <time-modification><actual-notes>{}</actual-notes><normal-notes>{}</normal-notes></time-modification>{mark}</note>",
            tm.0, tm.1
        )
    };
    let start = "<notations><tuplet type=\"start\"/></notations>";
    let stop = "<notations><tuplet type=\"stop\"/></notations>";
    // divisions 30 per quarter: triplet eighth = 10, quintuplet sixteenth = 6.
    let notes = [
        n("C", 10, "eighth", (3, 2), start),
        n("D", 10, "eighth", (3, 2), ""),
        n("E", 10, "eighth", (3, 2), stop),
        n("F", 6, "16th", (5, 4), start),
        n("G", 6, "16th", (5, 4), ""),
        n("A", 6, "16th", (5, 4), ""),
        n("B", 6, "16th", (5, 4), ""),
        n("C", 6, "16th", (5, 4), stop),
    ]
    .join("");
    let xml = format!(
        r#"<?xml version="1.0"?>
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Flute</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>30</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>
{notes}<note><pitch><step>D</step><octave>5</octave></pitch><duration>60</duration><voice>1</voice><type>half</type></note>
</measure></part></score-partwise>"#
    );
    let check = |p: &Project| {
        let v = &p.movements[0].lanes[0].voices[0];
        let ts: Vec<(Frac, Frac, i64, i64)> = v.tuplets.iter().map(|t| (t.start, t.length, t.actual, t.normal)).collect();
        assert_eq!(ts, [(Frac::ZERO, f(1, 4), 3, 2), (f(1, 4), f(1, 4), 5, 4)]);
        assert_eq!(v.events[3].start, f(1, 4));
        assert_eq!(v.events[3].duration, f(1, 20));
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains("<actual-notes>5</actual-notes><normal-notes>4</normal-notes>"), "{out}");
    check(&musicxml(out.as_bytes()).unwrap());
}

#[test]
fn grace_notes_import_and_survive_a_round_trip() {
    let xml = r#"<?xml version="1.0"?>
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Flute</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>
<note><grace slash="yes"/><pitch><step>D</step><octave>5</octave></pitch><voice>1</voice><type>eighth</type></note>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>2</duration><voice>1</voice><type>half</type></note>
<note><grace/><pitch><step>E</step><octave>5</octave></pitch><voice>1</voice><type>16th</type></note>
<note><grace/><chord/><pitch><step>G</step><octave>5</octave></pitch><voice>1</voice><type>16th</type></note>
<note><grace/><pitch><step>F</step><octave>5</octave></pitch><voice>1</voice><type>16th</type></note>
<note><pitch><step>D</step><octave>5</octave></pitch><duration>2</duration><voice>1</voice><type>half</type></note>
</measure></part></score-partwise>"#;
    let check = |p: &Project| {
        let v = &p.movements[0].lanes[0].voices[0].events;
        assert_eq!(names(v), ["C5", "D5"]);
        let g0: Vec<(String, u8, bool)> = v[0].graces.iter().map(|g| (names(&[Event { heads: g.heads.clone(), ..v[0].clone() }])[0].clone(), g.base, g.slash)).collect();
        assert_eq!(g0, [("D5".to_string(), 8, true)]);
        let g1: Vec<String> = v[1].graces.iter().map(|g| names(&[Event { heads: g.heads.clone(), ..v[1].clone() }])[0].clone()).collect();
        assert_eq!(g1, ["E5+G5", "F5"]);
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    check(&musicxml(out.as_bytes()).unwrap());
}

#[test]
fn navigation_marks_import_and_survive_a_round_trip() {
    use corinzia_model::{Nav, NavTo};
    let bar = |n: usize, extra: &str| {
        format!(
            "<measure number=\"{n}\">{}{extra}<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note></measure>",
            if n == 1 { "<attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>" } else { "" }
        )
    };
    let segno = r#"<direction placement="above"><direction-type><segno/></direction-type><sound segno="s1"/></direction>"#;
    let to_coda = r#"<direction placement="above"><direction-type><words>To Coda</words></direction-type><sound tocoda="c1"/></direction>"#;
    let ds = r#"<direction placement="above"><direction-type><words>D.S. al Coda</words></direction-type></direction>"#;
    let coda = r#"<barline location="left"><coda/></barline>"#;
    // The words come after the note: at the end of their bar.
    let after = |n: usize, d: &str| bar(n, "").replace("</measure>", &format!("{d}</measure>"));
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Flute</part-name></score-part></part-list><part id="P1">{}{}{}{}</part></score-partwise>"#,
        bar(1, ""),
        after(2, "").replace("<measure number=\"2\">", &format!("<measure number=\"2\">{segno}")).replace("</measure>", &format!("{to_coda}</measure>")),
        after(3, ds),
        bar(4, coda),
    );
    let check = |p: &Project| {
        let nav: Vec<(Frac, Nav)> = p.movements[0].navigation.iter().map(|n| (n.at, n.kind)).collect();
        assert_eq!(nav, [(f(1, 1), Nav::Segno), (f(2, 1), Nav::ToCoda), (f(3, 1), Nav::DalSegno(NavTo::Coda)), (f(3, 1), Nav::Coda)], "{nav:?}");
        assert!(p.movements[0].lanes[0].texts.is_empty(), "the words became marks, not text");
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    check(&musicxml(out.as_bytes()).unwrap());
}

#[test]
fn octave_lines_and_pedals_import_and_survive_a_round_trip() {
    use corinzia_model::LineKind;
    let note = |step: &str, oct: u8| format!("<note><pitch><step>{step}</step><octave>{oct}</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>");
    let dir = |body: &str| format!("<direction><direction-type>{body}</direction-type></direction>");
    let m1 = format!(
        "<measure number=\"1\"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>{}{}{}{}{}{}{}</measure>",
        dir(r#"<octave-shift type="down" size="8"/>"#),
        note("C", 7),
        note("D", 7),
        dir(r#"<octave-shift type="stop" size="8"/>"#),
        dir(r#"<pedal type="start" line="no"/>"#),
        note("E", 5),
        note("F", 5),
    ) + "";
    let m1 = m1.replace("</measure>", &format!("{}</measure>", dir(r#"<pedal type="stop" line="no"/>"#)));
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Piano</part-name></score-part></part-list><part id="P1">{m1}</part></score-partwise>"#
    );
    let check = |p: &Project| {
        let lines: Vec<(Frac, Frac, LineKind)> = p.movements[0].lanes[0].lines.iter().map(|l| (l.from, l.to, l.kind)).collect();
        assert_eq!(lines, [(Frac::ZERO, f(1, 2), LineKind::Octave(1)), (f(1, 2), f(1, 1), LineKind::Pedal)], "{lines:?}");
        // Pitches stay as they sound.
        assert_eq!(names(&p.movements[0].lanes[0].voices[0].events)[..2], ["C7", "D7"]);
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    check(&musicxml(out.as_bytes()).unwrap());
}

#[test]
fn bowings_and_fingering_import_and_survive_a_round_trip() {
    use corinzia_score::score::art;
    let n = |step: &str, chord: bool, tech: &str| {
        format!(
            "<note>{}<pitch><step>{step}</step><octave>4</octave></pitch><duration>2</duration><voice>1</voice><type>half</type><notations><technical>{tech}</technical></notations></note>",
            if chord { "<chord/>" } else { "" }
        )
    };
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Violin</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>{}{}{}</measure></part></score-partwise>"#,
        n("G", false, "<down-bow/><fingering>1</fingering>"),
        n("B", false, "<up-bow/><fingering>3</fingering>"),
        n("E", true, "<fingering>2</fingering>"),
    );
    let check = |p: &Project| {
        let v = &p.movements[0].lanes[0].voices[0].events;
        assert!(v[0].articulations & art::DOWN_BOW != 0 && v[1].articulations & art::UP_BOW != 0);
        assert_eq!(v[0].fingering, [1]);
        // The chord E4+B4: fingers bottom up.
        assert_eq!(names(&v[1..2]), ["E4+B4"]);
        assert_eq!(v[1].fingering, [2, 3]);
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    check(&musicxml(out.as_bytes()).unwrap());
}

#[test]
fn a_slur_side_chosen_by_hand_survives_a_round_trip() {
    let n = |step: &str, mark: &str| format!("<note><pitch><step>{step}</step><octave>5</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type>{mark}</note>");
    let notes = [n("C", "<notations><slur type=\"start\" number=\"1\" placement=\"below\"/></notations>"), n("D", ""), n("E", ""), n("F", "<notations><slur type=\"stop\" number=\"1\"/></notations>")].join("");
    let xml = format!(
        r#"<?xml version="1.0"?>
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Flute</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>
{notes}</measure></part></score-partwise>"#
    );
    let check = |p: &Project| {
        let m = &p.movements[0];
        let e = &m.lanes[0].voices[0].events;
        assert_eq!(m.slurs.len(), 1);
        assert_eq!((m.slurs[0].from, m.slurs[0].to), (e[0].id, e[3].id));
        assert_eq!(m.slurs[0].dir, -1, "below");
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains("placement=\"below\""), "{out}");
    check(&musicxml(out.as_bytes()).unwrap());
}

#[test]
fn a_slur_number_restarted_before_its_stop_drops_the_unclosed_start() {
    // Bar 1 starts slur 1 on C and never stops it, then starts 1 again on D
    // and stops it on E; a stray stop in bar 2 must not catch the C (the
    // Beethoven demo's second violin drew a 90-bar slur this way).
    let n = |step: &str, mark: &str| format!("<note><pitch><step>{step}</step><octave>5</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type><notations>{mark}</notations></note>");
    let bar1 = [n("C", r#"<slur type="start" number="1"/>"#), n("D", r#"<slur type="start" number="1"/>"#), n("E", r#"<slur type="stop" number="1"/>"#), n("F", "")].join("");
    let bar2 = [n("G", ""), n("A", ""), n("B", r#"<slur type="stop" number="1"/>"#), n("C", "")].join("");
    let xml = format!(
        r#"<?xml version="1.0"?>
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Flute</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>
{bar1}</measure><measure number="2">{bar2}</measure></part></score-partwise>"#
    );
    let p = musicxml(xml.as_bytes()).unwrap();
    let m = &p.movements[0];
    let ev = &m.lanes[0].voices[0].events;
    let at = |id| ev.iter().position(|e| e.id == id).unwrap();
    let got: Vec<(usize, usize)> = m.slurs.iter().map(|s| (at(s.from), at(s.to))).collect();
    assert_eq!(got, [(1, 2)]);
}

#[test]
fn nested_overlapping_and_cross_voice_slurs() {
    let n = |step: &str, voice: u8, mark: &str| format!("<note><pitch><step>{step}</step><octave>{}</octave></pitch><duration>1</duration><voice>{voice}</voice><type>quarter</type><notations>{mark}</notations></note>", if voice == 1 { 5 } else { 4 });
    let start = |k: u8| format!("<slur type=\"start\" number=\"{k}\"/>");
    let stop = |k: u8| format!("<slur type=\"stop\" number=\"{k}\"/>");
    // Voice 1: a phrase (1) over the bar with a slur (2) inside it, and a
    // third (3) overlapping the phrase's end into bar 2. Voice 2: a slur
    // from its first note up to voice 1's second (its stop comes first in
    // the file).
    let bar1 = [
        n("C", 1, &start(1)),
        n("D", 1, &(stop(4) + &start(2))),
        n("E", 1, &(stop(2) + &start(3))),
        n("F", 1, &stop(1)),
    ]
    .join("");
    let bar1v2 = [n("A", 2, &start(4)), n("B", 2, ""), n("A", 2, ""), n("B", 2, "")].join("");
    let bar2 = [n("G", 1, &stop(3)), n("A", 1, ""), n("B", 1, ""), n("C", 1, "")].join("");
    let xml = format!(
        r#"<?xml version="1.0"?>
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Flute</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>
{bar1}<backup><duration>4</duration></backup>{bar1v2}</measure><measure number="2">{bar2}</measure></part></score-partwise>"#
    );
    let spans = |p: &Project| {
        let m = &p.movements[0];
        let name = |id| {
            for v in &m.lanes[0].voices {
                if let Some(e) = v.events.iter().find(|e| e.id == id) {
                    return format!("{}{}", names(std::slice::from_ref(e))[0], v.index);
                }
            }
            "?".into()
        };
        let mut s: Vec<(String, String)> = m.slurs.iter().map(|s| (name(s.from), name(s.to))).collect();
        s.sort();
        s
    };
    let want: Vec<(String, String)> = [("A42", "D51"), ("C51", "F51"), ("D51", "E51"), ("E51", "G51")].iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let p = musicxml(xml.as_bytes()).unwrap();
    assert_eq!(spans(&p), want);
    // Written back out, each open slur has its own number, and they come back.
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains("number=\"2\""), "{out}");
    assert_eq!(spans(&musicxml(out.as_bytes()).unwrap()), want);
}

#[test]
fn a_bass_line_keeps_its_strings_through_musicxml() {
    // A four-string bass: A1 open, then the same A1 chosen on the E string.
    let n = |tech: &str| format!("<note><pitch><step>A</step><octave>1</octave></pitch><duration>2</duration><voice>1</voice><type>half</type><notations><technical>{tech}</technical></notations></note>");
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Bass guitar</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>F</sign><line>4</line><clef-octave-change>-1</clef-octave-change></clef><staff-details><staff-lines>5</staff-lines><staff-tuning line="1"><tuning-step>E</tuning-step><tuning-octave>1</tuning-octave></staff-tuning><staff-tuning line="2"><tuning-step>A</tuning-step><tuning-octave>1</tuning-octave></staff-tuning><staff-tuning line="3"><tuning-step>D</tuning-step><tuning-octave>2</tuning-octave></staff-tuning><staff-tuning line="4"><tuning-step>G</tuning-step><tuning-octave>2</tuning-octave></staff-tuning></staff-details></attributes>{}{}</measure></part></score-partwise>"#,
        n(""),
        n("<string>4</string><fret>5</fret>"),
    );
    let check = |p: &Project| {
        let v = &p.movements[0].lanes[0].voices[0].events;
        let bass = p.instrument(p.movements[0].lanes[0].changes[0].instrument).unwrap();
        assert_eq!(bass.tuning, [28, 33, 38, 43]);
        assert!(v[0].strings.iter().all(|s| *s == 0), "{:?}", v[0].strings);
        assert_eq!(v[1].strings, [4]);
        // Playback sees the same places as the tab.
        let placed: Vec<_> = v.iter().map(|e| bass.placements(e)[0].map(|p| (p.string, p.fret))).collect();
        assert_eq!(placed, [Some((3, 0)), Some((4, 5))]);
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains("<string>3</string><fret>0</fret>") && out.contains("<string>4</string><fret>5</fret>"), "{out}");
    check(&musicxml(out.as_bytes()).unwrap());
}

#[test]
fn a_tab_staff_gives_the_tuning_and_voice_one_on_both_staves_stays_put() {
    let xml = r#"<?xml version="1.0"?>
<score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Guitar</part-name></score-part><score-part id="P2"><part-name>Piano</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><staves>2</staves>
<clef number="1"><sign>G</sign><line>2</line><clef-octave-change>-1</clef-octave-change></clef><clef number="2"><sign>TAB</sign><line>5</line></clef>
<staff-details number="2"><staff-lines>6</staff-lines><staff-tuning line="1"><tuning-step>D</tuning-step><tuning-octave>2</tuning-octave></staff-tuning><staff-tuning line="2"><tuning-step>A</tuning-step><tuning-octave>2</tuning-octave></staff-tuning><capo>2</capo></staff-details></attributes>
<note><pitch><step>E</step><octave>3</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type><staff>1</staff></note>
<backup><duration>4</duration></backup>
<note><pitch><step>E</step><octave>3</octave></pitch><duration>4</duration><voice>5</voice><type>whole</type><staff>2</staff><notations><technical><string>4</string><fret>2</fret></technical></notations></note>
</measure></part>
<part id="P2"><measure number="1"><attributes><divisions>1</divisions><staves>2</staves><clef number="1"><sign>G</sign><line>2</line></clef><clef number="2"><sign>F</sign><line>4</line></clef></attributes>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type><staff>1</staff></note>
<backup><duration>4</duration></backup>
<note><pitch><step>C</step><octave>3</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type><staff>2</staff></note>
</measure></part></score-partwise>"#;
    let p = musicxml(xml.as_bytes()).unwrap();
    let m = &p.movements[0];
    assert_eq!(m.lanes.len(), 3, "the tab staff is not a staff of its own");
    let gtr = p.instrument(m.lanes[0].changes[0].instrument).unwrap();
    assert_eq!((gtr.tuning.as_slice(), gtr.clef.as_str()), (&[38u8, 45][..], "treble_8"));
    assert_eq!(names(&m.lanes[0].voices[0].events), ["E3"]);
    // The tab staff's string goes to the note; the capo to the instrument.
    assert_eq!((m.lanes[0].voices[0].events[0].strings.as_slice(), gtr.capo), (&[4u8][..], 2));
    // The capo comes back out of MusicXML export.
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains("<capo>2</capo>"), "{out}");
    // The piano's voice 1 on each staff: no cross-staff notes.
    assert!(m.cross.is_empty());
    assert_eq!(names(&m.lanes[2].voices[0].events), ["C3"]);
}

/// One part, one bar of 4/4 holding `note` (a `<note>` element's contents).
fn one_bar(attributes: &str, note: &str) -> Vec<u8> {
    format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Flute</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>1</divisions>{attributes}</attributes>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><type>whole</type></note>
<note>{note}</note></measure></part></score-partwise>"#
    )
    .into_bytes()
}

#[test]
fn damaged_values_stay_within_bounds() {
    // A duration of two billion quarters, a staff number of a million, a
    // time signature of a million beats, an octave of 100: read as at most
    // 16 whole notes, the eighth staff, 64 beats and octave 9, so the piece
    // stays a size that can be shown.
    let cases = [
        ("<time><beats>4</beats><beat-type>4</beat-type></time>", "<pitch><step>D</step><octave>5</octave></pitch><duration>2147483648</duration><type>half</type>"),
        ("<time><beats>4</beats><beat-type>4</beat-type></time>", "<pitch><step>D</step><octave>5</octave></pitch><duration>2</duration><type>half</type><staff>999999</staff>"),
        ("<time><beats>999999</beats><beat-type>4</beat-type></time>", "<pitch><step>D</step><octave>5</octave></pitch><duration>2</duration><type>half</type>"),
        ("<time><beats>4</beats><beat-type>4</beat-type></time>", "<pitch><step>D</step><octave>100</octave></pitch><duration>2</duration><type>half</type>"),
    ];
    for (attributes, note) in cases {
        let p = musicxml(&one_bar(attributes, note)).expect("imports");
        let m = &p.movements[0];
        assert!(m.length <= f(32, 1), "{note}: {:?}", m.length);
        assert!(m.lanes.len() <= 8, "{note}: {} staves", m.lanes.len());
        let octaves = m.lanes.iter().flat_map(|l| l.voices.iter().flat_map(|v| v.events.iter().flat_map(|e| e.heads.iter().map(|h| h.pitch.octave))));
        assert!(octaves.into_iter().all(|o| (-1..=9).contains(&o)), "{note}");
    }
}

/// A hidden time signature (`print-object="no"`): it counts the bars but
/// is not shown, both ways.
#[test]
fn hidden_time_signatures_import_and_survive_a_round_trip() {
    let bar = |n: usize, time: &str| {
        format!("<measure number=\"{n}\"><attributes>{}{time}</attributes><note><pitch><step>C</step><octave>5</octave></pitch><duration>6</duration><voice>1</voice><type>whole</type><dot/></note></measure>", if n == 1 { "<divisions>1</divisions><clef><sign>G</sign><line>2</line></clef>" } else { "" })
    };
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Voice</part-name></score-part></part-list><part id="P1">{}{}</part></score-partwise>"#,
        bar(1, r#"<time print-object="no"><beats>6</beats><beat-type>4</beat-type></time>"#),
        bar(2, ""),
    );
    let check = |p: &Project| {
        let m: Vec<(i64, i64, bool)> = p.movements[0].meter.iter().map(|m| (m.num, m.den, m.hidden)).collect();
        assert_eq!(m, [(6, 4, true)]);
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains(r#"<time print-object="no">"#));
    check(&musicxml(out.as_bytes()).unwrap());
}

/// The clefs and C / ¢ survive MusicXML both ways.
#[test]
fn clefs_and_time_symbols_survive_a_round_trip() {
    for (sign, line, octave, name) in [("G", 1, 0, "french"), ("C", 1, 0, "soprano"), ("C", 2, 0, "mezzosoprano"), ("C", 5, 0, "baritone"), ("F", 3, 0, "varbaritone"), ("F", 5, 0, "subbass"), ("G", 2, 1, "treble^8"), ("G", 2, -2, "treble_15"), ("F", 4, 1, "bass^8"), ("F", 4, -2, "bass_15")] {
        let oct = if octave != 0 { format!("<clef-octave-change>{octave}</clef-octave-change>") } else { String::new() };
        let xml = format!(
            r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>X</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><time symbol="cut"><beats>2</beats><beat-type>2</beat-type></time><clef><sign>{sign}</sign><line>{line}</line>{oct}</clef></attributes><note><pitch><step>C</step><octave>4</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note></measure></part></score-partwise>"#
        );
        let check = |p: &Project| {
            assert_eq!(p.instruments[0].clef, name, "{sign} {line} {octave}");
            let m = &p.movements[0].meter[0];
            assert!(m.common && (m.num, m.den) == (2, 2), "cut time");
        };
        let p = musicxml(xml.as_bytes()).unwrap();
        check(&p);
        let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
        assert!(out.contains(r#"symbol="cut""#));
        check(&musicxml(out.as_bytes()).unwrap());
    }
}

/// Trill lines, glissandi and tremolos between notes survive MusicXML both
/// ways (the tremolo's notes written at their combined value).
#[test]
fn trill_lines_glissandi_and_tremolos_survive_a_round_trip() {
    use corinzia_model::LineKind;
    use corinzia_score::score::span;
    let n = |step: &str, oct: u8, ty: &str, notations: &str| format!("<note><pitch><step>{step}</step><octave>{oct}</octave></pitch><duration>1</duration><voice>1</voice><type>{ty}</type><notations>{notations}</notations></note>");
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>V</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>{}{}{}{}</measure></part></score-partwise>"#,
        n("C", 5, "quarter", r#"<ornaments><trill-mark/><wavy-line type="start"/><wavy-line type="stop"/></ornaments>"#),
        n("G", 4, "quarter", r#"<glissando type="start" line-type="solid"/>"#),
        n("C", 4, "half", r#"<glissando type="stop" line-type="solid"/><ornaments><tremolo type="start">3</tremolo></ornaments>"#),
        n("E", 4, "half", r#"<ornaments><tremolo type="stop">3</tremolo></ornaments>"#),
    );
    let check = |p: &Project| {
        let l = &p.movements[0].lanes[0];
        assert!(l.lines.iter().any(|x| x.kind == LineKind::Trill && x.from == Frac::ZERO), "{:?}", l.lines);
        let evs = &l.voices[0].events;
        assert!(evs[1].spans & span::GLISS != 0);
        assert!(evs[2].spans & span::TREM_PAIR != 0 && evs[3].spans & span::TREM_PAIR == 0);
        assert!(evs[0].articulations & art::TRILL == 0, "the line is the trill");
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains(r#"<wavy-line type="start"/>"#) && out.contains(r#"<glissando type="start""#) && out.contains(r#"<tremolo type="start">3</tremolo>"#));
    assert!(out.contains("<type>half</type>"), "a tremolo's quarters written as halves");
    check(&musicxml(out.as_bytes()).unwrap());
}

/// Tremolo strokes (on a note and between two) and wavy glissandi survive
/// MusicXML both ways; a glissando without a line type is wavy.
#[test]
fn tremolo_strokes_and_wavy_glissandi_survive_a_round_trip() {
    use corinzia_score::score::span;
    let n = |step: &str, oct: u8, ty: &str, notations: &str| format!("<note><pitch><step>{step}</step><octave>{oct}</octave></pitch><duration>1</duration><voice>1</voice><type>{ty}</type><notations>{notations}</notations></note>");
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>V</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>{}{}{}{}</measure></part></score-partwise>"#,
        n("C", 5, "quarter", r#"<ornaments><tremolo type="single">1</tremolo></ornaments>"#),
        n("G", 4, "quarter", r#"<glissando type="start"/>"#),
        n("C", 4, "half", r#"<glissando type="stop"/><ornaments><tremolo type="start">2</tremolo></ornaments>"#),
        n("E", 4, "half", r#"<ornaments><tremolo type="stop">2</tremolo></ornaments>"#),
    );
    let check = |p: &Project| {
        let evs = &p.movements[0].lanes[0].voices[0].events;
        assert!(evs[0].articulations & art::TREMOLO != 0 && span::strokes(evs[0].spans) == 1);
        assert!(evs[1].spans & span::GLISS != 0 && evs[1].spans & span::WAVY != 0);
        assert!(evs[2].spans & span::TREM_PAIR != 0 && span::strokes(evs[2].spans) == 2);
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains(r#"<tremolo type="single">1</tremolo>"#) && out.contains(r#"line-type="wavy""#) && out.contains(r#"<tremolo type="start">2</tremolo>"#), "{out}");
    check(&musicxml(out.as_bytes()).unwrap());
}

/// Let-ring ties, cresc. in words and rit. lines survive MusicXML both ways.
#[test]
fn let_ring_cresc_words_and_rit_survive_a_round_trip() {
    let xml = r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>P</part-name></score-part></part-list><part id="P1">
<measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>
<direction placement="above"><direction-type><metronome><beat-unit>quarter</beat-unit><per-minute>100</per-minute></metronome></direction-type><sound tempo="100"/></direction>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type><notations><tied type="let-ring"/></notations></note>
<direction placement="below"><direction-type><words>cresc.</words></direction-type><direction-type><dashes type="start"/></direction-type></direction>
<note><pitch><step>D</step><octave>5</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
<note><pitch><step>E</step><octave>5</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note>
<direction><direction-type><dashes type="stop"/></direction-type></direction>
<note><pitch><step>F</step><octave>5</octave></pitch><duration>1</duration><voice>1</voice><type>quarter</type></note></measure>
<measure number="2"><direction placement="above"><direction-type><words>rit.</words></direction-type><direction-type><dashes type="start"/></direction-type></direction>
<note><pitch><step>G</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note></measure>
<measure number="3"><direction placement="above"><direction-type><dashes type="stop"/></direction-type></direction>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note></measure></part></score-partwise>"#;
    let check = |p: &Project| {
        let m = &p.movements[0];
        let evs = &m.lanes[0].voices[0].events;
        assert!(evs[0].spans & span::LET_RING != 0, "let ring");
        assert!(evs[1].spans & span::CRESC_START != 0 && evs[1].spans & span::TEXT_HAIRPIN != 0, "cresc. in words: {:b}", evs[1].spans);
        assert!(evs[3].spans & span::HAIRPIN_END != 0, "ends at its stop");
        assert!(m.tempo.iter().any(|t| t.ramp && t.text == "rit." && t.at == Frac::int(1)), "{:?}", m.tempo);
        assert!(m.tempo.iter().any(|t| t.at == Frac::int(2) && t.mark_hidden && t.bpm < 100.0), "{:?}", m.tempo);
        assert!(m.lanes[0].texts.is_empty(), "the words are the marks, not texts: {:?}", m.lanes[0].texts);
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    check(&musicxml(out.as_bytes()).unwrap());
}

/// Bar repeats and slashes (measure styles) survive MusicXML both ways.
#[test]
fn bar_repeats_and_slashes_survive_a_round_trip() {
    use corinzia_model::LineKind;
    let bar = |n: u32, style: &str| format!("<measure number=\"{n}\">{}<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note></measure>", if style.is_empty() { String::new() } else { format!("<attributes>{style}</attributes>") });
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>V</part-name></score-part></part-list><part id="P1"><measure number="0"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes><note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note></measure>{}{}{}{}</part></score-partwise>"#,
        bar(1, r#"<measure-style><measure-repeat type="start" slashes="1">1</measure-repeat></measure-style>"#),
        bar(2, r#"<measure-style><measure-repeat type="stop"/></measure-style><measure-style><slash type="start"/></measure-style>"#),
        bar(3, ""),
        bar(4, r#"<measure-style><slash type="stop"/></measure-style>"#),
    );
    let check = |p: &Project| {
        let lines = &p.movements[0].lanes[0].lines;
        assert!(lines.iter().any(|l| l.kind == LineKind::BarRepeat(1) && l.from == Frac::int(1) && l.to == Frac::int(2)), "{lines:?}");
        assert!(lines.iter().any(|l| l.kind == LineKind::Slash && l.from == Frac::int(2) && l.to == Frac::int(4)), "{lines:?}");
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains(r#"<measure-repeat type="start" slashes="1">1</measure-repeat>"#) && out.contains(r#"<slash type="stop"/>"#), "{out}");
    check(&musicxml(out.as_bytes()).unwrap());
}

/// Chord diagrams, figured bass, Roman numerals and harp pedals survive
/// MusicXML both ways.
#[test]
fn fret_diagrams_figures_numerals_and_harp_pedals_survive_a_round_trip() {
    use corinzia_model::SymbolKind;
    let note = r#"<note><pitch><step>C</step><octave>3</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note>"#;
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>V</part-name></score-part></part-list><part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>F</sign><line>4</line></clef></attributes>{}{}{}{}{note}</measure></part></score-partwise>"#,
        r#"<harmony><root><root-step>C</root-step></root><kind>major</kind><frame><frame-strings>6</frame-strings><frame-frets>4</frame-frets><frame-note><string>5</string><fret>3</fret></frame-note><frame-note><string>4</string><fret>2</fret></frame-note><frame-note><string>3</string><fret>0</fret></frame-note><frame-note><string>2</string><fret>1</fret></frame-note><frame-note><string>1</string><fret>0</fret></frame-note></frame></harmony>"#,
        r#"<harmony><numeral><numeral-root text="V6/5">5</numeral-root></numeral><kind>none</kind></harmony>"#,
        r#"<figured-bass><figure><figure-number>6</figure-number></figure><figure><prefix>sharp</prefix><figure-number>4</figure-number></figure></figured-bass>"#,
        r#"<direction placement="below"><direction-type><harp-pedals><pedal-tuning><pedal-step>D</pedal-step><pedal-alter>0</pedal-alter></pedal-tuning><pedal-tuning><pedal-step>C</pedal-step><pedal-alter>1</pedal-alter></pedal-tuning><pedal-tuning><pedal-step>B</pedal-step><pedal-alter>-1</pedal-alter></pedal-tuning><pedal-tuning><pedal-step>E</pedal-step><pedal-alter>0</pedal-alter></pedal-tuning><pedal-tuning><pedal-step>F</pedal-step><pedal-alter>0</pedal-alter></pedal-tuning><pedal-tuning><pedal-step>G</pedal-step><pedal-alter>0</pedal-alter></pedal-tuning><pedal-tuning><pedal-step>A</pedal-step><pedal-alter>0</pedal-alter></pedal-tuning></harp-pedals></direction-type></direction>"#,
    );
    let check = |p: &Project| {
        let mut got: Vec<(SymbolKind, String)> = p.movements[0].lanes[0].chords.iter().map(|c| (c.kind, c.text.clone())).collect();
        got.sort_by_key(|g| g.0.code());
        assert_eq!(
            got,
            [
                (SymbolKind::Figures, "6 #4".to_string()),
                (SymbolKind::Fret, "C x32010".to_string()),
                (SymbolKind::Harp, "D C# Bb | E F G A".to_string()),
                (SymbolKind::Roman, "V6/5".to_string()),
            ]
        );
    };
    let p = musicxml(xml.as_bytes()).unwrap();
    check(&p);
    let out = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    assert!(out.contains("<frame>") && out.contains("<figured-bass>") && out.contains("<numeral-root text=\"V6/5\">5</numeral-root>") && out.contains("<harp-pedals>"), "{out}");
    check(&musicxml(out.as_bytes()).unwrap());
}

#[test]
fn a_choirs_basses_sing() {
    // An SATB score whose last part is "Basses", with lyrics.
    let part = |id: &str, name: &str| format!(r#"<score-part id="{id}"><part-name>{name}</part-name></score-part>"#);
    let music = |id: &str| format!(r#"<part id="{id}"><measure number="1"><attributes><divisions>1</divisions><clef><sign>F</sign><line>4</line></clef></attributes><note><pitch><step>G</step><octave>2</octave></pitch><duration>4</duration><type>whole</type><lyric><text>Ah</text></lyric></note></measure></part>"#);
    let xml = format!(
        r#"<?xml version="1.0"?><score-partwise version="3.1"><part-list>{}{}</part-list>{}{}</score-partwise>"#,
        part("P1", "Tenors"),
        part("P2", "Basses"),
        music("P1"),
        music("P2")
    );
    let p = corinzia_import::musicxml_str(&xml).unwrap();
    let kinds: Vec<&str> = p.instruments.iter().map(|i| i.kind.map(|k| k.id).unwrap_or("?")).collect();
    assert_eq!(kinds, ["tenor", "bass-voice"]);
    assert_eq!(p.instruments[1].players, None, "a choir's basses are not a string section");
}
