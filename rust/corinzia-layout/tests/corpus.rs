//! Small scores, each about one thing, engraved by us and by LilyPond and
//! compared object by object (see `common`). Reports go to
//! `target/tmp/engraving/corpus-*`.

mod common;

use corinzia_layout::notation::score;
use corinzia_layout::PageSpec;
use corinzia_score::score::Score;
use corinzia_score::Frac;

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

fn corpus() -> Vec<(&'static str, Score)> {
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
    ]
}

#[test]
fn the_corpus_against_lilypond() {
    let mut summaries = Vec::new();
    for (name, s) in corpus() {
        let file = format!("corpus-{}", name.replace(' ', "-"));
        let Some(c) = common::compare(&file, &s, &PageSpec::default()) else {
            eprintln!("lilypond not found: skipped");
            return;
        };
        assert!(c.complaints.is_empty(), "LilyPond could not read the export of {name}:\n{}", c.complaints.join("\n"));
        summaries.push(c.summary(name));
        common::hold(&file, &c);
    }
    println!("{}", summaries.join("\n"));
}
