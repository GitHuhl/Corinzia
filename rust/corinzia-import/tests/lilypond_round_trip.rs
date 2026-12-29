//! The round trip: a score written as LilyPond by the export and read back
//! by the LilyPond import is the same music. Notes are compared as they
//! sound (tied pieces joined, rests left out), with their marks, words and
//! the movement's keys, meters, tempi, barlines, endings and rehearsal
//! marks. What differs is listed, and any difference fails.

#[path = "../../corinzia-layout/tests/common/mod.rs"]
mod common;

use corinzia_export::lilypond::{score as ly, Options};
use corinzia_import::{lilypond_str, musicxml_str};
use corinzia_score::score::{span, BarKind, Score};
use corinzia_score::Frac;
use std::collections::BTreeMap;
use std::fmt::Write;

/// A note as it sounds: start, length, pitches; marks, dynamic, syllables,
/// lines it starts or ends; its graces (pitches, slashed); fingers.
type Sounding = (Frac, Frac, Vec<(u8, i8, i8)>, u32, Option<String>, Vec<String>, u16, Vec<(Vec<(u8, i8, i8)>, bool)>, Vec<u8>);

/// Each staff's voices: their notes as they sound.
fn sounding(s: &Score) -> Vec<Vec<Vec<Sounding>>> {
    s.parts
        .iter()
        .map(|part| {
            part.voices
                .iter()
                .map(|v| {
                    let mut out: Vec<Sounding> = Vec::new();
                    let mut held: Vec<(u8, i8, i8)> = Vec::new();
                    for e in &v.events {
                        if e.pitches.is_empty() {
                            held.clear();
                            continue;
                        }
                        let ps: Vec<(u8, i8, i8)> = e.pitches.iter().map(|p| (p.step, p.alter, p.octave)).collect();
                        let carried = !held.is_empty() && ps.iter().all(|p| held.contains(p));
                        held = e.pitches.iter().filter(|p| p.tie).map(|p| (p.step, p.alter, p.octave)).collect();
                        if carried {
                            if let Some(last) = out.last_mut() {
                                if last.0 + last.1 == e.start {
                                    last.1 = last.1 + e.dur;
                                    last.3 |= e.art;
                                    continue;
                                }
                            }
                        }
                        let words = e.lyrics.iter().map(|l| format!("{}:{}", l.verse, l.text)).collect();
                        // Beams, ties and the like are the engraver's; the
                        // lines that sound or show are kept.
                        let mut spans = e.spans & (span::GLISS | span::CRESC_START | span::DIM_START | span::HAIRPIN_END | span::LET_RING);
                        // (Both starts on one note draw a crescendo.)
                        if spans & span::CRESC_START != 0 {
                            spans &= !span::DIM_START;
                        }
                        let graces = e.graces.iter().map(|g| (g.pitches.iter().map(|p| (p.step, p.alter, p.octave)).collect(), g.slash)).collect();
                        let fingers = if e.fingering.iter().any(|f| *f > 0) { e.fingering.clone() } else { vec![] };
                        out.push((e.start, e.dur, ps, e.art, e.dynamic.clone(), words, spans, graces, fingers));
                    }
                    out
                })
                .filter(|v| !v.is_empty())
                .collect()
        })
        .collect()
}

fn frac(f: Frac) -> String {
    format!("{}/{}", f.num, f.den)
}

/// What differs between two scores, line by line.
fn differences(a: &Score, b: &Score) -> Vec<String> {
    let mut out = Vec::new();
    macro_rules! same {
        ($what:expr, $x:expr, $y:expr) => {
            if $x != $y {
                out.push(format!("{}: {:?} became {:?}", $what, $x, $y));
            }
        };
    }
    same!("parts", a.parts.len(), b.parts.len());
    same!("keys", a.keys.iter().map(|k| (frac(k.at), k.fifths, k.minor)).collect::<Vec<_>>(), b.keys.iter().map(|k| (frac(k.at), k.fifths, k.minor)).collect::<Vec<_>>());
    same!("meters", a.meter.iter().map(|m| (frac(m.at), m.num, m.den, m.pickup)).collect::<Vec<_>>(), b.meter.iter().map(|m| (frac(m.at), m.num, m.den, m.pickup)).collect::<Vec<_>>());
    // (A movement always has a tempo; a score may not.)
    if !a.tempo.is_empty() {
        same!("tempi", a.tempo.iter().map(|t| (frac(t.at), t.bpm.round() as i64, t.text.clone())).collect::<Vec<_>>(), b.tempo.iter().map(|t| (frac(t.at), t.bpm.round() as i64, t.text.clone())).collect::<Vec<_>>());
    }
    // (A final barline at the end is what Corinzia draws there anyway.)
    let bars = |s: &Score| s.barlines.iter().filter(|x| !(x.at == s.length && matches!(x.kind, BarKind::Final))).map(|x| (frac(x.at), format!("{:?}", x.kind))).collect::<Vec<_>>();
    same!("barlines", bars(a), bars(b));
    same!("endings", a.endings.iter().map(|e| (frac(e.from), frac(e.to), e.numbers.clone())).collect::<Vec<_>>(), b.endings.iter().map(|e| (frac(e.from), frac(e.to), e.numbers.clone())).collect::<Vec<_>>());
    same!("navigation", a.navigation.iter().map(|n| (frac(n.at), format!("{:?}", n.kind))).collect::<Vec<_>>(), b.navigation.iter().map(|n| (frac(n.at), format!("{:?}", n.kind))).collect::<Vec<_>>());
    same!("breaks", a.breaks, b.breaks);
    same!("rehearsal marks", a.marks.iter().map(|m| frac(*m)).collect::<Vec<_>>(), b.marks.iter().map(|m| frac(*m)).collect::<Vec<_>>());
    let slurs = |s: &Score| {
        let mut at: BTreeMap<u64, (usize, String)> = BTreeMap::new();
        for (k, part) in s.parts.iter().enumerate() {
            for v in &part.voices {
                // A tied piece belongs to the note it carries on.
                let mut held: Vec<(u8, i8, i8)> = Vec::new();
                let mut from = Frac::ZERO;
                let mut end = Frac::ZERO;
                for e in &v.events {
                    let ps: Vec<(u8, i8, i8)> = e.pitches.iter().map(|p| (p.step, p.alter, p.octave)).collect();
                    let carried = !held.is_empty() && !ps.is_empty() && ps.iter().all(|p| held.contains(p)) && end == e.start;
                    if !carried {
                        from = e.start;
                    }
                    held = e.pitches.iter().filter(|p| p.tie).map(|p| (p.step, p.alter, p.octave)).collect();
                    end = e.start + e.dur;
                    at.insert(e.id, (k, frac(from)));
                }
            }
        }
        let mut out: Vec<_> = s.slurs.iter().map(|sl| (at.get(&sl.from).cloned(), at.get(&sl.to).cloned(), sl.dir)).collect();
        out.sort();
        out
    };
    let (la, lb) = (slurs(a), slurs(b));
    let lost: Vec<_> = la.iter().filter(|x| !lb.contains(x)).take(8).collect();
    let found: Vec<_> = lb.iter().filter(|x| !la.contains(x)).take(8).collect();
    if !lost.is_empty() || !found.is_empty() {
        out.push(format!("slurs ({} became {}): lost {lost:?}, new {found:?}", la.len(), lb.len()));
    }
    for (k, (pa, pb)) in a.parts.iter().zip(&b.parts).enumerate() {
        // A staff's clef, or a change to another at its start.
        let clefs = |p: &corinzia_score::score::Part| {
            let first = p.clefs.iter().find(|c| c.at == Frac::ZERO).map_or(p.clef.clone(), |c| c.clef.clone());
            (first, p.clefs.iter().filter(|c| c.at > Frac::ZERO).map(|c| (frac(c.at), c.clef.clone())).collect::<Vec<_>>())
        };
        same!(format!("staff {k} clefs"), clefs(pa), clefs(pb));
        // ("Bb" and "B♭" are one chord.)
        let chords = |p: &corinzia_score::score::Part| p.chords.iter().map(|c| (frac(c.at), corinzia_edit::parse_chord(&c.text).unwrap_or(c.text.clone()))).collect::<Vec<_>>();
        same!(format!("staff {k} chord symbols"), chords(pa), chords(pb));
        same!(format!("staff {k} lines"), pa.lines.iter().map(|l| (frac(l.from), frac(l.to), format!("{:?}", l.kind))).collect::<Vec<_>>(), pb.lines.iter().map(|l| (frac(l.from), frac(l.to), format!("{:?}", l.kind))).collect::<Vec<_>>());
        // (A grand staff is named once.)
        if k == 0 || !a.parts[k - 1].brace {
            same!(format!("staff {k} name"), (&pa.name, &pa.abbr), (&pb.name, &pb.abbr));
        }
        same!(format!("staff {k} tuplets"), pa.voices.iter().map(|v| v.tuplets.iter().map(|t| (frac(t.start), frac(t.length), t.actual, t.normal)).collect::<Vec<_>>()).filter(|t| !t.is_empty()).collect::<Vec<_>>(), pb.voices.iter().map(|v| v.tuplets.iter().map(|t| (frac(t.start), frac(t.length), t.actual, t.normal)).collect::<Vec<_>>()).filter(|t| !t.is_empty()).collect::<Vec<_>>());
        let mut ta: Vec<String> = pa.texts.iter().map(|t| format!("{} {}", frac(t.at), t.text)).collect();
        let mut tb: Vec<String> = pb.texts.iter().map(|t| format!("{} {}", frac(t.at), t.text)).collect();
        ta.sort();
        tb.sort();
        same!(format!("staff {k} texts"), ta, tb);
    }
    let (sa, sb) = (sounding(a), sounding(b));
    for (k, (va, vb)) in sa.iter().zip(&sb).enumerate() {
        same!(format!("staff {k} voices"), va.len(), vb.len());
        for (v, (na, nb)) in va.iter().zip(vb).enumerate() {
            let at: BTreeMap<Frac, &Sounding> = nb.iter().map(|n| (n.0, n)).collect();
            let mut shown = 0;
            for n in na {
                let m = at.get(&n.0).copied();
                if m != Some(n) && shown < 8 {
                    shown += 1;
                    out.push(format!("staff {k} voice {v} at {}: {n:?} became {m:?}", frac(n.0)));
                }
            }
            if na.len() != nb.len() {
                out.push(format!("staff {k} voice {v}: {} notes became {}", na.len(), nb.len()));
            }
        }
    }
    out
}

fn round_trip(name: &str, s: &Score) {
    let text = ly(s, &Options::default());
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("round-trip");
    std::fs::create_dir_all(&dir).ok();
    std::fs::write(dir.join(format!("{name}.ly")), &text).ok();
    let p = lilypond_str(&text).unwrap_or_else(|e| panic!("{name}: the import refused the export: {e}"));
    let back = corinzia_model::notation::score(&p, &p.movements[0]);
    let diffs = differences(s, &back);
    let mut report = String::new();
    for d in &diffs {
        let _ = writeln!(report, "{d}");
    }
    std::fs::write(dir.join(format!("{name}.txt")), &report).ok();
    assert!(diffs.is_empty(), "{name} came back different ({} differences, written to {}):\n{}", diffs.len(), dir.join(format!("{name}.txt")).display(), diffs.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}

fn check(name: &str, xml: &str) {
    let p = musicxml_str(xml).expect("imports");
    let s = corinzia_model::notation::score(&p, &p.movements[0]);
    round_trip(name, &s);
}

#[test]
fn the_musicxml_test_file_comes_back() {
    check("features", include_str!("data/features.musicxml"));
}

#[test]
fn the_demo_pieces_come_back() {
    for (name, xml) in [
        ("old-hundredth", include_str!("../../../assets/demo/old-hundredth.musicxml")),
        ("who-has-seen-the-wind", include_str!("../../../assets/demo/who-has-seen-the-wind.musicxml")),
        ("scherzino", include_str!("../../../assets/demo/scherzino.musicxml")),
        ("cafe-at-dusk", include_str!("../../../assets/demo/cafe-at-dusk.musicxml")),
        ("festival-prelude", include_str!("../../../assets/demo/festival-prelude.musicxml")),
        ("beethoven-op18-1", include_str!("../../../assets/demo/beethoven-op18-1.musicxml")),
    ] {
        check(name, xml);
    }
}

#[test]
fn the_stress_score_comes_back() {
    round_trip("stress", &common::scores::stress_score());
}

#[test]
fn the_corpus_comes_back() {
    for (name, s) in common::scores::corpus() {
        round_trip(&format!("corpus-{}", name.replace(' ', "-")), &s);
    }
}

/// A divided section: "div." over bars 2–3 on a division staff, then over
/// bar 5 written on one staff as voices; a division staff with nothing
/// of its own (one-staff only) in a second section.
#[test]
fn divisi_comes_back() {
    use corinzia_model::DivisiSpan;
    let ly_in = r#"\score { <<
        \new Staff \with { instrumentName = "Violins" } { c''4 d'' e'' f'' | g''1 | a''1 | g''2 e''2 | c''1 | c''1 }
        \new Staff \with { instrumentName = "Violas" } { c'1 | d'1 | e'1 | f'1 | e'1 | c'1 }
    >> }"#;
    let mut p = lilypond_str(ly_in).expect("imports");
    let m = &mut p.movements[0];
    let bar = |n: i64| Frac::new(n, 1);
    // Violins: bars 2-3 on a staff of their own, bar 5 as voices.
    let mut div = m.lanes[0].clone();
    div.division = 2;
    let v1 = &m.lanes[0].voices[0];
    let mut events: Vec<_> = (*v1.events).clone();
    for (i, e) in events.iter_mut().enumerate() {
        e.id = 9000 + i as u64;
        for (k, h) in e.heads.iter_mut().enumerate() {
            h.id = 9500 + 10 * i as u64 + k as u64;
            h.pitch.octave -= 1;
        }
        if !(e.start >= bar(1) && e.start < bar(3) || e.start >= bar(4) && e.start < bar(5)) {
            e.heads.clear();
        }
    }
    div.voices = vec![corinzia_model::Voice { id: 8999, index: 1, events: std::sync::Arc::new(events), tuplets: vec![] }];
    div.texts.clear();
    m.lanes[0].divisi = vec![
        DivisiSpan { id: 8001, from: bar(1), to: bar(3), parts: 2, one_staff: false },
        DivisiSpan { id: 8002, from: bar(4), to: bar(5), parts: 2, one_staff: true },
    ];
    m.lanes.insert(1, div);
    let s = corinzia_model::notation::score(&p, &p.movements[0]);
    assert_eq!(s.parts.len(), 3);
    assert_eq!((s.parts[1].division, s.parts[1].divisi.clone()), (2, vec![(bar(1), bar(3))]));
    assert!(s.parts[0].voices.len() == 2, "bar 5 written on the main staff as two voices");
    let texts: Vec<_> = s.parts[0].texts.iter().map(|t| (t.at, t.text.clone())).collect();
    assert!(texts.contains(&(bar(1), "div.".into())) && texts.contains(&(bar(3), "unis.".into())) && texts.contains(&(bar(5), "unis.".into())));
    round_trip("divisi", &s);
    // Read back, the same divisi.
    let back = lilypond_str(&ly(&s, &Options::default())).unwrap();
    let lanes = &back.movements[0].lanes;
    assert_eq!(lanes[1].division, 2);
    assert_eq!(lanes[0].divisi.iter().map(|d| (d.from, d.to, d.parts, d.one_staff)).collect::<Vec<_>>(), vec![(bar(1), bar(3), 2, false), (bar(4), bar(5), 2, true)]);
}

/// Violins and violas; the violins divided (a division staff under them)
/// over `staves`, and on one staff as voices over `one`.
fn divided(staves: (Frac, Frac), one: (Frac, Frac)) -> corinzia_model::Project {
    use corinzia_model::DivisiSpan;
    let ly_in = r#"\score { <<
        \new Staff \with { instrumentName = "Violins" } { c''4 d'' e'' f'' | g''4 a'' b'' a'' | a''4 g'' f'' e'' | g''2 e''2 | c''4 d'' e'' f'' | c''1 }
        \new Staff \with { instrumentName = "Violas" } { c'1 | d'1 | e'1 | f'1 | e'1 | c'1 }
    >> }"#;
    let mut p = lilypond_str(ly_in).expect("imports");
    let m = &mut p.movements[0];
    let mut div = m.lanes[0].clone();
    div.division = 2;
    let mut events: Vec<_> = (*m.lanes[0].voices[0].events).clone();
    for (i, e) in events.iter_mut().enumerate() {
        e.id = 9000 + i as u64;
        for (k, h) in e.heads.iter_mut().enumerate() {
            h.id = 9500 + 10 * i as u64 + k as u64;
            h.pitch.octave -= 1;
        }
        let inside = |(a, b): (Frac, Frac)| e.start >= a && e.start < b;
        if !(inside(staves) || inside(one)) {
            e.heads.clear();
        }
    }
    div.voices = vec![corinzia_model::Voice { id: 8999, index: 1, events: std::sync::Arc::new(events), tuplets: vec![] }];
    div.texts.clear();
    m.lanes[0].divisi = vec![
        DivisiSpan { id: 8001, from: staves.0, to: staves.1, parts: 2, one_staff: false },
        DivisiSpan { id: 8002, from: one.0, to: one.1, parts: 2, one_staff: true },
    ];
    m.lanes.insert(1, div);
    p
}

fn spans(p: &corinzia_model::Project) -> Vec<(Frac, Frac, u8, bool)> {
    p.movements[0].lanes[0].divisi.iter().map(|d| (d.from, d.to, d.parts, d.one_staff)).collect()
}

/// A divisi starting and ending inside bars (beat 3 of bar 1 to beat 2
/// of bar 3; beat 2 to beat 4 of bar 5) comes back where it was.
#[test]
fn divisi_at_any_beat_comes_back() {
    let q = |n: i64| Frac::new(n, 4);
    let p = divided((q(2), q(9)), (q(17), q(19)));
    let s = corinzia_model::notation::score(&p, &p.movements[0]);
    let texts: Vec<_> = s.parts[0].texts.iter().map(|t| (t.at, t.text.clone())).collect();
    assert!(texts.contains(&(q(2), "div.".into())) && texts.contains(&(q(9), "unis.".into())) && texts.contains(&(q(19), "unis.".into())), "{texts:?}");
    round_trip("divisi-any-beat", &s);
    let back = lilypond_str(&ly(&s, &Options::default())).unwrap();
    assert_eq!(spans(&back), spans(&p));
}

/// Through MusicXML: the division staff (a part named "2.") comes back as
/// the violins' division, not a player of its own, with both divisi; a
/// part with "div." and "unis." words over two voices is divided on one
/// staff.
#[test]
fn divisi_comes_back_through_musicxml() {
    let p = divided((Frac::new(1, 1), Frac::new(3, 1)), (Frac::new(4, 1), Frac::new(5, 1)));
    let xml = corinzia_perform::musicxml(&p, &p.movements[0]).unwrap();
    let back = musicxml_str(&xml).unwrap();
    let lanes = &back.movements[0].lanes;
    assert_eq!(lanes.len(), 3);
    assert_eq!((lanes[1].division, lanes[1].player == lanes[0].player), (2, true));
    assert_eq!(back.players.len(), 2);
    assert_eq!(spans(&back), spans(&p));
    let words = r#"<?xml version="1.0"?><score-partwise version="4.0"><part-list><score-part id="P1"><part-name>Violin I</part-name></score-part></part-list>
<part id="P1"><measure number="1"><attributes><divisions>1</divisions><time><beats>4</beats><beat-type>4</beat-type></time><clef><sign>G</sign><line>2</line></clef></attributes>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note></measure>
<measure number="2"><direction placement="above"><direction-type><words>div.</words></direction-type></direction>
<note><pitch><step>E</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note><backup><duration>4</duration></backup>
<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration><voice>2</voice><type>whole</type></note></measure>
<measure number="3"><direction placement="above"><direction-type><words>unis.</words></direction-type></direction>
<note><pitch><step>D</step><octave>5</octave></pitch><duration>4</duration><voice>1</voice><type>whole</type></note></measure></part></score-partwise>"#;
    let p = musicxml_str(words).unwrap();
    assert_eq!(spans(&p), vec![(Frac::new(1, 1), Frac::new(2, 1), 2, true)]);
    assert!(p.movements[0].lanes[0].texts.iter().all(|t| t.text != "div." && t.text != "unis."));
}

/// Bars inserted before a divisi move it; inside it, widen it; deleted
/// inside it, narrow it; a divisi wholly deleted goes.
#[test]
fn divisi_follows_inserted_and_deleted_bars() {
    let bar = |n: i64| Frac::new(n, 1);
    let mut p = divided((bar(1), bar(3)), (bar(4), bar(5)));
    let m = &mut p.movements[0];
    corinzia_edit::insert_span(m, bar(0), bar(1));
    assert_eq!(m.lanes[0].divisi.iter().map(|d| (d.from, d.to)).collect::<Vec<_>>(), vec![(bar(2), bar(4)), (bar(5), bar(6))]);
    corinzia_edit::insert_span(m, bar(3), bar(2));
    assert_eq!(m.lanes[0].divisi.iter().map(|d| (d.from, d.to)).collect::<Vec<_>>(), vec![(bar(2), bar(6)), (bar(7), bar(8))]);
    corinzia_edit::delete_span(m, bar(3), bar(5));
    assert_eq!(m.lanes[0].divisi.iter().map(|d| (d.from, d.to)).collect::<Vec<_>>(), vec![(bar(2), bar(4)), (bar(5), bar(6))]);
    corinzia_edit::delete_span(m, bar(5), bar(6));
    assert_eq!(m.lanes[0].divisi.iter().map(|d| (d.from, d.to)).collect::<Vec<_>>(), vec![(bar(2), bar(4))]);
}
