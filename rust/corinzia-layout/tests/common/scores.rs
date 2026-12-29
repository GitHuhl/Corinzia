//! Scores the engraving tests share: the stress test and the corpus of
//! small scores (each about one thing).

use corinzia_layout::notation::score;
use corinzia_score::score::*;
use corinzia_score::Frac;

/// The score: a soprano with lyrics, a piano (two voices over a pedalled
/// left hand) and a percussion staff of every notehead shape, under tempo
/// and rehearsal marks, repeats and endings, navigation, a key change and a
/// change of meter.
pub fn stress_score() -> Score {
    let soprano = "d''8-.(\\f\\cr\\ly=Glo- e''-.\\ly=ri- fis''->\\ly=a g''--\\ly=in a''4)\\ff\\ly=ex- \\grace b''16 a''4\\fermata\\ly=cel- \
                   | \\tuplet 3/2 { b''8\\ly=sis a''\\ly=De- g''\\ly=o } fis''4\\trill\\ly=et e''8-1\\ly=in d''-2\\ly=ter- cis''4\\mordent\\ly=ra \
                   | <d'' fis'' a''>2\\arpeggio\\p\\decr b'4\\turn a'4\\! \
                   | a'16\\ff\\ly=pax b' cis''\\ly=ho- d'' e''\\ly=mi- fis'' g''\\ly=ni- a'' b''2\\breathe\\ly=bus \
                   | g''4\\upbow fis''\\downbow e''-^ d''-! \
                   | d''1\\fermata\\pp";
    let right = "<fis' a' d''>4-> <e' g' cis''> <d' fis' b'>2 | e''8 dis'' e'' fis'' g''4 gis'' | a''2 <a' cis'' e''>4. r8 \
                 | \\acciaccatura b''8 a''4 g''8 fis'' e''4 eis'' | fis''1 | <d'' fis'' a'' d'''>1";
    let inner = "a4 b cis' d' | cis'2 b | a1 | d'2 cis' | d'1 | a1";
    let left = "d,4\\mf fis, a, d | a,2 g, | fis,8 a, d fis a4 a, | b,4 cis d eis | d,1 | d,1";
    let drums = "f''8\\mp f'' d''4 a'8 a' e''4 | f''8 f'' d''4 a'8 a' e''4 | f''4 d'' a' e'' | f''8 f'' d''4 a'8 a' e''4 | f''2 d'' | e''1";
    let mut s = score(&[("treble", &[soprano]), ("treble", &[right, inner]), ("bass", &[left]), ("treble", &[drums])], (4, 4), 2);
    s.title = "Stress Test".into();
    for (p, (name, abbr)) in s.parts.iter_mut().zip([("Soprano", "S."), ("Piano", "Pno."), ("", ""), ("Percussion", "Perc.")]) {
        p.name = name.into();
        p.abbr = abbr.into();
    }
    s.parts[1].brace = true;
    // Every notehead shape: x, circled x, diamond, triangle.
    s.parts[3].head_shapes = vec![(3 + 7 * 5, 1), (2 + 7 * 5, 2), (1 + 7 * 5, 3), (5 + 7 * 4, 4)];
    s.tempo = vec![
        Tempo { id: ids::tempo(0), at: Frac::ZERO, bpm: 132.0, text: "Allegro".into(), ramp: false, hidden: false },
        Tempo { id: ids::tempo(1), at: Frac::int(4), bpm: 96.0, text: "Meno mosso".into(), ramp: false, hidden: false },
    ];
    s.marks = vec![Frac::int(1), Frac::int(4)];
    s.barlines = vec![
        Barline { at: Frac::int(1), kind: BarKind::RepeatStart },
        Barline { at: Frac::int(3), kind: BarKind::RepeatEnd },
        Barline { at: Frac::int(4), kind: BarKind::Double },
        Barline { at: Frac::int(5), kind: BarKind::RepeatBoth },
    ];
    s.endings = vec![Ending { from: Frac::int(2), to: Frac::int(3), numbers: vec![1] }, Ending { from: Frac::int(3), to: Frac::int(4), numbers: vec![2] }];
    s.navigation = vec![
        NavMark { id: 501, at: Frac::int(1), kind: Nav::Segno },
        NavMark { id: 502, at: Frac::int(3), kind: Nav::ToCoda },
        NavMark { id: 503, at: Frac::int(4), kind: Nav::DalSegno(NavTo::Coda) },
        NavMark { id: 504, at: Frac::int(5), kind: Nav::Coda },
    ];
    s.keys.push(Key { at: Frac::int(4), fifths: -1, minor: false });
    s.meter.push(Meter { at: Frac::int(4), num: 2, den: 2, pickup: false, beams: [0; 8], hidden: false, common: false });
    s.parts[0].texts = vec![Text { id: 601, at: Frac::ZERO, text: "dolce".into(), technique: false }, Text { id: 602, at: Frac::int(2), text: "molto espress.".into(), technique: false }];
    s.parts[1].texts = vec![Text { id: 603, at: Frac::int(1), text: "sim.".into(), technique: true }];
    s.parts[3].texts = vec![Text { id: 604, at: Frac::ZERO, text: "l.v.".into(), technique: true }];
    s.parts[1].chords = ["D", "A7/C♯", "Bm", "E7", "Asus4", "A", "D", "Gmaj7", "D/F♯", "Em7", "A7♭9", "D"]
        .iter()
        .enumerate()
        .map(|(i, t)| ChordSymbol { at: Frac::new(i as i64, 2), text: (*t).into(), id: 700 + i as u64, kind: Default::default() })
        .collect();
    s.parts[0].lines = vec![LineSpan { id: 801, from: Frac::int(3), to: Frac::int(4), kind: LineKind::Octave(1) }, LineSpan { id: 802, from: Frac::int(5), to: Frac::int(6), kind: LineKind::Trill }];
    s.parts[2].lines = vec![LineSpan { id: 803, from: Frac::ZERO, to: Frac::int(2), kind: LineKind::Pedal }, LineSpan { id: 804, from: Frac::int(2), to: Frac::int(3), kind: LineKind::Pedal }];
    s.parts[2].clefs = vec![ClefChange { at: Frac::new(9, 2), clef: "tenor".into() }];
    s
}

/// The first voice's events one after another at these lengths.
fn timed(mut s: Score, lengths: &[(i64, i64)]) -> Score {
    let mut at = Frac::ZERO;
    for (e, &(n, d)) in s.parts[0].voices[0].events.iter_mut().zip(lengths) {
        e.start = at;
        e.dur = Frac::new(n, d);
        at = at + e.dur;
    }
    s.length = s.length.max(at);
    s
}

pub fn corpus() -> Vec<(&'static str, Score)> {
    vec![
        ("polyphony", score(&[("treble", &["e''4 d''4 c''2 | g''4. f''8 e''2", "c''4 b'4 g'2 | b'4 b'4 c''2"])], (4, 4), 0)),
        ("lyrics", score(&[("treble", &["c''4\\ly=Glo- d''4\\ly=ri- e''2\\ly=a | f''4\\ly=in e''4\\ly=ex- d''2\\ly=cel-"])], (4, 4), 0)),
        ("grand staff", score(&[("treble", &["e''8 f'' g'' a'' g''4 e''4 | <c'' e''>1"]), ("bass", &["c2 g,2 | c1"])], (4, 4), 0)),
        ("ties across bars", score(&[("treble", &["r2 c''1 d''2 | e''2.~ e''4 | <c'' e''>1~ | q2 r2"])], (4, 4), 0)),
        // Lengths no one value has, and notes across barlines: split and tied.
        ("odd lengths", timed(score(&[("treble", &["c''4 d''4 e''4 f''4 g''4 a''4 b''4 c'''4"])], (3, 4), 0), &[(5, 16), (7, 16), (5, 8), (3, 16), (9, 16), (5, 16), (3, 8), (1, 4)])),
        ("rests on beats", score(&[("treble", &["c''8 r8 r4 r8 d''8 | r4. e''8 r2 | r16 f''16 r8 r4 r2"])], (4, 4), 0)),
        ("tuplets", score(&[("treble", &["\\tuplet 3/2 { c''8 d'' e'' } f''4 \\tuplet 3/2 { g''4 a'' b'' } | \\tuplet 5/4 { c'''16 b'' a'' g'' f'' } e''4 d''2"])], (4, 4), 0)),
        ("graces", score(&[("treble", &["\\grace d''16 c''4 \\acciaccatura e''8 d''4 \\grace { f''16 e'' } d''2 | c''1"])], (4, 4), 0)),
        ("marks", score(&[("treble", &["c''4-. d''4-> e''4-- f''4-! | g''4\\f\\cr a''4 b''4 c'''4\\! | c'''2\\fermata r2"])], (4, 4), 0)),
        ("slurs", score(&[("treble", &["c''8( d'' e'' f'') g''( f'' e'' d'') | c''2( g'2)"])], (4, 4), 0)),
        ("compound meter", score(&[("treble", &["c''8 d'' e'' f''4. | g''4 a''8 b''4 c'''8 | c'''2."])], (6, 8), 0)),
        ("keys and accidentals", score(&[("treble", &["fis''8 eis'' dis'' cis'' b'4 ais'4 | bes'4 b'4 bis'4 b'4"])], (4, 4), 3)),
        ("bass clef", score(&[("bass", &["c4 e8 g8 c'4 a,4 | f,2. r4"])], (4, 4), -2)),
        ("barlines", barlines(score(&[("treble", &["g'1 | g'1 | g'1 | g'1 | g'1"])], (4, 4), 0))),
    ]
}

/// Each kind of barline once: ".|:", ":|.", "||", ":|.|:", then "|.".
fn barlines(mut s: Score) -> Score {
    for (at, kind) in [(1, BarKind::RepeatStart), (2, BarKind::RepeatEnd), (3, BarKind::Double), (4, BarKind::RepeatBoth)] {
        s.barlines.push(Barline { at: Frac::int(at), kind });
    }
    s
}

/// Two tunes repeated three times, for line breaking: a 4/4 tune of
/// mixed durations and a waltz.
pub fn line_break_pieces() -> Vec<(&'static str, Score)> {
    let tune = "c''4 d''8 e''8 f''4 g''4 | a''2 g''4 f''4 | e''8 d''8 c''8 d''8 e''2 | d''1 | \
                e''4. f''8 g''4 e''4 | c''2 r4 g'4 | a'8 b'8 c''8 d''8 e''4 c''4 | g'1 | \
                c''16 d'' e'' f'' g''8 e''8 c''2 | f''4 a''4 g''4 f''4 | e''2 d''2 | c''1";
    let waltz = "g'4 c''4 e''4 | g''2 e''4 | f''4 d''4 b'4 | c''2. | e''8 f''8 g''4 g''4 | a''4. g''8 f''4 | \
                 e''4 d''4 c''4 | d''2 r4 | b'4 d''4 g''4 | f''2 d''4 | c''8 b'8 a'4 b'4 | c''2.";
    let mut a = String::new();
    let mut b = String::new();
    for _ in 0..3 {
        a.push_str(tune);
        a.push_str(" | ");
        b.push_str(waltz);
        b.push_str(" | ");
    }
    vec![("4/4 tune", score(&[("treble", &[a.as_str()])], (4, 4), 0)), ("waltz", score(&[("treble", &[b.as_str()])], (3, 4), 0))]
}
