//! Engraving checks: positions against the rules (numeric), plus PNG previews
//! written to target/engraving/ for eyeballing.

use corinzia_layout::display::Item;
use corinzia_layout::font::Glyph;
use corinzia_layout::notation::score;
use corinzia_layout::{layout_line, Options};

fn glyphs(list: &corinzia_layout::DisplayList, g: Glyph) -> Vec<(f32, f32, u64)> {
    list.items
        .iter()
        .filter_map(|i| match i {
            Item::Glyph { glyph, at, id, .. } if *glyph == g.codepoint() => Some((at.x, at.y, *id)),
            _ => None,
        })
        .collect()
}

fn preview(name: &str, list: &corinzia_layout::DisplayList) {
    #[cfg(feature = "raster")]
    {
        let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("engraving");
        std::fs::create_dir_all(&dir).unwrap();
        let pm = corinzia_layout::raster::render(list, 12.0, 2.0);
        pm.save_png(dir.join(format!("{name}.png"))).unwrap();
        // Ink exists.
        assert!(pm.pixels().iter().filter(|p| p.red() < 128).count() > 500, "{name}: nothing drawn");
    }
}

#[test]
fn noteheads_sit_on_their_lines_and_spaces() {
    // Treble: E4 bottom line, G4 second line, C4 one ledger below, A5 one ledger above.
    let s = score(&[("treble", &["e'4 g' c' a''"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let heads = glyphs(&l, Glyph::NoteheadBlack);
    let ys: Vec<f32> = heads.iter().map(|h| h.1).collect();
    assert_eq!(ys, vec![4.0, 3.0, 5.0, -1.0]);
    // Ledger lines: C4 one at y=5, A5 one at y=-1.
    let ledgers: Vec<f32> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { from, to, width, .. } if (*width - 0.16).abs() < 1e-6 && from.y == to.y => Some(from.y),
            _ => None,
        })
        .collect();
    assert_eq!(ledgers, vec![5.0, -1.0]);
    // Bass clef: D3 on the middle line.
    let s = score(&[("bass", &["d1"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::NoteheadWhole)[0].1, 2.0);
    preview("positions", &l);
}

#[test]
fn stems_follow_the_middle_line_rule() {
    let s = score(&[("treble", &["a'4 b' c'' <g' d''>"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let stems: Vec<(f32, f32)> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { from, to, width, .. } if (*width - 0.12).abs() < 1e-6 => Some((from.y, to.y)),
            _ => None,
        })
        .collect();
    assert_eq!(stems.len(), 4);
    assert!(stems[0].1 < stems[0].0, "A4: stem up");
    assert!(stems[1].1 > stems[1].0, "B4 on the middle line: stem down");
    assert!(stems[2].1 > stems[2].0, "C5: stem down");
    assert!(stems[3].1 > stems[3].0, "G4+D5: balanced around the middle line: down");
    // Length: an octave (3.5 spaces) from the head.
    assert!((stems[0].0 - stems[0].1 - 3.5).abs() < 0.2);
}

#[test]
fn accidentals_follow_key_and_bar() {
    // G major: F# needs nothing, F natural needs a natural, a second F in the bar nothing,
    // and the next bar's F# needs nothing again... until it is F natural.
    let s = score(&[("treble", &["fis'4 f' f' fis' fis'1"])], (4, 4), 1);
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::Natural).len(), 1);
    assert_eq!(glyphs(&l, Glyph::Sharp).len(), 1 + 1); // key signature + the cancelling sharp in bar 1
    preview("accidentals", &l);
}

#[test]
fn eighths_are_beamed_as_lilypond_does() {
    // 4/4: eighths in half bars (LilyPond's default), sixteenths by beat.
    let s = score(&[("treble", &["c''8 d'' e'' f'' g'4 a'8 b' | c''16 d'' e'' f'' g''16 a'' b'' c''' c''2"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let beams = l.items.iter().filter(|i| matches!(i, Item::Quad { .. })).count();
    assert_eq!(beams, 2 + 2 * 2, "one beam over beats 1-2, one in beat 4; two double beams");
    assert!(glyphs(&l, Glyph::Flag8thUp).is_empty() && glyphs(&l, Glyph::Flag8thDown).is_empty());
    preview("beams", &l);
}

#[test]
fn notes_over_the_barline_are_split_and_tied() {
    let s = score(&[("treble", &["g'2. a'2 b'4"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    // a'2 from beat 4: a'4 ~ a'4 across the barline.
    assert_eq!(glyphs(&l, Glyph::NoteheadBlack).len(), 3);
    assert_eq!(l.items.iter().filter(|i| matches!(i, Item::Crescent { .. })).count(), 1);
    preview("ties", &l);
}

#[test]
fn spacing_is_monotone_and_aligned_across_staves() {
    let s = score(&[("treble", &["c''8 d'' e'' f'' g''2"]), ("bass", &["c4 g, c2"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let xs: Vec<f32> = l.columns.iter().map(|c| c.x).collect();
    assert!(xs.windows(2).all(|w| w[1] > w[0]), "{xs:?}");
    // The bass G2 (beat 2) aligns with the treble E5 (beat 2).
    let col = |q: f64| l.columns.iter().find(|c| (c.quarter - q).abs() < 1e-9).unwrap().x;
    let heads = glyphs(&l, Glyph::NoteheadBlack);
    assert!(heads.iter().any(|h| (h.0 - col(1.0)).abs() < 1e-4 && h.1 > 10.0));
    assert!(heads.iter().any(|h| (h.0 - col(1.0)).abs() < 1e-4 && h.1 < 4.0));
    preview("two_staves", &l);
}

#[test]
fn a_full_example_renders() {
    let s = score(
        &[
            ("treble", &["c''8\\p d'' e'' f''-. g''4-> <e'' g'' c'''>\\arpeggio a'16 b' c'' d'' e''8. f''16 g''4\\fermata r4 fis''2~ fis''8 g''4. c'''1\\trill"]),
            ("treble", &["e'2 d'4 r c'1 a'2 g' e'1"]),
            ("bass", &["c2 g,4 bes, f,1\\f c2. r4 c,1"]),
        ],
        (4, 4),
        -1,
    );
    let l = layout_line(&s, &Options::default());
    preview("example", &l);
}

#[test]
fn polyphony_keeps_voices_apart() {
    // Voice 1 staccato above (stem side), voice 2's below; two dynamics stacked.
    let s = score(&[("treble", &["c''4-.\\mp d''-. e'' f''", "e'4-.\\p f' g' a'"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let above = glyphs(&l, Glyph::StaccatoAbove);
    let below = glyphs(&l, Glyph::StaccatoBelow);
    assert_eq!(above.len(), 2);
    assert_eq!(below.len(), 1);
    assert!(above.iter().all(|a| a.1 < 0.0), "voice 1 staccatos above the staff: {above:?}");
    let p = glyphs(&l, Glyph::DynamicP);
    let m = glyphs(&l, Glyph::DynamicM);
    assert_eq!(m.len(), 1);
    assert!(p.iter().any(|g| g.1 > m[0].1 + 1.5), "the second dynamic sits below the first");
    preview("polyphony", &l);
}

#[test]
fn outer_marks_avoid_each_other() {
    use corinzia_score::score::{ClefChange, Ending, Tempo, Text};
    use corinzia_score::Frac;
    let mut s = score(
        &[
            ("treble", &["c''8(\\f\\cr d'' e'' f'' g''4 a'')\\ff b''8\\decr a'' g'' f'' e''4 d''\\p c''2\\fermata e''4*2/3 f'' g'' c'''1\\trill"]),
            ("bass", &["c4( e g c') c2 g, c1 f,4*2/3 g, a, c2 c1"]),
        ],
        (4, 4),
        0,
    );
    s.tempo = vec![Tempo { id: 0, at: Frac::ZERO, bpm: 132.0, text: "Allegro".into(), ramp: false, hidden: false }];
    s.marks = vec![Frac::int(1)];
    s.endings = vec![Ending { from: Frac::int(1), to: Frac::int(2), numbers: vec![1] }];
    s.barlines = vec![corinzia_score::score::Barline { at: Frac::int(2), kind: corinzia_score::score::BarKind::RepeatEnd }];
    s.parts[0].name = "Flute".into();
    s.parts[1].name = "Cello".into();
    s.parts[0].texts = vec![Text { id: 0, at: Frac::ZERO, text: "dolce".into(), technique: false }, Text { id: 0, at: Frac::int(1), text: "flz.".into(), technique: true }];
    s.parts[1].clefs = vec![ClefChange { at: Frac::new(3, 2), clef: "tenor".into() }];
    let l = layout_line(&s, &Options::default());
    preview("outer_marks", &l);
    // The tempo's words bold, its metronome mark (parentheses and all) not.
    let texts: Vec<(&str, bool)> = l.items.iter().filter_map(|i| match i { Item::Text { text, bold, .. } => Some((text.as_str(), *bold)), _ => None }).collect();
    assert!(texts.contains(&("Allegro", true)), "{texts:?}");
    assert!(texts.iter().filter(|t| t.0.contains('(') || t.0.contains(')')).all(|t| !t.1), "both parentheses regular: {texts:?}");

    // No two outer marks overlap (texts, dynamics, ornaments, numbers, brackets of the top staff).
    let font = corinzia_layout::font::Font::bravura();
    // (The letters of one dynamic stand an advance apart, their italic
    // ink overlapping as in LilyPond's ff: they are one mark.)
    let dyn_letter = |i: &Item| matches!(i, Item::Glyph { glyph, .. } if [Glyph::DynamicF, Glyph::DynamicP].iter().any(|g| g.codepoint() == *glyph));
    let outer: Vec<([f32; 4], u64, bool, corinzia_layout::shape::SkyPair)> = l
        .items
        .iter()
        .filter(|i| match i {
            Item::Text { anchor, .. } => *anchor != 2,
            Item::Glyph { glyph, .. } => [Glyph::DynamicF, Glyph::DynamicP, Glyph::FermataAbove, Glyph::Trill, Glyph::TupletDigit(3), Glyph::MetNoteQuarterUp]
                .iter()
                .any(|g| g.codepoint() == *glyph),
            _ => false,
        })
        .map(|i| (i.bounds(font), i.id(), dyn_letter(i), corinzia_layout::shape::item_pair(i, font)))
        .collect();
    for (a, (ra, ia, da, sa)) in outer.iter().enumerate() {
        for (rb, ib, db, sb) in &outer[a + 1..] {
            if *da && *db && ia == ib {
                continue;
            }
            // Boxes overlapping and ink touching (by the outlines'
            // skylines: LilyPond tucks marks into each other's boxes).
            let ink = sa.down.distance(&sb.up, 0.0) > 0.05 && sb.down.distance(&sa.up, 0.0) > 0.05;
            let overlap = ink && ra[0] < rb[2] - 0.05 && rb[0] < ra[2] - 0.05 && ra[1] < rb[3] - 0.05 && rb[1] < ra[3] - 0.05;
            assert!(!overlap, "outer marks overlap: {ra:?} {rb:?}");
        }
    }
    // Two slurs, one hairpin of each kind (2 strokes each), tuplet numbers, the clef change (scaled).
    let curves = l.items.iter().filter(|i| matches!(i, Item::Crescent { .. })).count();
    assert!(curves >= 2, "slurs drawn: {curves}");
    assert_eq!(glyphs(&l, Glyph::TupletDigit(3)).len(), 2);
    assert!(l.items.iter().any(|i| matches!(i, Item::Glyph { scale, .. } if (*scale - 0.8).abs() < 1e-6)));
    assert!(l.items.iter().any(|i| matches!(i, Item::Text { text, .. } if text == "Allegro")));
    assert!(l.items.iter().any(|i| matches!(i, Item::Text { text, bold: true, .. } if text == "A")));
    assert!(l.items.iter().any(|i| matches!(i, Item::Text { text, .. } if text == "1.")));
    // The staves start after the instrument names.
    assert!(l.staves[0].left > 6.0);
}

#[test]
fn pages_break_into_justified_systems() {
    use corinzia_layout::{layout_pages, PageSpec};
    // 24 bars of mixed rhythms on two staves, a tie over every 6th barline.
    let bar = "c''8 d'' e'' f'' g''4 a''8 b'' c'''4 g''2. a''4~ a''1 g''8 f'' e'' d'' c''2";
    let low = "c2 g, c1 e4 g c' e c'1 g,1 c2 g,";
    let treble = std::iter::repeat_n(bar, 4).collect::<Vec<_>>().join(" ");
    let bass = std::iter::repeat_n(low, 4).collect::<Vec<_>>().join(" ");
    let mut s = score(&[("treble", &[treble.as_str()]), ("bass", &[bass.as_str()])], (4, 4), 2);
    s.title = "Étude".into();
    s.parts[0].name = "Violin".into();
    s.parts[0].abbr = "Vln.".into();
    s.parts[1].name = "Cello".into();
    s.parts[1].abbr = "Vc.".into();
    let spec = PageSpec::default();
    let pages = layout_pages(&s, &Options::default(), &spec);
    assert!(!pages.is_empty());
    let mut systems = 0;
    for (pi, p) in pages.iter().enumerate() {
        preview(&format!("page{}", pi + 1), p);
        // Staves come in pairs (one system = 2 staves); every staff ends at the right margin
        // except possibly the last system's.
        let tops: Vec<f32> = p.staves.iter().filter(|st| st.part == 0).map(|st| st.top).collect();
        systems += tops.len();
        for st in &p.staves {
            assert!(st.right <= spec.width - spec.margin_x + 0.01, "staff past the margin: {}", st.right);
            assert!(st.left >= spec.margin_x - 0.01);
        }
        // Systems don't overlap: consecutive tops are at least a system apart.
        for w in tops.windows(2) {
            assert!(w[1] - w[0] > 16.0, "systems too close: {w:?}");
        }
        assert!(p.items.iter().all(|i| { let r = i.bounds(corinzia_layout::font::Font::bravura()); r[3] <= spec.height + 0.01 && r[1] >= -0.01 }));
    }
    assert!(systems >= 3, "24 bars break into several systems ({systems})");
    // Justified: all but the last system end at the right margin.
    let ends: Vec<f32> = pages.iter().flat_map(|p| p.staves.iter().filter(|st| st.part == 0).map(|st| st.right)).collect();
    for e in &ends[..ends.len() - 1] {
        assert!((e - (spec.width - spec.margin_x)).abs() < 0.6, "system not justified: {e}");
    }
    // Abbreviated names after the first system.
    let texts: Vec<&str> = pages.iter().flat_map(|p| p.items.iter()).filter_map(|i| match i { Item::Text { text, .. } => Some(text.as_str()), _ => None }).collect();
    assert!(texts.contains(&"Violin") && texts.contains(&"Vln.") && texts.contains(&"Étude"));
    // Every system but the first starts with its bar number, rising.
    let numbers: Vec<usize> = pages
        .iter()
        .flat_map(|p| p.items.iter())
        .filter_map(|i| match i { Item::Text { text, size, .. } if (*size - 11.0 / 5.0 * 0.793_700_5).abs() < 1e-4 => text.parse().ok(), _ => None })
        .collect();
    assert_eq!(numbers.len(), systems - 1, "{numbers:?}");
    assert!(numbers[0] > 1 && numbers.windows(2).all(|w| w[0] < w[1]), "{numbers:?}");
}

#[test]
fn ties_cross_system_breaks_as_halves() {
    use corinzia_layout::{layout_pages, PageSpec};
    // Narrow pages: one long tied note per system boundary.
    let s = score(&[("treble", &["g'1~ g'1~ g'1~ g'1"])], (4, 4), 0);
    let narrow = PageSpec { width: 40.0, ..PageSpec::default() };
    let pages = layout_pages(&s, &Options::default(), &narrow);
    let systems: usize = pages.iter().map(|p| p.staves.len()).sum();
    let ties: usize = pages.iter().map(|p| p.items.iter().filter(|i| matches!(i, Item::Crescent { .. })).count()).sum();
    assert!(systems >= 2);
    // Three ties; each crossing a break is drawn twice (outgoing + incoming half).
    assert_eq!(ties, 3 + (systems - 1));
}

#[test]
fn lyrics_and_chord_symbols() {
    use corinzia_score::score::ChordSymbol;
    // Measure text with the font the preview draws with (as the app does).
    if let Ok(path) = std::env::var("CORINZIA_TEXT_FONT") {
        if let Ok(regular) = std::fs::read(&path) {
            corinzia_layout::display::set_text_font(regular, std::fs::read(path.replace(".ttf", "-Bold.ttf")).ok());
        }
    }
    use corinzia_score::Frac;
    let mut s = score(
        &[("treble", &["g'4\\ly=Glo- \\ly2=Ah a'8\\ly=ri- b'8\\ly=a c''2\\ly=in_ \\ly2=men | d''8\\ly=ex- c''8\\ly=cel- b'4\\ly=sis e'2\\ly=De-"])],
        (4, 4),
        0,
    );
    s.parts[0].chords = vec![
        ChordSymbol { at: Frac::ZERO, text: "G".into(), id: 1, kind: Default::default() },
        ChordSymbol { at: Frac::new(1, 2), text: "C♯m7♭5/E".into(), id: 2, kind: Default::default() },
        ChordSymbol { at: Frac::new(1, 1), text: "Dmaj7".into(), id: 3, kind: Default::default() },
        ChordSymbol { at: Frac::new(3, 2), text: "Bb°7".into(), id: 4, kind: Default::default() },
    ];
    let l = layout_line(&s, &Options::default());
    preview("lyrics_chords", &l);
    let texts: Vec<(String, f32, f32, f32)> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, at, size, .. } => Some((text.clone(), at.x, at.y, *size)),
            _ => None,
        })
        .collect();
    let y_of = |t: &str| texts.iter().find(|x| x.0 == t).unwrap_or_else(|| panic!("no {t}: {texts:?}")).2;
    // Verse 1 on one baseline under the staff, verse 2 below it.
    let v1 = y_of("Glo");
    for syl in ["ri", "a", "in", "ex", "cel", "sis", "De"] {
        assert!((y_of(syl) - v1).abs() < 1e-4, "{syl} on the verse-1 baseline");
    }
    assert!(v1 > 4.0 + 2.0, "below the staff: {v1}");
    // Verse 2 a line of its own: LilyPond's nonstaff-nonstaff-spacing
    // minimum-distance 2.8 between the baselines (more only to keep 0.2 clear).
    assert!(y_of("Ah") - v1 >= 2.8 - 1e-3 && y_of("Ah") - v1 < 3.6 && (y_of("men") - y_of("Ah")).abs() < 1e-4, "verse 2 at {}", y_of("Ah") - v1);
    // Hyphens inside words; one hangs after "De" at the end of the line.
    // (LilyPond's dashes: lines carrying the syllable's id.)
    let hyphens = l.items.iter().filter(|i| matches!(i, Item::Line { id, .. } if corinzia_score::score::ids::as_lyric(*id).is_some())).count();
    // Four gaps inside words (Glo-ri-a, ex-cel-sis); as in LilyPond a
    // hyphen is left out where the gap is too narrow for its shortest
    // dash, and none follows "De" (no next syllable anywhere).
    assert!((1..=4).contains(&hyphens), "{hyphens} hyphens");
    // "in" has an extender through nothing (one note), so no line; syllables keep LyricHyphen's 0.1 apart at least.
    let mut v1s: Vec<&(String, f32, f32, f32)> = texts.iter().filter(|t| (t.2 - v1).abs() < 1e-4 && t.0 != "-").collect();
    v1s.sort_by(|a, b| a.1.total_cmp(&b.1));
    for w in v1s.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (wa, wb) = (corinzia_layout::display::text_width(&a.0, a.3, false), corinzia_layout::display::text_width(&b.0, b.3, false));
        assert!(b.1 - wb / 2.0 > a.1 + wa / 2.0 + 0.1 - 1e-3, "{} and {} collide", a.0, b.0);
    }
    // Chord symbols on one baseline above the staff, accidentals as SMuFL chord glyphs.
    let gy = y_of("G");
    assert!(gy < -0.5, "above the staff: {gy}");
    assert!((y_of("C") - gy).abs() < 1e-4 && (y_of("Dmaj7") - gy).abs() < 1e-4);
    assert_eq!(glyphs(&l, Glyph::CsymSharp).len(), 1);
    assert_eq!(glyphs(&l, Glyph::CsymFlat).len(), 2, "♭5 and B♭");
    assert_eq!(glyphs(&l, Glyph::CsymDiminished).len(), 1);
}

#[test]
fn spanners_continue_across_system_breaks() {
    use corinzia_layout::{layout_pages, PageSpec};
    // 24 bars of quarters: several systems. A slur and a crescendo from bar 3 to bar 22.
    let mut music = String::new();
    for bar in 0..24 {
        for beat in 0..4 {
            let mut n = String::from(["c''4", "d''4", "e''4", "f''4"][beat]);
            if bar == 2 && beat == 0 {
                n.push_str("(\\cr");
            }
            if bar == 21 && beat == 0 {
                n.push_str(")\\f");
            }
            music.push_str(&n);
            music.push(' ');
        }
    }
    let s = score(&[("treble", &[music.as_str()])], (4, 4), 0);
    let pages = layout_pages(&s, &Options::default(), &PageSpec::default());
    let systems: usize = pages.iter().map(|p| p.staves.iter().map(|s| s.system).max().map(|m| m as usize + 1).unwrap_or(0)).sum();
    assert!(systems >= 3, "the example needs several systems: {systems}");
    let slur_id = s.slurs.iter().find(|x| x.from == s.parts[0].voices[0].events[8].id).unwrap().id;
    let slur_pieces: usize = pages.iter().flat_map(|p| p.items.iter()).filter(|i| matches!(i, Item::Crescent { id, .. } if *id == slur_id)).count();
    assert!(slur_pieces >= 3, "a piece of the slur in each system it crosses: {slur_pieces}");
    // The crescendo: a pair of lines per system; openings grow from piece to piece.
    let hairpin_id = corinzia_score::score::ids::hairpin(s.parts[0].voices[0].events[8].id);
    let mut openings: Vec<(f32, f32)> = Vec::new();
    for p in &pages {
        let lines: Vec<_> = p.items.iter().filter_map(|i| match i { Item::Line { from, to, id, .. } if *id == hairpin_id => Some((*from, *to)), _ => None }).collect();
        for pair in lines.chunks(2) {
            if let [a, b] = pair {
                openings.push(((a.0.y - b.0.y).abs(), (a.1.y - b.1.y).abs()));
            }
        }
    }
    assert!(openings.len() >= 3, "{openings:?}");
    assert!(openings[0].0 < 1e-3, "starts closed");
    for w in openings.windows(2) {
        assert!((w[1].0 - w[0].1).abs() < 0.05, "each piece continues the previous opening: {openings:?}");
    }
    assert!((openings.last().unwrap().1 - 4.0 / 3.0).abs() < 1e-3, "ends fully open, as wide as LilyPond's (1⅓ spaces)");
}

#[test]
fn grand_staff_has_a_brace_joined_barlines_and_one_name() {
    let mut s = score(&[("treble", &["c''4 e'' g'' c'''"]), ("bass", &["c2 g,2"])], (4, 4), 0);
    s.parts[0].name = "Piano".into();
    s.parts[1].name = "Piano".into();
    s.parts[0].brace = true;
    let l = layout_line(&s, &Options::default());
    let (top0, top1) = (l.staves[0].top, l.staves[1].top);
    // The brace: two halves from the first staff's top to the second's bottom.
    let crescents: Vec<_> = l.items.iter().filter(|i| matches!(i, Item::Crescent { id: 0, .. })).filter_map(|i| match i { Item::Crescent { from, to, .. } => Some((*from, *to)), _ => None }).collect();
    let brace: Vec<_> = crescents.iter().filter(|(f, _)| f.x < l.staves[0].left).collect();
    assert_eq!(brace.len(), 2);
    assert!((brace[0].0.y - top0).abs() < 1e-3 && (brace[1].0.y - (top1 + 4.0)).abs() < 1e-3);
    // Barlines run from the top staff's top line to the bottom staff's top
    // line (over the lines' thickness: within half a line of each).
    let joined = l.items.iter().any(|i| matches!(i, Item::Line { from, to, .. } if (from.y - top0).abs() < 0.1 && (to.y - top1).abs() < 0.1 && from.x > l.staves[0].left + 1.0));
    assert!(joined, "barlines join the staves");
    // One name.
    let names = l.items.iter().filter(|i| matches!(i, Item::Text { text, .. } if text == "Piano")).count();
    assert_eq!(names, 1);
    preview("grand_staff", &l);
}

#[test]
fn page_header_and_numbers() {
    use corinzia_layout::{layout_pages, PageSpec};
    let mut music = String::new();
    // (Enough for three pages: LilyPond's breaking fits 13 systems of
    // this on a page.)
    for _ in 0..300 {
        music.push_str("c''4 d'' e'' f'' | ");
    }
    let mut s = score(&[("treble", &[music.as_str()])], (4, 4), 0);
    s.work_title = "Sonatina".into();
    s.title = "I. Allegro".into();
    s.composer = "A. Composer".into();
    let pages = layout_pages(&s, &Options::default(), &PageSpec::default());
    assert!(pages.len() >= 2, "{} pages", pages.len());
    let texts = |p: &corinzia_layout::DisplayList| -> Vec<(String, u8)> { p.items.iter().filter_map(|i| match i { Item::Text { text, anchor, .. } => Some((text.clone(), *anchor)), _ => None }).collect() };
    let first = texts(&pages[0]);
    assert!(first.contains(&("Sonatina".into(), 1)) && first.contains(&("I. Allegro".into(), 1)) && first.contains(&("A. Composer".into(), 2)));
    assert!(!first.iter().any(|t| t.0 == "1"), "no number on page 1");
    assert!(texts(&pages[1]).contains(&("2".into(), 0)), "page 2 numbered on the left");
    if pages.len() > 2 {
        assert!(texts(&pages[2]).contains(&("3".into(), 2)));
    }
    assert!(!texts(&pages[1]).iter().any(|t| t.0 == "Sonatina"));
    preview("page_header", &pages[0]);
}

#[test]
fn pickup_bar_counts_its_beats_from_the_end() {
    // Five eighths before the first 4/4 bar: the first is on beat 2 and
    // stands alone, the other four share the bar's second half.
    let mut s = score(&[("treble", &["c''8 d'' e'' f'' g'' a''1"])], (4, 4), 0);
    s.meter = vec![
        corinzia_score::score::Meter { at: corinzia_score::Frac::ZERO, num: 5, den: 8, pickup: true, beams: [0; 8], hidden: false, common: false },
        corinzia_score::score::Meter { at: corinzia_score::Frac::new(5, 8), num: 4, den: 4, pickup: false, beams: [0; 8], hidden: false, common: false },
    ];
    s.length = corinzia_score::Frac::new(13, 8);
    let l = layout_line(&s, &Options::default());
    // The time signature is written once, as 4/4.
    assert_eq!(glyphs(&l, Glyph::TimeSigDigit(4)).len(), 2);
    assert!(glyphs(&l, Glyph::TimeSigDigit(5)).is_empty() && glyphs(&l, Glyph::TimeSigDigit(8)).is_empty());
    let heads = glyphs(&l, Glyph::NoteheadBlack);
    let flags: Vec<f32> = glyphs(&l, Glyph::Flag8thDown).into_iter().chain(glyphs(&l, Glyph::Flag8thUp)).map(|f| f.0).collect();
    assert_eq!(flags.len(), 1);
    assert!(flags[0] < heads[1].0, "the flagged eighth is the first: {flags:?}");
    preview("pickup", &l);
}

#[test]
fn tuplets_show_their_number_and_a_bracket_without_a_beam() {
    // Two eighth triplets (a beam each, a 3 over each), a quintuplet of
    // sixteenths (one beam, a 5), then a quarter-note triplet: a bracket.
    let s = score(&[("treble", &["\\tuplet 3/2 { c''8 d'' e'' } \\tuplet 3/2 { f'' g'' a'' } \\tuplet 5/4 { c''16 d'' e'' f'' g'' } c''4 | \\tuplet 3/2 { c''4 d'' e'' } c''2"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::TupletDigit(3)).len(), 3);
    assert_eq!(glyphs(&l, Glyph::TupletDigit(5)).len(), 1);
    // Beams: one per triplet and two (8th + 16th levels) for the quintuplet.
    let beams = l.items.iter().filter(|i| matches!(i, Item::Quad { .. })).count();
    assert_eq!(beams, 1 + 1 + 2);
    // The quarter triplet is bracketed: four lines (two hooks, two halves,
    // sloped with the notes as LilyPond slopes them).
    let digit3 = glyphs(&l, Glyph::TupletDigit(3)).into_iter().map(|g| g.0).fold(0.0f32, f32::max);
    let bracket = l
        .items
        .iter()
        .filter(|i| matches!(i, Item::Line { from, to, .. } if (to.x - from.x).abs() > 0.5 && (from.x - digit3).abs() < 8.0))
        .count();
    assert!(bracket >= 2, "a bracket around the quarter triplet");
    // Quarter-triplet heads are half the width of a 3/2 quarter: written as quarters.
    assert_eq!(glyphs(&l, Glyph::NoteheadBlack).len(), 3 + 3 + 5 + 1 + 3);
    preview("tuplets", &l);
}

#[test]
fn grace_notes_are_small_and_take_room_before_their_note() {
    let plain = score(&[("treble", &["c''4 d''4 e''4 f''4"])], (4, 4), 0);
    let s = score(&[("treble", &["c''4 \\acciaccatura e''8 d''4 \\grace { f''16 g'' } e''4 \\grace bes'8 f''4"])], (4, 4), 0);
    let (a, b) = (layout_line(&plain, &Options::default()), layout_line(&s, &Options::default()));
    // Small heads: one slashed eighth, two beamed sixteenths, one with a flat.
    let small: Vec<f32> = b
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Glyph { glyph, scale, at, .. } if *glyph == Glyph::NoteheadBlack.codepoint() && *scale < 1.0 => Some(at.x),
            _ => None,
        })
        .collect();
    assert_eq!(small.len(), 4);
    assert!(b.items.iter().any(|i| matches!(i, Item::Glyph { glyph, scale, .. } if *glyph == Glyph::Flat.codepoint() && *scale < 1.0)));
    // Each sits before its main note and the line gets wider.
    let heads = glyphs(&b, Glyph::NoteheadBlack);
    let mains: Vec<f32> = heads.iter().map(|h| h.0).filter(|x| !small.contains(x)).collect();
    assert_eq!(mains.len(), 4);
    assert!(small[0] > mains[0] && small[0] < mains[1]);
    assert!(small[1] > mains[1] && small[2] < mains[2]);
    assert!(small[3] > mains[2] && small[3] < mains[3]);
    let width = |l: &corinzia_layout::DisplayList| glyphs(l, Glyph::NoteheadBlack).iter().map(|h| h.0).fold(0.0f32, f32::max);
    assert!(width(&b) > width(&a) + 2.0);
    // The two sixteenths share two small beams.
    assert_eq!(b.items.iter().filter(|i| matches!(i, Item::Quad { .. })).count(), 2);
    preview("graces", &b);
}

#[test]
fn families_are_bracketed_and_their_barlines_joined() {
    let mut s = score(&[("treble", &["c''1"]), ("treble", &["e'1"]), ("treble", &["g'1"]), ("bass", &["r1"])], (4, 4), 0);
    // Two woodwinds (bracketed together), then a lone piano-like pair without.
    s.parts[0].group = 1;
    s.parts[1].group = 1;
    let l = layout_line(&s, &Options::default());
    let left = l.staves[0].left;
    // Serifs at both ends of the bracket, left of the system.
    let top = glyphs(&l, Glyph::BracketTop);
    let bottom = glyphs(&l, Glyph::BracketBottom);
    assert_eq!((top.len(), bottom.len()), (1, 1));
    assert!(top[0].0 < left && top[0].1 < l.staves[0].top && bottom[0].1 > l.staves[1].top + 4.0);
    // The final barline runs from staff 1 to staff 2 in one stroke, and not on to staff 3.
    let vertical: Vec<(f32, f32, f32)> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { from, to, .. } if from.x == to.x && from.x > left + 5.0 => Some((from.x, from.y, to.y)),
            _ => None,
        })
        .collect();
    let (t0, t1, t2) = (l.staves[0].top, l.staves[1].top, l.staves[2].top);
    // (Over the outer lines' thickness: within half a line of each.)
    assert!(vertical.iter().any(|v| (v.1 - t0).abs() < 0.1 && (v.2 - t1).abs() < 0.1), "joined through the family");
    assert!(!vertical.iter().any(|v| v.1 == t1 && v.2 > t2 - 0.1), "not on to the next staff");
    preview("brackets", &l);
}

#[test]
fn segno_coda_and_jumps_are_written() {
    use corinzia_score::score::{Nav, NavMark, NavTo};
    use corinzia_score::Frac;
    let mut s = score(&[("treble", &["c''1 | d''1 | e''1 | f''1"])], (4, 4), 0);
    s.navigation = vec![
        NavMark { id: 501, at: Frac::int(1), kind: Nav::Segno },
        NavMark { id: 502, at: Frac::int(2), kind: Nav::ToCoda },
        NavMark { id: 503, at: Frac::int(3), kind: Nav::DalSegno(NavTo::Coda) },
        NavMark { id: 504, at: Frac::int(3), kind: Nav::Coda },
    ];
    let l = layout_line(&s, &Options::default());
    let segno = glyphs(&l, Glyph::Segno);
    let coda = glyphs(&l, Glyph::Coda);
    assert_eq!(segno.len(), 1);
    assert_eq!(coda.len(), 2, "the coda sign and the one after To Coda");
    assert!(segno[0].1 < l.staves[0].top, "above the staff");
    let texts: Vec<(&str, f32)> = l.items.iter().filter_map(|i| match i { Item::Text { text, at, italic: true, .. } => Some((text.as_str(), at.x)), _ => None }).collect();
    assert!(texts.iter().any(|t| t.0 == "To Coda"));
    let ds = texts.iter().find(|t| t.0 == "D.S. al Coda").unwrap();
    // The jump ends at the barline after bar 3; the segno sits over the barline after bar 1.
    assert!(ds.1 > segno[0].0);
    preview("navigation", &l);
}

#[test]
fn octave_lines_lower_the_notes_and_pedals_sit_below() {
    use corinzia_score::score::{LineKind, LineSpan};
    use corinzia_score::Frac;
    let plain = score(&[("treble", &["c''''4 d'''' e'''' f'''' | c'1"])], (4, 4), 0);
    let mut s = score(&[("treble", &["c''''4 d'''' e'''' f'''' | c'1"])], (4, 4), 0);
    s.parts[0].lines = vec![
        LineSpan { id: 601, from: Frac::ZERO, to: Frac::int(1), kind: LineKind::Octave(1) },
        LineSpan { id: 602, from: Frac::int(1), to: Frac::int(2), kind: LineKind::Pedal },
    ];
    let (a, b) = (layout_line(&plain, &Options::default()), layout_line(&s, &Options::default()));
    let ys = |l: &corinzia_layout::DisplayList| glyphs(l, Glyph::NoteheadBlack).iter().map(|h| h.1).collect::<Vec<_>>();
    // An octave is 3.5 spaces: the four notes come down by that.
    for (y0, y1) in ys(&a).iter().zip(ys(&b)) {
        assert!((y1 - y0 - 3.5).abs() < 1e-4, "{y0} -> {y1}");
    }
    let ottava = glyphs(&b, Glyph::Ottava);
    assert_eq!(ottava.len(), 1);
    assert!(ottava[0].1 < b.staves[0].top);
    // Fewer ledger lines than without the line.
    let ledgers = |l: &corinzia_layout::DisplayList| l.items.iter().filter(|i| matches!(i, Item::Line { width, from, to, .. } if (*width - 0.16).abs() < 1e-6 && from.y == to.y)).count();
    assert!(ledgers(&b) < ledgers(&a));
    // Ped. and its release under the staff.
    let (ped, up) = (glyphs(&b, Glyph::PedalPed), glyphs(&b, Glyph::PedalUp));
    assert_eq!((ped.len(), up.len()), (1, 1));
    assert!(ped[0].1 > b.staves[0].top + 4.0 && up[0].0 > ped[0].0);
    preview("lines", &b);
}

#[test]
fn empty_bars_become_multi_bar_rests_in_parts() {
    use corinzia_score::Frac;
    // A bar of notes, five empty bars, a rehearsal mark, two more empty, a bar of notes.
    let mut s = score(&[("treble", &["c''1 | r1 | r1 | r1 | r1 | r1 | r1 | r1 | d''1"])], (4, 4), 0);
    s.marks = vec![Frac::int(6)];
    let opt = Options { multirest: true, ..Options::default() };
    let l = layout_line(&s, &opt);
    // Church rests, as LilyPond's up to ten bars: a longa and a whole rest
    // for the five, a breve rest for the two after the mark; counted above.
    assert_eq!(glyphs(&l, Glyph::RestLonga).len(), 1);
    assert_eq!(glyphs(&l, Glyph::RestDoubleWhole).len(), 1);
    assert_eq!(glyphs(&l, Glyph::RestWhole).len(), 1);
    assert_eq!(glyphs(&l, Glyph::TimeSigDigit(5)).len(), 1);
    assert_eq!(glyphs(&l, Glyph::TimeSigDigit(2)).len(), 1);
    // Without the option: seven whole-bar rests.
    let full = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&full, Glyph::RestWhole).len(), 7);
    assert!(l.width < full.width);
    preview("multirest", &l);
}

#[test]
fn bowings_and_fingering() {
    let s = score(&[("treble", &["g'4-1\\downbow a'-2\\upbow b'-3 c''-4 | d''1"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::DownBow).len(), 1);
    assert_eq!(glyphs(&l, Glyph::UpBow).len(), 1);
    let heads = glyphs(&l, Glyph::NoteheadBlack);
    for (k, d) in [1u8, 2, 3, 4].iter().enumerate() {
        let f = glyphs(&l, Glyph::Fingering(*d));
        assert_eq!(f.len(), 1);
        // Over its note, above its head.
        assert!((f[0].0 - heads[k].0).abs() < 1.0 && f[0].1 < heads[k].1, "finger {d}");
    }
    // Bowings above the fingering.
    assert!(glyphs(&l, Glyph::DownBow)[0].1 < glyphs(&l, Glyph::Fingering(1))[0].1);
    preview("bowings", &l);
}

#[test]
fn a_slur_takes_the_side_chosen_by_hand() {
    let music = "c''4( b' a' g') | c'4( g' c'' e'') | a'4( c'' e'' c'') | g'4.( a'8 b'4 c'')";
    let s = score(&[("treble", &[music])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("slurs", &l);
    let first = s.slurs.iter().find(|x| x.from == s.parts[0].voices[0].events[0].id).unwrap().id;
    let curve = |l: &corinzia_layout::DisplayList| {
        l.items.iter().find_map(|i| match i {
            Item::Crescent { from, c1, to, id, .. } if *id == first => Some((from.y, c1.y, to.y)),
            _ => None,
        })
    };
    let (y0, c, y1) = curve(&l).expect("the first slur");
    assert!(c < y0.min(y1), "mixed stems: above");
    let mut s = s;
    s.slurs.iter_mut().find(|x| x.id == first).unwrap().dir = -1;
    let below = layout_line(&s, &Options::default());
    preview("slurs-below", &below);
    let (z0, d, z1) = curve(&below).unwrap();
    assert!(d > z0.max(z1), "below");
}

#[test]
fn nested_and_cross_staff_slurs() {
    use corinzia_layout::display::Point;
    // A phrase over a bar with two slurs inside it, all above (stems down).
    let music = "c'''4( b''( a'') g''( f'')) | e''1";
    let s = score(&[("treble", &[music])], (4, 4), 0);
    assert_eq!(s.slurs.len(), 3);
    let l = layout_line(&s, &Options::default());
    preview("slurs-nested", &l);
    type Curve = (Point, Point, Point, Point, Point, Point);
    let curve = |l: &corinzia_layout::DisplayList, id: u64| -> Option<Curve> {
        l.items.iter().find_map(|i| match i {
            Item::Crescent { from, c1, c2, to, d1, d2, id: x } if *x == id => Some((*from, *c1, *c2, *to, *d1, *d2)),
            _ => None,
        })
    };
    // The midline at f of a crescent.
    let at = |c: Curve, f: f32| {
        let u = 1.0 - f;
        let p1 = ((c.1.x + c.4.x) / 2.0, (c.1.y + c.4.y) / 2.0);
        let p2 = ((c.2.x + c.5.x) / 2.0, (c.2.y + c.5.y) / 2.0);
        (
            u * u * u * c.0.x + 3.0 * u * u * f * p1.0 + 3.0 * u * f * f * p2.0 + f * f * f * c.3.x,
            u * u * u * c.0.y + 3.0 * u * u * f * p1.1 + 3.0 * u * f * f * p2.1 + f * f * f * c.3.y,
        )
    };
    let starts: std::collections::HashMap<u64, corinzia_score::Frac> = s.parts[0].voices[0].events.iter().map(|e| (e.id, e.start)).collect();
    let outer = s.slurs.iter().max_by_key(|x| starts[&x.to] - starts[&x.from]).unwrap();
    let o = curve(&l, outer.id).expect("the phrase");
    for inner in s.slurs.iter().filter(|x| x.id != outer.id) {
        let c = curve(&l, inner.id).expect("an inner slur");
        // The phrase stays above every point of the inner slur.
        for k in 1..10 {
            let (x, y) = at(c, k as f32 / 10.0);
            let outer_y = (0..=200).map(|j| at(o, j as f32 / 200.0)).min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs())).unwrap().1;
            assert!(outer_y < y - 0.2, "the phrase clears the inner slur at x {x}: {outer_y} vs {y}");
        }
    }
    // A slur from the lower staff up to a note of the upper staff.
    let mut s = score(&[("treble", &["r2 e''4 d''"]), ("bass", &["c4 g c' r"])], (4, 4), 0);
    let (from, to) = (s.parts[1].voices[0].events[1].id, s.parts[0].voices[0].events[1].id);
    s.slurs = vec![corinzia_score::score::Slur { id: 9999, from, to, dir: 0 }];
    let l = layout_line(&s, &Options::default());
    preview("slurs-cross-staff", &l);
    let c = curve(&l, 9999).expect("drawn from staff to staff");
    let (top0, top1) = (l.staves.iter().find(|x| x.part == 0).unwrap().top, l.staves.iter().find(|x| x.part == 1).unwrap().top);
    // (A steep slur's low end rises towards the other, as LilyPond's
    // edge scoring lets it: within its region of four spaces.)
    assert!(c.0.y > top1 - 4.5 && c.3.y < top0 + 7.0, "from the lower staff to the upper: {:?} {:?}", c.0, c.3);
}

#[test]
fn a_staff_whose_key_shift_changes_shows_its_new_key() {
    // Two staves in C; from bar 3 the first is a B-flat clarinet (D major
    // written): two sharps there, on that staff only.
    let mut s = score(&[("treble", &["c''1 d'' e'' f''"]), ("bass", &["c1 d e f"])], (4, 4), 0);
    s.parts[0].key_shifts = vec![(corinzia_score::Frac::int(2), 2)];
    let l = layout_line(&s, &Options::default());
    let sharps = glyphs(&l, Glyph::Sharp);
    assert_eq!(sharps.len(), 2, "{sharps:?}");
    assert!(sharps.iter().all(|s| s.1 < 4.5), "on the top staff");
    let heads = glyphs(&l, Glyph::NoteheadWhole);
    assert!(sharps.iter().all(|s| s.0 > heads[1].0 && s.0 < heads[2].0), "before bar 3");
    // E is then written without an accidental (F sharp would need none
    // either, F natural gets one).
    assert_eq!(glyphs(&l, Glyph::Natural).len(), 1);
    preview("key-shift-change", &l);
}

/// The primary beams' horizontal extents, left to right.
fn beam_spans(list: &corinzia_layout::DisplayList) -> Vec<(f32, f32)> {
    let mut v: Vec<(f32, f32)> = list
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Quad { p, .. } => Some((p.iter().map(|q| q.x).fold(f32::MAX, f32::min), p.iter().map(|q| q.x).fold(f32::MIN, f32::max))),
            _ => None,
        })
        .collect();
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    v
}

/// How many noteheads each beam spans.
fn beam_sizes(list: &corinzia_layout::DisplayList) -> Vec<usize> {
    let heads: Vec<f32> = glyphs(list, Glyph::NoteheadBlack).iter().map(|h| h.0 + 0.6).collect();
    // A head's centre is within about 0.6 of its stem, either side.
    beam_spans(list).iter().map(|(a, b)| heads.iter().filter(|x| **x > a - 0.8 && **x < b + 0.8).count()).collect()
}

#[test]
fn beams_follow_the_meter_groups_and_hand_overrides() {
    use corinzia_score::score::span;
    let eighths = "c''8 d'' e'' f'' g'' a'' b''";
    // 7/8: LilyPond's 2+2+3 by default.
    let s = score(&[("treble", &[eighths])], (7, 8), 0);
    let l = layout_line(&s, &Options::default());
    assert_eq!(beam_sizes(&l), [2, 2, 3]);
    // The meter's own groups: 3+2+2.
    let mut s = score(&[("treble", &[eighths])], (7, 8), 0);
    s.meter[0].beams = [3, 2, 2, 0, 0, 0, 0, 0];
    let l = layout_line(&s, &Options::default());
    assert_eq!(beam_sizes(&l), [3, 2, 2]);
    preview("beams-7-8", &l);
    // 4/4 eighths: half bars; a break before the third, a join into the
    // fifth (over the half bar), the last two flagged.
    let mut s = score(&[("treble", &["c''8 d'' e'' f'' g'' a'' b'' c'''"])], (4, 4), 0);
    assert_eq!(beam_sizes(&layout_line(&s, &Options::default())), [4, 4]);
    let evs = &mut s.parts[0].voices[0].events;
    evs[2].spans |= span::BEAM_BREAK;
    evs[4].spans |= span::BEAM_JOIN;
    evs[6].spans |= span::NO_BEAM;
    evs[7].spans |= span::NO_BEAM;
    let l = layout_line(&s, &Options::default());
    assert_eq!(beam_sizes(&l), [2, 4]);
    assert_eq!(glyphs(&l, Glyph::Flag8thDown).len() + glyphs(&l, Glyph::Flag8thUp).len(), 2, "two flagged eighths");
    preview("beams-by-hand", &l);
}


/// The first written quarter of every system, page by page.
fn system_starts(pages: &[corinzia_layout::DisplayList]) -> Vec<Vec<f64>> {
    pages
        .iter()
        .map(|p| {
            let mut firsts: Vec<(u32, f64)> = Vec::new();
            for c in &p.columns {
                match firsts.iter_mut().find(|f| f.0 == c.system) {
                    Some(f) => f.1 = f.1.min(c.quarter),
                    None => firsts.push((c.system, c.quarter)),
                }
            }
            firsts.sort_by_key(|f| f.0);
            firsts.into_iter().map(|f| f.1).collect()
        })
        .collect()
}

#[test]
fn breaks_by_hand_bars_per_system_and_page_text() {
    use corinzia_layout::{layout_pages, PageSpec};
    use corinzia_score::Frac;
    let bars = "c'4 d' e' f' | ".repeat(16);
    let mut s = score(&[("treble", &[bars.as_str()])], (4, 4), 0);
    s.work_title = "Suite".into();
    let auto = layout_pages(&s, &Options::default(), &PageSpec::default());
    assert_eq!(auto.len(), 1);
    // A system break before bar 3 and bar 10: systems start there.
    s.breaks = vec![(Frac::int(2), false), (Frac::int(9), false)];
    let pages = layout_pages(&s, &Options::default(), &PageSpec::default());
    let starts: Vec<f64> = system_starts(&pages).concat();
    assert!(starts.contains(&8.0) && starts.contains(&36.0), "{starts:?}");
    // Four bars a system: 0, 16, 32, 48 quarters (still breaking at bar 3 and 10).
    s.breaks.clear();
    let four = PageSpec { bars_per_system: 4, ..PageSpec::default() };
    assert_eq!(system_starts(&layout_pages(&s, &Options::default(), &four)).concat(), [0.0, 16.0, 32.0, 48.0]);
    // A page break before bar 9: two pages, the second numbered; a part's
    // pages carry its instrument as their running header.
    s.breaks = vec![(Frac::int(8), true)];
    s.instrument = "Viola".into();
    let pages = layout_pages(&s, &Options::default(), &four);
    assert_eq!(system_starts(&pages), [vec![0.0, 16.0], vec![32.0, 48.0]]);
    let texts = |p: &corinzia_layout::DisplayList| p.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.clone()) } else { None }).collect::<Vec<_>>();
    assert!(texts(&pages[1]).contains(&"2".to_string()) && texts(&pages[1]).contains(&"Viola".to_string()));
    s.instrument.clear();
    let quiet = PageSpec { page_numbers: false, ..four.clone() };
    assert!(!texts(&layout_pages(&s, &Options::default(), &quiet)[1]).contains(&"2".to_string()));
    // Header and footer texts.
    s.subtitle = "for strings".into();
    s.lyricist = "Words by N.N.".into();
    s.composer = "A. Composer".into();
    s.arranger = "arr. B".into();
    s.copyright = "© 2026 Corinzia".into();
    let p1 = texts(&layout_pages(&s, &Options::default(), &four)[0]);
    for t in ["Suite", "for strings", "Words by N.N.", "A. Composer", "arr. B", "© 2026 Corinzia"] {
        assert!(p1.contains(&t.to_string()), "{t} in {p1:?}");
    }
    // Wider note spacing: a wider natural line.
    let line = |sp: f32| layout_line(&score(&[("treble", &["c'8 d' e' f' g' a' b' c''"])], (4, 4), 0), &Options { spacing: sp, ..Options::default() }).width;
    assert!(line(1.5) > line(1.0) * 1.2);
}

#[test]
fn percussion_staves_have_shaped_heads_and_no_key() {
    // A drum set in D major: hi-hat (x) on G5, snare on C5, kick on F4;
    // and a treble staff that keeps the key.
    let mut s = score(&[("percussion", &["g''8 g'' <c'' g''>8 g'' <f' g''>2"]), ("treble", &["fis'1"])], (4, 4), 2);
    s.parts[0].head_shapes = vec![(4 + 7 * 5, 1)];
    let l = layout_line(&s, &Options::default());
    let xs = glyphs(&l, Glyph::NoteheadXBlack);
    assert_eq!(xs.len(), 4, "the hi-hat's eighths are x heads");
    assert_eq!(glyphs(&l, Glyph::NoteheadXHalf).len(), 1);
    assert_eq!(glyphs(&l, Glyph::NoteheadBlack).len(), 1, "the snare");
    assert_eq!(glyphs(&l, Glyph::NoteheadHalf).len(), 1, "the kick");
    // The key: only on the treble staff (two sharps); no accidentals on the drums.
    let sharps = glyphs(&l, Glyph::Sharp);
    assert_eq!(sharps.len(), 2);
    assert!(sharps.iter().all(|s| s.1 > 8.0), "{sharps:?}");
    assert!(glyphs(&l, Glyph::PercussionClef).len() == 1);
    preview("drums", &l);
}

#[test]
fn cue_notes_are_small() {
    // Bar 2's eighths are a cue: smaller heads, shorter stems, thinner beams.
    let mut s = score(&[("treble", &["c''4 d'' e'' f'' g''8 a'' b'' c''' d'''4 r"])], (4, 4), 2);
    for e in s.parts[0].voices[0].events.iter_mut().filter(|e| e.start >= corinzia_score::Frac::int(1) && !e.pitches.is_empty()) {
        if e.dur < corinzia_score::Frac::new(1, 4) {
            e.art |= corinzia_score::score::art::CUE;
        }
    }
    let l = layout_line(&s, &Options::default());
    preview("cue", &l);
    let scales: Vec<f32> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Glyph { glyph, scale, .. } if *glyph == Glyph::NoteheadBlack.codepoint() => Some(*scale),
            _ => None,
        })
        .collect();
    assert_eq!(scales.iter().filter(|&&s| s < 1.0).count(), 4, "{scales:?}");
    assert_eq!(scales.iter().filter(|&&s| s == 1.0).count(), 5);
}

#[test]
fn cross_staff_notes_and_a_kneed_beam() {
    // Upper staff's eighths c e g' c'': the first two written on the bass staff.
    let mut s = score(&[("treble", &["c8 e g' c'' r2"]), ("bass", &["r1"])], (4, 4), 0);
    s.parts[0].brace = true;
    let ids: Vec<u64> = s.parts[0].voices[0].events.iter().take(2).map(|e| e.id).collect();
    s.parts[0].cross = ids.iter().map(|&i| (i, 1)).collect();
    let l = layout_line(&s, &Options::default());
    preview("cross_staff", &l);
    let heads = glyphs(&l, Glyph::NoteheadBlack);
    assert_eq!(heads.len(), 4);
    let bass_top = l.staves[1].top;
    let below: Vec<_> = heads.iter().filter(|h| h.1 > bass_top - 1.0).collect();
    assert_eq!(below.len(), 2, "two heads on the bass staff: {heads:?} {bass_top}");
    // One beam (a quad) for the four eighths, between the staves.
    let quads: Vec<f32> = l.items.iter().filter_map(|i| match i { Item::Quad { p, .. } => Some(p[0].y), _ => None }).collect();
    assert_eq!(quads.len(), 1, "{quads:?}");
    assert!(quads[0] > l.staves[0].top + 4.0 && quads[0] < bass_top, "{quads:?}");
}

#[test]
fn guitar_tablature_under_the_staff() {
    // Sounding pitches on a treble_8 staff: open low E, A on the low E's
    // fifth fret... as the highest free string: E2 → 0 on string 6;
    // C4 → 1 on B (string 2); an E minor chord on the top three strings.
    let mut s = score(&[("treble_8", &["e,4 c' <g b e'>2"]), ("bass", &["c1"])], (4, 4), 0);
    s.parts[0].tab = vec![40, 45, 50, 55, 59, 64];
    let l = layout_line(&s, &Options::default());
    preview("tab", &l);
    let frets: Vec<(String, f32)> = l.items.iter().filter_map(|i| match i { Item::Text { text, at, anchor: 1, .. } => Some((text.clone(), at.y)), _ => None }).collect();
    let names: Vec<&str> = frets.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["0", "1", "0", "0", "0"], "{frets:?}");
    // The low E on the bottom line, five lines (7.5 spaces) under the chord's E.
    assert!((frets[0].1 - frets[2].1 - 7.5).abs() < 0.01, "{frets:?}");
    // The tab sits under the guitar staff, and the bass staff moved down below it.
    assert!(frets[0].1 > l.staves[0].top + 6.0);
    assert!(l.staves[1].top > frets[0].1 + 1.0, "{} {:?}", l.staves[1].top, frets);
    assert_eq!(glyphs(&l, Glyph::TabClef6).len(), 1);
}

#[test]
fn bass_tablature_any_strings_chosen_strings_capo_and_unplayable_notes() {
    let frets = |l: &corinzia_layout::display::DisplayList| -> Vec<(String, f32)> { l.items.iter().filter_map(|i| match i { Item::Text { text, at, anchor: 1, .. } => Some((text.clone(), at.y)), _ => None }).collect() };
    // A five-string bass: low B open on the fifth string; the A an octave
    // above (A1) forced onto the B string (fret 10); A0 below the low B: "?".
    let mut s = score(&[("bass_8", &["b,,,4 a,, a,, a,,,"])], (4, 4), 0);
    s.parts[0].tab = vec![23, 28, 33, 38, 43];
    if let Some(e) = s.parts[0].voices[0].events.get_mut(2) {
        e.strings = vec![5];
    }
    let l = layout_line(&s, &Options::default());
    let f = frets(&l);
    let names: Vec<&str> = f.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["0", "0", "10", "?"], "{f:?}");
    // Five lines: the open B and the forced A on the bottom one, the open A two up.
    assert!((f[0].1 - f[2].1).abs() < 0.01 && (f[0].1 - f[1].1 - 3.0).abs() < 0.01, "{f:?}");
    assert_eq!(glyphs(&l, Glyph::TabClef6).len(), 1);
    // A capo at the 2nd fret: C#1 is now the lowest open string's note,
    // so the low B can't be played either.
    s.parts[0].capo = 2;
    s.parts[0].voices[0].events[2].strings.clear();
    let l = layout_line(&s, &Options::default());
    let names: Vec<String> = frets(&l).into_iter().map(|f| f.0).collect();
    // A1 from the capo on the E string (F#1): fret 3.
    assert_eq!(names, ["?", "3", "3", "?"]);
}

#[test]
fn an_audio_staff_is_one_line_with_its_clips_boxed() {
    use corinzia_score::score::{LineKind, LineSpan, Text};
    use corinzia_score::Frac;
    let mut s = score(&[("treble", &["c''4 d'' e'' f'' | g''1"]), ("treble", &[""])], (4, 4), 2);
    let tape = &mut s.parts[1];
    (tape.name, tape.audio, tape.voices) = ("Tape".into(), true, vec![]);
    tape.texts = vec![Text { id: 700, at: Frac::new(1, 2), text: "Rain.wav".into(), technique: true }];
    tape.lines = vec![LineSpan { id: 700, from: Frac::new(1, 2), to: Frac::new(5, 4), kind: LineKind::Cue }];
    let l = layout_line(&s, &Options::default());
    preview("audio", &l);
    let (music, audio) = (&l.staves[0], &l.staves[1]);
    assert!(!music.single && audio.single);
    assert_eq!(audio.line_ys().collect::<Vec<_>>(), [audio.top + 2.0]);
    // No rests on it; one clef, one key signature, one time signature (the music's).
    assert!(glyphs(&l, Glyph::RestWhole).iter().all(|g| g.1 < music.top + 5.0));
    assert_eq!(glyphs(&l, Glyph::GClef).len(), 1);
    assert_eq!(glyphs(&l, Glyph::Sharp).iter().filter(|g| g.1 < music.top + 5.0).count(), glyphs(&l, Glyph::Sharp).len());
    assert_eq!(glyphs(&l, Glyph::TimeSigDigit(4)).len(), 2);
    // The file's name in bold, boxed above the line, and the clip's line along it.
    let label = l.items.iter().find_map(|i| match i {
        Item::Text { text, at, bold: true, id: 700, .. } if text == "Rain.wav" => Some(*at),
        _ => None,
    });
    let label = label.expect("the file's name");
    assert!(label.y < audio.top + 2.0 && label.y > audio.top - 2.0, "just above the line: {label:?}");
    let along = l.items.iter().filter(|i| matches!(i, Item::Line { from, to, id: 700, .. } if from.y == to.y && (from.y - audio.top - 2.0).abs() < 1e-4 && to.x > from.x + 2.0)).count();
    assert_eq!(along, 1, "the clip's line along the staff");
    // The barlines cross the one line a space each way.
    assert!(l.items.iter().any(|i| matches!(i, Item::Line { from, to, id: 0, .. } if from.x == to.x && (from.y - audio.top - 1.0).abs() < 1e-4 && (to.y - audio.top - 3.0).abs() < 1e-4)));
}

#[test]
fn a_slur_keeps_a_staccato_inside_it() {
    // Stems up: the slur goes under the heads, and round the last note's dot.
    let s = score(&[("treble", &["f'4( g' a' e'-.)"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("slur-staccato", &l);
    let dot = glyphs(&l, Glyph::StaccatoBelow);
    assert_eq!(dot.len(), 1);
    let (end_x, end_y) = l
        .items
        .iter()
        .find_map(|i| match i {
            Item::Crescent { to, .. } => Some((to.x, to.y)),
            _ => None,
        })
        .expect("the slur");
    let dot_bottom = dot[0].1 + 0.2;
    assert!(end_y > dot_bottom, "the slur's end ({end_x}, {end_y}) passes under the dot (bottom {dot_bottom})");
}

#[test]
fn a_chords_accidentals_stack_as_lilypond_stacks_them() {
    // C♯ E♯ G♯ C♯': the C♯s an octave apart share a column; none overlap;
    // all clear the heads.
    let s = score(&[("treble", &["<cis' eis' gis' cis''>1"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("accidentals-chord", &l);
    let sharps = glyphs(&l, Glyph::Sharp);
    assert_eq!(sharps.len(), 4);
    let heads = glyphs(&l, Glyph::NoteheadWhole);
    let head_x = heads.iter().map(|h| h.0).fold(f32::MAX, f32::min);
    let w = corinzia_layout::font::Font::bravura().bbox(Glyph::Sharp);
    for s in &sharps {
        assert!(s.0 + w.width() <= head_x - 0.1, "left of the heads: {s:?} vs {head_x}");
    }
    // The two C♯ (lowest and highest) in one column.
    let (lo, hi) = (sharps.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap(), sharps.iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap());
    assert!((lo.0 - hi.0).abs() < 1e-4, "octaves aligned: {lo:?} {hi:?}");
    // No two overlap.
    for (i, a) in sharps.iter().enumerate() {
        for b in &sharps[i + 1..] {
            let x_overlap = (a.0 - b.0).abs() < w.width();
            let y_overlap = (a.1 - b.1).abs() < w.ne.1 - w.sw.1;
            assert!(!(x_overlap && y_overlap), "{a:?} and {b:?} collide");
        }
    }
}

#[test]
fn a_rest_moves_clear_of_the_other_voice() {
    // Voice 1 rests while voice 2 (stems down) climbs to c'''.
    let s = score(&[("treble", &["r4 r r r", "c'''4 g' e' c'"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("rest-collision", &l);
    let rests = glyphs(&l, Glyph::RestQuarter);
    let heads = glyphs(&l, Glyph::NoteheadBlack);
    let first_rest = rests.iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let high = heads.iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    let b = corinzia_layout::font::Font::bravura().bbox(Glyph::RestQuarter);
    let rest_bottom = first_rest.1 - b.sw.1;
    assert!(rest_bottom <= high.1 - 0.5 - 0.7, "the rest ({first_rest:?}, bottom {rest_bottom}) clears c''' ({high:?})");
    // Where the other voice is low, the rest stays at its voiced place.
    let last = rests.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let top = l.staves[0].top;
    assert!((last.1 - (top + 0.0)).abs() < 0.01, "{last:?}");
}

#[test]
fn a_chords_ties_split_up_and_down() {
    // <e' g' d'' f''>2~ q, around the middle line: the two lower ties curve
    // down, the two upper up (an inner tie by its side of the middle line).
    let s = score(&[("treble", &["<e' g' d'' f''>2~ q"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("chord-ties", &l);
    let mut ties: Vec<(f32, f32)> = l
        .items
        .iter()
        .filter_map(|i| match i {
            // (the end's y, the middle's offset from it: < 0 curving up)
            Item::Crescent { from, c1, .. } => Some((from.y, c1.y - from.y)),
            _ => None,
        })
        .collect();
    assert_eq!(ties.len(), 4);
    ties.sort_by(|a, b| b.0.total_cmp(&a.0)); // lowest first
    assert!(ties[0].1 > 0.0 && ties[1].1 > 0.0, "the lower two curve down: {ties:?}");
    assert!(ties[2].1 < 0.0 && ties[3].1 < 0.0, "the upper two curve up: {ties:?}");
}

#[test]
fn rests_in_two_voices_do_not_collide() {
    // Both voices rest together: the two rests do not overlap.
    for (a, b) in [("r2 c''2", "r2 c'2"), ("r4 c''2.", "r4 c'2.")] {
        let s = score(&[("treble", &[a, b])], (4, 4), 0);
        let l = layout_line(&s, &Options::default());
        let all: Vec<(f32, f32)> = [Glyph::RestHalf, Glyph::RestQuarter].iter().flat_map(|g| {
            let bb = corinzia_layout::font::Font::bravura().bbox(*g);
            glyphs(&l, *g).into_iter().map(move |r| (r.1 - bb.ne.1, r.1 - bb.sw.1))
        }).collect();
        assert_eq!(all.len(), 2, "{a} / {b}");
        let (p, q) = (all[0], all[1]);
        let overlap = p.1.min(q.1) - p.0.max(q.0);
        assert!(overlap <= 1e-3, "{a} / {b}: the rests overlap by {overlap}: {all:?}");
    }
}

#[test]
fn flats_tuck_into_each_other_closer_than_their_boxes() {
    // B♭ and E♭ a fourth apart: the lower flat's stem (narrow at the top)
    // tucks under the upper's bowl, nearer than two boxes would allow.
    let s = score(&[("treble", &["<bes' ees''>1"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("accidentals-flats", &l);
    let flats = glyphs(&l, Glyph::Flat);
    assert_eq!(flats.len(), 2);
    let w = corinzia_layout::font::Font::bravura().bbox(Glyph::Flat).width();
    let span = (flats[0].0 - flats[1].0).abs();
    assert!(span > 0.1 && span < w + 0.2 - 0.3, "the flats are {span} apart (boxes would need {})", w + 0.2);
}

#[test]
fn a_chords_ties_keep_apart() {
    // A five-note chord tied over: no two ties' middles nearer than
    // LilyPond's tie-tie collision distance.
    let s = score(&[("treble", &["<c' e' g' b' d''>2~ q"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("chord-ties-5", &l);
    let mids: Vec<f32> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Crescent { from, c1, d1, .. } => Some(from.y + 0.75 * ((c1.y + d1.y) / 2.0 - from.y)),
            _ => None,
        })
        .collect();
    assert_eq!(mids.len(), 5);
    for (i, a) in mids.iter().enumerate() {
        for b in &mids[i + 1..] {
            assert!((a - b).abs() >= 0.45, "ties at {a} and {b} touch: {mids:?}");
        }
    }
}

#[test]
fn a_tie_keeps_clear_of_its_notes_dot() {
    // d''4. (on a line, stem down: the tie goes up, where the dot is).
    let s = score(&[("treble", &["d''4.~ d''8 r2"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("tie-dot", &l);
    let dot = glyphs(&l, Glyph::Dot);
    assert_eq!(dot.len(), 1);
    let (dx, dy) = (dot[0].0 + 0.1, dot[0].1);
    let tie = l
        .items
        .iter()
        .find_map(|i| match i {
            Item::Crescent { from, c1, c2, to, d1, d2, .. } => Some([*from, pt_mid(*c1, *d1), pt_mid(*c2, *d2), *to]),
            _ => None,
        })
        .expect("the tie");
    // The midline's y at the dot's x (sampled).
    let at = |t: f32| {
        let u = 1.0 - t;
        let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
        (f(tie[0].x, tie[1].x, tie[2].x, tie[3].x), f(tie[0].y, tie[1].y, tie[2].y, tie[3].y))
    };
    if (tie[0].x..=tie[3].x).contains(&dx) {
        let y = (0..=200).map(|k| at(k as f32 / 200.0)).min_by(|a, b| (a.0 - dx).abs().total_cmp(&(b.0 - dx).abs())).unwrap().1;
        assert!((y - dy).abs() >= 0.2, "the tie passes the dot: {y} vs {dy}");
    }
}

fn pt_mid(a: corinzia_layout::display::Point, b: corinzia_layout::display::Point) -> corinzia_layout::display::Point {
    corinzia_layout::display::Point { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 }
}

#[test]
fn articulations_sit_as_lilypond_places_its_scripts() {
    let font = corinzia_layout::font::Font::bravura();
    let centre = |g: Glyph, y: f32| {
        let b = font.bbox(g);
        y - (b.ne.1 + b.sw.1) / 2.0
    };
    // Stem-down c'' (third space): the staccato above, centred in the space
    // over the next line (y 0.5); stem-up g': below, in the space under it.
    let s = score(&[("treble", &["c''4-. g'-. g'-> c''->"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let above = glyphs(&l, Glyph::StaccatoAbove);
    let below = glyphs(&l, Glyph::StaccatoBelow);
    assert_eq!(above.len(), 1);
    assert_eq!(below.len(), 1);
    assert!((centre(Glyph::StaccatoAbove, above[0].1) - 0.5).abs() < 1e-3, "{above:?}");
    assert!((centre(Glyph::StaccatoBelow, below[0].1) - 4.5).abs() < 1e-3, "{below:?}");
    // Accents are not quantized: the staff joins their support, so they
    // sit outside it, staff-padding (0.25) away.
    let acc_below = glyphs(&l, Glyph::AccentBelow);
    let acc_above = glyphs(&l, Glyph::AccentAbove);
    assert_eq!((acc_below.len(), acc_above.len()), (1, 1), "single-note accents are drawn");
    let b = font.bbox(Glyph::AccentBelow);
    assert!(acc_below[0].1 - b.ne.1 >= 4.25 - 1e-3, "{acc_below:?}");
    let b = font.bbox(Glyph::AccentAbove);
    assert!(acc_above[0].1 - b.sw.1 <= -0.25 + 1e-3, "{acc_above:?}");
}

#[test]
fn tuplet_brackets_follow_lilypond() {
    // Up, up, down: most stems point up, so the bracket goes above (LilyPond's
    // get_default_dir); here the staff holds it level.
    let s = score(&[("treble", &["\\tuplet 3/2 { e'4 g' c'' } c''2"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let above = l.items.iter().filter(|i| matches!(i, Item::Line { from, to, .. } if (to.x - from.x).abs() > 0.5 && from.y < -0.25 && (from.y - to.y).abs() < 1e-4)).count();
    assert_eq!(above, 2, "a level bracket above");
    // Stems down and rising: below, sloping up with the notes.
    let s = score(&[("treble", &["\\tuplet 3/2 { c''4 d'' e'' } c''2"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let digit = glyphs(&l, Glyph::TupletDigit(3));
    assert_eq!(digit.len(), 1);
    let lines: Vec<(f32, f32, f32, f32)> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { from, to, .. } if (to.x - from.x).abs() > 0.5 && from.y > 4.0 => Some((from.x, from.y, to.x, to.y)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 2, "two halves below the staff: {lines:?}");
    // Rising to the right (y down).
    assert!(lines[1].3 < lines[0].1, "{lines:?}");
    // Clear of the staff by more than staff-padding.
    assert!(lines.iter().all(|l| l.1 > 4.25 && l.3 > 4.25));
    preview("tuplet-brackets", &l);
}

#[test]
fn grace_notes_on_a_beat_end_an_automatic_beam() {
    // As LilyPond: graces on beat 2 split c d | e f; graces off the beat
    // leave the beam whole.
    let count = |src: &str| {
        let s = score(&[("treble", &[src])], (4, 4), 0);
        let l = layout_line(&s, &Options::default());
        // Main-size beams only (grace beams are thinner).
        l.items.iter().filter(|i| matches!(i, Item::Quad { p, .. } if (p[3].y - p[0].y).abs() > 0.4)).count()
    };
    assert_eq!(count("c''8 d'' \\grace { e''16 f'' } e''8 f'' g''2"), 2);
    assert_eq!(count("c''8 d'' e'' \\grace f''16 g''8 a''2"), 1);
}

#[test]
fn dynamics_are_centred_by_their_ink_and_stay_inside_their_bar() {
    let font = corinzia_layout::font::Font::bravura();
    let s = score(&[("treble", &["r1 <d' fis'>1\\pp g'4\\mf a' b' c''"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let bars: Vec<f32> = l.items.iter().filter_map(|i| match i { Item::Line { from, to, .. } if (from.x - to.x).abs() < 1e-3 && (to.y - from.y).abs() > 3.9 => Some(from.x), _ => None }).collect();
    let ink = |cps: &[u32]| -> (f32, f32) {
        l.items.iter().filter(|i| matches!(i, Item::Glyph { glyph, .. } if cps.contains(glyph))).map(|i| i.bounds(font)).fold((f32::MAX, f32::MIN), |a, r| (a.0.min(r[0]), a.1.max(r[2])))
    };
    // The pp's ink is centred on the whole notes (Bravura's p reaches left
    // of its origin; that must not shift it).
    let heads = glyphs(&l, Glyph::NoteheadWhole);
    let head_mid = heads[0].0 + font.bbox(Glyph::NoteheadWhole).width() / 2.0;
    let pp = ink(&[0xE520]);
    let pp = (pp.0, l.items.iter().filter(|i| matches!(i, Item::Glyph { glyph: 0xE520, .. })).map(|i| i.bounds(font)[2]).fold(f32::MIN, f32::max).min(pp.1));
    assert!(((pp.0 + pp.1) / 2.0 - head_mid).abs() < 0.3, "pp {pp:?}, head centre {head_mid}");
    // Every dynamic's ink keeps clear of every barline.
    for i in l.items.iter().filter(|i| matches!(i, Item::Glyph { glyph, .. } if (0xE520..0xE530).contains(glyph))) {
        let r = i.bounds(font);
        assert!(bars.iter().all(|&b| r[2] < b - 0.3 || r[0] > b + 0.3), "{r:?} against {bars:?}");
    }
}

#[test]
fn a_run_of_hairpins_and_dynamics_shares_one_line() {
    // The pp under the low chord at the end pulls the hairpins down with it
    // (one DynamicLineSpanner); hairpins are centred 0.6 above its baseline.
    let s = score(&[("treble", &["c''1\\cr d''1\\decr <a c' e'>1\\pp r1"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let pp_y = glyphs(&l, Glyph::DynamicP).iter().map(|g| g.1).fold(f32::MIN, f32::max);
    let centres: Vec<f32> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { from, to, .. } if (to.x - from.x).abs() > 1.0 && (to.y - from.y).abs() > 0.05 && from.y > 4.0 => Some((from.y + to.y) / 2.0),
            _ => None,
        })
        .collect();
    assert_eq!(centres.len(), 4, "two hairpins of two lines each");
    // Each hairpin's two lines are symmetric about the line's centre.
    let mid = (centres[0] + centres[1]) / 2.0;
    assert!((mid - (pp_y - 0.6)).abs() < 0.05, "hairpin centre {mid}, pp baseline {pp_y}");
    let mid2 = (centres[2] + centres[3]) / 2.0;
    assert!((mid2 - mid).abs() < 0.05);
}

#[test]
fn tremolo_slashes_cross_the_stem() {
    // Stem up, stem down, and a stem-up chord.
    let mut s = score(&[("treble", &["g'4 d''4 <e' g' b'>4 r4"])], (4, 4), 0);
    for e in s.parts[0].voices[0].events.iter_mut().filter(|e| !e.pitches.is_empty()) {
        e.art |= corinzia_score::score::art::TREMOLO;
    }
    let l = layout_line(&s, &Options::default());
    let font = corinzia_layout::font::Font::bravura();
    let stems: Vec<(f32, f32, f32)> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { from, to, .. } if (from.x - to.x).abs() < 1e-4 && (to.y - from.y).abs() > 2.5 && (to.y - from.y).abs() < 6.0 => Some((from.x, from.y.min(to.y), from.y.max(to.y))),
            _ => None,
        })
        .collect();
    let heads: Vec<[f32; 4]> = l.items.iter().filter(|i| matches!(i, Item::Glyph { glyph, .. } if *glyph == Glyph::NoteheadBlack.codepoint())).map(|i| i.bounds(font)).collect();
    // Each note's three strokes (LilyPond's StemTremolo: drawn, not a glyph).
    let ids: Vec<u64> = s.parts[0].voices[0].events.iter().filter(|e| !e.pitches.is_empty()).map(|e| e.id).collect();
    let slashes: Vec<[f32; 4]> = ids
        .iter()
        .map(|&nid| {
            let qs: Vec<[f32; 4]> = l.items.iter().filter(|i| matches!(i, Item::Quad { id, .. } if *id == nid)).map(|i| i.bounds(font)).collect();
            assert_eq!(qs.len(), 3);
            qs.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, r| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])])
        })
        .collect();
    assert_eq!(slashes.len(), 3);
    for r in &slashes {
        let (cx, cy) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
        let stem = stems.iter().find(|s| (s.0 - cx).abs() < 0.05 && cy > s.1 && cy < s.2);
        assert!(stem.is_some(), "centred on a stem: {r:?} vs {stems:?}");
        assert!(heads.iter().all(|h| r[3] <= h[1] + 0.05 || r[1] >= h[3] - 0.05 || r[2] <= h[0] || r[0] >= h[2]), "clear of the heads: {r:?}");
    }
    preview("tremolo", &l);
}

#[test]
fn empty_staves_leave_later_systems() {
    use corinzia_layout::{layout_pages, PageSpec};
    // Three staves; the middle one rests from bar 5 on.
    let busy = std::iter::repeat_n("c''4 d'' e'' f''", 12).collect::<Vec<_>>().join(" ");
    let resting = format!("{} {}", std::iter::repeat_n("g'1", 4).collect::<Vec<_>>().join(" "), std::iter::repeat_n("r1", 8).collect::<Vec<_>>().join(" "));
    let s = score(&[("treble", &[busy.as_str()]), ("treble", &[resting.as_str()]), ("bass", &[busy.replace("''", "").as_str()])], (4, 4), 0);
    let spec = PageSpec { bars_per_system: 4, ..PageSpec::default() };
    let staves_per_system = |opt: &Options| -> Vec<Vec<usize>> {
        let pages = layout_pages(&s, opt, &spec);
        let mut out: Vec<Vec<usize>> = Vec::new();
        for p in &pages {
            let mut systems: Vec<u32> = p.staves.iter().map(|st| st.system).collect();
            systems.dedup();
            for sys in systems {
                out.push(p.staves.iter().filter(|st| st.system == sys).map(|st| st.part).collect());
            }
        }
        out
    };
    assert!(staves_per_system(&Options::default()).iter().all(|s| s == &[0, 1, 2]), "all shown by default");
    let hidden = staves_per_system(&Options { hide_empty: true, ..Options::default() });
    assert_eq!(hidden.len(), 3);
    assert_eq!(hidden[0], [0, 1, 2], "the first system shows every staff");
    assert_eq!(hidden[1], [0, 2], "later ones only those that play (by their score numbers)");
    assert_eq!(hidden[2], [0, 2]);
}

#[test]
fn a_change_at_the_next_system_is_shown_at_the_end_of_this_one() {
    use corinzia_layout::{layout_pages, PageSpec};
    use corinzia_score::score::{Key, Meter};
    use corinzia_score::Frac;
    let music = std::iter::repeat_n("c''4 d'' e'' f''", 4).chain(std::iter::repeat_n("d''4 e'' fis''", 4)).collect::<Vec<_>>().join(" ");
    let mut s = score(&[("treble", &[music.as_str()])], (4, 4), 0);
    // D major and 3/4 from bar 5, the second system's first bar.
    s.keys.push(Key { at: Frac::int(4), fifths: 2, minor: false });
    s.meter.push(Meter { at: Frac::int(4), num: 3, den: 4, pickup: false, beams: [0; 8], hidden: false, common: false });
    let pages = layout_pages(&s, &Options::default(), &PageSpec { bars_per_system: 4, ..PageSpec::default() });
    let p = &pages[0];
    let first = p.staves.iter().find(|st| st.system == 0).unwrap();
    let second_top = p.staves.iter().find(|st| st.system == 1).unwrap().top;
    let in_first = |y: f32| y < first.top + 6.0 && y > first.top - 2.0;
    let sharps: Vec<f32> = glyphs(p, Glyph::Sharp).into_iter().filter(|g| in_first(g.1)).map(|g| g.0).collect();
    let threes: Vec<f32> = glyphs(p, Glyph::TimeSigDigit(3)).into_iter().filter(|g| in_first(g.1)).map(|g| g.0).collect();
    let last_note = glyphs(p, Glyph::NoteheadBlack).into_iter().filter(|g| in_first(g.1)).map(|g| g.0).fold(0.0f32, f32::max);
    assert_eq!(sharps.len(), 2, "D major's two sharps at the end of the first system");
    assert!(sharps.iter().all(|x| *x > last_note), "after its music");
    assert_eq!(threes.len(), 1, "and the 3/4");
    assert!(threes[0] > sharps[0]);
    assert!(first.right <= p.width, "within the page");
    // The second system still opens with them.
    assert_eq!(glyphs(p, Glyph::Sharp).into_iter().filter(|g| g.1 > second_top - 2.0 && g.1 < second_top + 6.0).count(), 2);
    preview("courtesy", p);
}

#[test]
fn courtesy_accidentals_after_the_barline_and_ties() {
    // C major: F# in bar 1, then F in bar 2 takes a courtesy natural (its
    // first time only; G is untouched).
    let s = score(&[("treble", &["fis''4 g'' a'' b'' f''4 g'' f'' g''"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::Natural).len(), 1, "one courtesy natural");
    // Another octave is another note: no courtesy.
    let s = score(&[("treble", &["fis''4 g'' a'' b'' f'4 g' a' b'"])], (4, 4), 0);
    assert_eq!(glyphs(&layout_line(&s, &Options::default()), Glyph::Natural).len(), 0);
    // A key signature's change needs none: G major then C major.
    let mut s = score(&[("treble", &["fis''4 g'' a'' b'' f''4 g'' a'' b''"])], (4, 4), 1);
    s.keys.push(corinzia_score::score::Key { at: corinzia_score::Frac::int(1), fifths: 0, minor: false });
    let l = layout_line(&s, &Options::default());
    let naturals = glyphs(&l, Glyph::Natural).len();
    assert_eq!(naturals, 1, "the key's cancellation only");
    // Tied over the barline: the F# after the tie restates its sharp.
    let s = score(&[("treble", &["c''2. fis''4~ fis''4 fis'' f''2"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::Sharp).len(), 2, "bar 1's, and restated after the tie");
    assert_eq!(glyphs(&l, Glyph::Natural).len(), 1);
    preview("courtesy-accidentals", &l);
}

#[test]
fn common_and_cut_time_are_written_as_symbols() {
    use corinzia_score::Frac;
    let mut s = score(&[("treble", &["c''1 c''1 c''2 c'' c''1"])], (4, 4), 0);
    s.meter[0].common = true;
    s.meter.push(corinzia_score::score::Meter { at: Frac::int(2), num: 2, den: 2, pickup: false, beams: [0; 8], hidden: false, common: true });
    // Back to 4/4 written out: the digits again (the same meter, another sign).
    s.meter.push(corinzia_score::score::Meter { at: Frac::int(3), num: 4, den: 4, pickup: false, beams: [0; 8], hidden: false, common: false });
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::TimeSigCommon).len(), 1);
    assert_eq!(glyphs(&l, Glyph::TimeSigCut).len(), 1);
    assert_eq!(glyphs(&l, Glyph::TimeSigDigit(4)).len(), 2, "4/4 written out where it changes back");
    // On the middle line.
    let top = l.staves[0].top;
    assert!(glyphs(&l, Glyph::TimeSigCommon).iter().all(|g| (g.1 - (top + 2.0)).abs() < 1e-3));
    preview("common-time", &l);
}

#[test]
fn every_clef_reads_its_lines_rightly() {
    use corinzia_layout::layout::clef_middle;
    use corinzia_score::score::clef::CLEFS;
    // The middle line's note (C4 = 28), as each clef has it.
    let expected = [
        ("treble", 34),       // B4
        ("treble_8", 27),     // B3
        ("treble^8", 41),     // B5
        ("treble_15", 20),    // B2
        ("treble^15", 48),    // B6
        ("french", 36),       // D5
        ("soprano", 32),      // G4
        ("mezzosoprano", 30), // E4
        ("alto", 28),         // C4
        ("tenor", 26),        // A3
        ("baritone", 24),     // F3
        ("varbaritone", 24),  // F3
        ("bass", 22),         // D3
        ("bass_8", 15),       // D2
        ("bass^8", 29),       // D4
        ("bass_15", 8),       // D1
        ("subbass", 20),      // B2
        ("percussion", 34),
    ];
    assert_eq!(expected.len(), CLEFS.len());
    for (clef, middle) in expected {
        assert_eq!(clef_middle(clef), middle, "{clef}");
    }
    // A soprano clef's C sits on the bottom line; middle C there is on it.
    let s = score(&[("soprano", &["c'1"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let top = l.staves[0].top;
    assert!((glyphs(&l, Glyph::CClef)[0].1 - (top + 4.0)).abs() < 1e-3, "on the bottom line");
    assert!((glyphs(&l, Glyph::NoteheadWhole)[0].1 - (top + 4.0)).abs() < 1e-3, "middle C on the bottom line");
    // A French violin clef's G on the bottom line.
    let s = score(&[("french", &["g'1"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    assert!((glyphs(&l, Glyph::GClef)[0].1 - (l.staves[0].top + 4.0)).abs() < 1e-3);
    // Octave clefs carry their 8 or 15.
    for (clef, g) in [("treble^8", Glyph::GClef8va), ("treble^15", Glyph::GClef15ma), ("treble_15", Glyph::GClef15mb), ("bass^8", Glyph::FClef8va), ("bass_15", Glyph::FClef15mb)] {
        let s = score(&[(clef, &["c'1"])], (4, 4), 0);
        assert_eq!(glyphs(&layout_line(&s, &Options::default()), g).len(), 1, "{clef}");
    }
}

#[test]
fn trill_lines_glissandi_and_tremolos_between_notes() {
    use corinzia_score::score::{span, LineKind, LineSpan};
    use corinzia_score::Frac;
    // c''2 (trill line) | g'4 (gliss) c'' | c'4 e' (a tremolo pair: halves) r2
    let mut s = score(&[("treble", &["c''2 r2 g'4 c'' r2 c'4 e' r2"])], (4, 4), 0);
    let evs = &mut s.parts[0].voices[0].events;
    let gliss_id = evs[2].id;
    evs[2].spans |= span::GLISS;
    let trem_id = evs[5].id;
    evs[5].spans |= span::TREM_PAIR;
    s.parts[0].lines.push(LineSpan { id: 900, from: Frac::ZERO, to: Frac::new(1, 2), kind: LineKind::Trill });
    let l = layout_line(&s, &Options::default());
    // The trill line: "tr" and a wavy line after it, above the staff.
    let tr = glyphs(&l, Glyph::Trill);
    let wiggles = glyphs(&l, Glyph::WiggleTrill);
    assert_eq!(tr.len(), 1);
    assert!(!wiggles.is_empty() && wiggles.iter().all(|w| w.0 > tr[0].0 && w.1 < l.staves[0].top), "{wiggles:?}");
    // The glissando: a line rising from G4 to C5.
    let lines: Vec<(f32, f32, f32, f32)> = l.items.iter().filter_map(|i| match i { Item::Line { from, to, id, .. } if *id == gliss_id && (to.x - from.x) > 0.0 => Some((from.x, from.y, to.x, to.y)), _ => None }).collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].3 < lines[0].1, "rising");
    // The tremolo: two half-note heads, three strokes between them.
    let quads = l.items.iter().filter(|i| matches!(i, Item::Quad { id, .. } if *id == trem_id)).count();
    assert_eq!(quads, 3);
    assert_eq!(glyphs(&l, Glyph::NoteheadHalf).len(), 3, "the trilled half and the pair's two halves");
    preview("trill-gliss-tremolo", &l);
}

#[test]
fn let_ring_ties_cresc_in_words_and_rit_lines() {
    use corinzia_score::score::{span, Tempo};
    use corinzia_score::Frac;
    let mut s = score(&[("treble", &["c''4 r4 r2 c''4 d'' e'' f'' g''1"])], (4, 4), 0);
    let evs = &mut s.parts[0].voices[0].events;
    let lv = evs[0].pitches[0].id;
    evs[0].spans |= span::LET_RING;
    // cresc. in words from c'' (bar 2) to g'' (bar 3).
    let hp = corinzia_score::score::ids::hairpin(evs[3].id);
    evs[3].spans |= span::CRESC_START | span::TEXT_HAIRPIN;
    evs[7].spans |= span::HAIRPIN_END;
    // rit. from bar 2 to bar 3, arriving at a hidden mark.
    s.tempo = vec![
        Tempo { id: corinzia_score::score::ids::tempo(0), at: Frac::ZERO, bpm: 100.0, text: String::new(), ramp: false, hidden: false },
        Tempo { id: corinzia_score::score::ids::tempo(1), at: Frac::int(1), bpm: 100.0, text: "rit.".into(), ramp: true, hidden: false },
        Tempo { id: corinzia_score::score::ids::tempo(2), at: Frac::int(2), bpm: 80.0, text: String::new(), ramp: false, hidden: true },
    ];
    let l = layout_line(&s, &Options::default());
    // Let ring: a short tie from the head, into nothing.
    let ties: Vec<(f32, f32)> = l.items.iter().filter_map(|i| match i { Item::Crescent { from, to, id, .. } if *id == lv => Some((from.x, to.x)), _ => None }).collect();
    assert_eq!(ties.len(), 1);
    let len = ties[0].1 - ties[0].0;
    // LilyPond: 1.75 for c''4 (from the head's middle to 1.5 past it, less the gaps).
    assert!((len - 1.75).abs() < 0.1, "{ties:?}");
    // cresc. in words and dashes: no wedge.
    let texts = |id: u64| l.items.iter().filter_map(|i| match i { Item::Text { text, italic: true, id: tid, .. } if *tid == id => Some(text.clone()), _ => None }).collect::<Vec<_>>();
    assert_eq!(texts(hp), ["cresc."]);
    let dash = |id: u64| l.items.iter().filter(|i| matches!(i, Item::Line { from, to, id: lid, .. } if *lid == id && (from.y - to.y).abs() < 1e-3 && (to.x - from.x) <= 0.61)).count();
    assert!(dash(hp) >= 3, "dashes");
    // rit. in words, dashed to where it arrives; the arrival not printed.
    assert_eq!(texts(corinzia_score::score::ids::tempo(1)), ["rit."]);
    assert!(dash(corinzia_score::score::ids::tempo(1)) >= 3);
    assert!(!l.items.iter().any(|i| i.id() == corinzia_score::score::ids::tempo(2)), "hidden");
    assert!(l.signposts.iter().any(|i| i.id() == corinzia_score::score::ids::tempo(2)), "its sign");
    preview("lv-cresc-rit", &l);
}

#[test]
fn tremolo_strokes_whole_note_tremolos_and_wavy_glissandi() {
    use corinzia_score::score::{art, span};
    // g'4 (one stroke) g'4 (two) c'4 e'4 (a pair, two strokes) | c''1 (three, no stem) | g'2 (wavy gliss) c''2
    let mut s = score(&[("treble", &["g'4 g'4 c'4 e'4 c''1 g'2 c''2 d'1 g'1"])], (4, 4), 0);
    let evs = &mut s.parts[0].voices[0].events;
    evs[0].art |= art::TREMOLO;
    evs[0].spans |= span::strokes_bits(1);
    evs[1].art |= art::TREMOLO;
    evs[1].spans |= span::strokes_bits(2);
    let evs_ids = [evs[0].id, evs[1].id];
    let pair_id = evs[2].id;
    evs[2].spans |= span::TREM_PAIR | span::strokes_bits(2);
    let whole_id = evs[4].id;
    evs[4].art |= art::TREMOLO;
    let gliss_id = evs[5].id;
    evs[5].spans |= span::GLISS | span::WAVY;
    let long_id = evs[7].id;
    evs[7].spans |= span::GLISS;
    let l = layout_line(&s, &Options::default());
    let strokes = |nid: u64| l.items.iter().filter(|i| matches!(i, Item::Quad { id, .. } if *id == nid)).count();
    assert_eq!(strokes(evs_ids[0]), 1);
    assert_eq!(strokes(evs_ids[1]), 2);
    let quads = l.items.iter().filter(|i| matches!(i, Item::Quad { id, .. } if *id == pair_id)).count();
    assert_eq!(quads, 2, "two strokes between the pair");
    // The whole note's strokes stand clear above its head (it sits high: below? it is C5, above the middle, so under it).
    let font = corinzia_layout::font::Font::bravura();
    let whole: Vec<[f32; 4]> = l.items.iter().filter(|i| matches!(i, Item::Quad { id, .. } if *id == whole_id)).map(|i| i.bounds(font)).collect();
    assert_eq!(whole.len(), 3);
    let whole = vec![whole.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, r| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[2]), a[3].max(r[3])])];
    let head: Vec<[f32; 4]> = l.items.iter().filter(|i| matches!(i, Item::Glyph { glyph, .. } if *glyph == Glyph::NoteheadWhole.codepoint())).map(|i| i.bounds(font)).collect();
    assert_eq!(whole.len(), 1);
    assert!(whole[0][1] >= head[0][3] - 0.01 || whole[0][3] <= head[0][1] + 0.01, "clear of the head: {whole:?} {head:?}");
    // The wavy glissando: many short strokes, rising overall.
    let segs: Vec<(f32, f32, f32, f32)> = l.items.iter().filter_map(|i| match i { Item::Line { from, to, id, .. } if *id == gliss_id => Some((from.x, from.y, to.x, to.y)), _ => None }).collect();
    assert!(segs.len() >= 12, "{}", segs.len());
    assert!(segs.last().unwrap().3 < segs[0].1, "rising");
    // "gliss." along the long one (d' to g'): turned up with it, above it.
    let words = |id: u64| l.items.iter().filter_map(|i| match i { Item::Text { text, at, angle, id: t, .. } if *t == id && text == "gliss." => Some((at.x, at.y, *angle)), _ => None }).collect::<Vec<_>>();
    let w = words(long_id);
    assert_eq!(w.len(), 1);
    assert!(w[0].2 < -0.05 && w[0].2 > -1.2, "rising: {}", w[0].2);
    let line = l.items.iter().find_map(|i| match i { Item::Line { from, to, id, .. } if *id == long_id && to.x - from.x > 1.0 => Some((from.y + to.y) / 2.0), _ => None }).unwrap();
    assert!(w[0].1 < line, "above the line");
    assert!(words(gliss_id).len() <= 1);
    preview("tremolo-strokes-wavy-gliss", &l);
}

#[test]
fn bar_numbers_every_bar_boxed_or_under_and_headers_footers_and_a_title_page() {
    use corinzia_layout::layout::{BarNumberStyle, BarNumbers};
    use corinzia_layout::{layout_pages, PageSpec};
    let bars: Vec<&str> = std::iter::repeat_n("c'1", 16).collect();
    let mut s = score(&[("treble", &[bars.join(" ").as_str()])], (4, 4), 0);
    s.title = "Suite".into();
    s.composer = "A. Composer".into();
    let four = PageSpec { bars_per_system: 4, ..PageSpec::default() };
    let numbers = |opt: &Options, spec: &PageSpec| -> Vec<(u32, f32, f32)> {
        layout_pages(&s, opt, spec)
            .iter()
            .flat_map(|p| p.items.iter())
            .filter_map(|i| match i { Item::Text { text, at, size, .. } if (*size - 11.0 / 5.0 * 0.793_700_5).abs() < 1e-4 => text.parse().ok().map(|n| (n, at.x, at.y)), _ => None })
            .collect()
    };
    let with = |show, boxed, below| Options { bar_numbers: BarNumberStyle { show, boxed, below }, ..Options::default() };
    let nums = |v: Vec<(u32, f32, f32)>| v.into_iter().map(|x| x.0).collect::<Vec<_>>();
    // Each system (the default): bars 5, 9, 13.
    assert_eq!(nums(numbers(&Options::default(), &four)), [5, 9, 13]);
    assert!(numbers(&with(BarNumbers::None, false, false), &four).is_empty());
    assert_eq!(nums(numbers(&with(BarNumbers::Every(5), false, false), &four)), [5, 10, 15]);
    assert_eq!(nums(numbers(&with(BarNumbers::All, false, false), &four)), (2..=16).collect::<Vec<_>>());
    // Under the staff: below its bottom line; boxed: four sides drawn.
    let above = numbers(&with(BarNumbers::All, false, false), &four);
    let under = numbers(&with(BarNumbers::All, false, true), &four);
    assert!(under[0].2 > above[0].2 + 5.0, "{under:?} {above:?}");
    let lines = |opt: &Options| layout_pages(&s, opt, &four).iter().flat_map(|p| p.items.iter()).filter(|i| matches!(i, Item::Line { width, id: 0, .. } if (*width - 0.12).abs() < 1e-6)).count();
    assert_eq!(lines(&with(BarNumbers::Every(5), true, false)) - lines(&with(BarNumbers::Every(5), false, false)), 12);
    // Header and footer with their fields; a title page.
    let texts = |p: &corinzia_layout::DisplayList| p.items.iter().filter_map(|i| if let Item::Text { text, .. } = i { Some(text.clone()) } else { None }).collect::<Vec<_>>();
    let one_a_page = PageSpec { bars_per_system: 4, header: "{title} · {composer} · {part}".into(), footer: "{title} — {page}/{pages}".into(), ..four.clone() };
    let mut broken = s.clone();
    broken.breaks = vec![(corinzia_score::Frac::int(8), true)];
    let pages = layout_pages(&broken, &Options::default(), &one_a_page);
    assert_eq!(pages.len(), 2);
    assert!(texts(&pages[0]).contains(&"Suite — 1/2".to_string()));
    assert!(texts(&pages[1]).contains(&"Suite · A. Composer".to_string()), "no part: its field dropped: {:?}", texts(&pages[1]));
    assert!(texts(&pages[1]).contains(&"Suite — 2/2".to_string()));
    let titled = layout_pages(&broken, &Options::default(), &PageSpec { title_page: true, ..one_a_page });
    assert_eq!(titled.len(), 3);
    assert!(titled[0].staves.is_empty() && texts(&titled[0]).contains(&"Suite".to_string()));
    assert!(!texts(&titled[1]).contains(&"Suite".to_string()) || texts(&titled[1]).iter().all(|t| t != "Suite"));
}

#[test]
fn text_and_picture_frames_and_blank_pages_between_systems() {
    use corinzia_layout::{layout_pages, PageSpec};
    use corinzia_score::score::{Frame, FrameKind};
    use corinzia_score::Frac;
    let bars: Vec<&str> = std::iter::repeat_n("c'1", 12).collect();
    let mut s = score(&[("treble", &[bars.join(" ").as_str()])], (4, 4), 0);
    // A 40 x 20 red PNG.
    let mut png = Vec::new();
    let img = image::RgbaImage::from_pixel(40, 20, image::Rgba([200, 20, 20, 255]));
    image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    s.frames = vec![
        Frame { id: 501, at: Frac::int(4), kind: FrameKind::Text { text: "Act II\nScene 1".into(), size: 2.2 } },
        Frame { id: 502, at: Frac::int(4), kind: FrameKind::Picture { data: std::sync::Arc::new(png), height_mm: 20.0 } },
        Frame { id: 503, at: Frac::int(8), kind: FrameKind::Blank },
    ];
    let spec = PageSpec { bars_per_system: 4, ..PageSpec::default() };
    let pages = layout_pages(&s, &Options::default(), &spec);
    // Bars 1-4, the frames, bars 5-8 on page 1; a blank page; bars 9-12.
    assert_eq!(pages.len(), 3, "{}", pages.len());
    let p = &pages[0];
    let lines: Vec<(&str, f32)> = p.items.iter().filter_map(|i| match i { Item::Text { text, at, id: 501, .. } => Some((text.as_str(), at.y)), _ => None }).collect();
    assert_eq!(lines.iter().map(|l| l.0).collect::<Vec<_>>(), ["Act II", "Scene 1"]);
    let pic = &p.pictures[0];
    assert_eq!((pic.width, pic.height, pic.id), (40, 20, 502));
    // Twice as wide as tall, centred, below the text and above system 2.
    let (w, h) = (pic.rect[2] - pic.rect[0], pic.rect[3] - pic.rect[1]);
    assert!((w / h - 2.0).abs() < 0.01, "{w} x {h}");
    assert!((pic.rect[0] + w / 2.0 - p.width / 2.0).abs() < 0.5);
    let tops: Vec<f32> = p.staves.iter().map(|st| st.top).collect();
    assert_eq!(tops.len(), 2);
    assert!(lines[1].1 < pic.rect[1] && pic.rect[1] > tops[0] + 4.0 && pic.rect[3] < tops[1], "{lines:?} {:?} {tops:?}", pic.rect);
    // The blank page: no staves, no ink, only its (screen) sign.
    assert!(pages[1].staves.is_empty() && pages[1].items.iter().all(|i| !matches!(i, Item::Glyph { .. } | Item::Line { .. })));
    assert!(!pages[1].signposts.is_empty());
    assert!(!pages[2].staves.is_empty());
    // In the PDF: the picture as an image.
    #[cfg(feature = "pdf")]
    {
        let pdf = corinzia_layout::pdf::to_pdf(&pages, "Frames");
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/Im0") && text.contains("/XObject") && text.contains("/Image"), "an image XObject");
    }
}

#[test]
fn music_fonts_draw_their_own_glyphs_and_fall_back_to_bravura() {
    use corinzia_layout::font::{MusicFont, FONT_FLAGS};
    let s = score(&[("treble", &["c''4-. d''8( e'') fis''4 r4 g'2 a'4. b'8"]), ("bass", &["c1 g,2 r2"])], (4, 4), 2);
    for f in MusicFont::ALL {
        let opt = Options { music_font: f, ..Options::default() };
        let l = layout_line(&s, &opt);
        let codes: Vec<u32> = l.items.iter().filter_map(|i| match i { Item::Glyph { glyph, .. } => Some(*glyph), _ => None }).collect();
        assert!(!codes.is_empty());
        let marked = codes.iter().filter(|c| *c & FONT_FLAGS == f.flag() && f.flag() != 0).count();
        if f == MusicFont::Bravura {
            assert!(codes.iter().all(|c| c & FONT_FLAGS == 0));
        } else {
            assert!(marked * 10 >= codes.len() * 9, "{f:?}: most glyphs its own ({marked} of {})", codes.len());
        }
        // Boxes come from the font drawn with: a notehead's box is that font's.
        let head = Glyph::NoteheadBlack.codepoint() | if f == MusicFont::Bravura { 0 } else { f.flag() };
        let b = corinzia_layout::font::Font::bravura().bbox_of(head);
        assert!(b.ne.0 > 0.9 && b.ne.0 < 1.6, "{f:?} {b:?}");
        preview(&format!("font-{}", f.name().to_lowercase()), &l);
    }
    // Petaluma's notehead differs from Bravura's.
    let (br, pe) = (corinzia_layout::font::Font::get(MusicFont::Bravura), corinzia_layout::font::Font::get(MusicFont::Petaluma));
    assert_ne!(br.bbox(Glyph::GClef).ne, pe.bbox(Glyph::GClef).ne);
}

#[test]
fn text_styles_set_each_kind_of_texts_size_and_face() {
    use corinzia_layout::layout::{TextStyle, TextStyles};
    use corinzia_score::score::Text;
    use corinzia_score::Frac;
    let mut s = score(&[("treble", &["c''1"])], (4, 4), 0);
    s.parts[0].texts.push(Text { id: 900, at: Frac::ZERO, text: "dolce".into(), technique: false });
    s.parts[0].texts.push(Text { id: 901, at: Frac::ZERO, text: "pizz.".into(), technique: true });
    let find = |l: &corinzia_layout::DisplayList, id: u64| l.items.iter().find_map(|i| match i { Item::Text { size, italic, bold, id: t, .. } if *t == id => Some((*size, *italic, *bold)), _ => None }).unwrap();
    let plain = layout_line(&s, &Options::default());
    let (size, italic, bold) = find(&plain, 900);
    assert!(italic && !bold, "expression: italic by default");
    assert!(!find(&plain, 901).1, "technique: upright");
    let text = TextStyles { expression: TextStyle { scale: 1.5, italic: false, bold: true }, ..TextStyles::default() };
    let styled = layout_line(&s, &Options { text, ..Options::default() });
    let (size2, italic2, bold2) = find(&styled, 900);
    assert!((size2 - size * 1.5).abs() < 1e-4 && !italic2 && bold2);
}

#[test]
fn fret_diagrams_figured_bass_roman_numerals_and_harp_pedals() {
    use corinzia_score::score::{ChordSymbol, SymbolKind};
    use corinzia_score::Frac;
    let mut s = score(&[("treble", &["e'2 g'2 c''1"]), ("bass", &["c2 b,2 c1"])], (4, 4), 0);
    s.parts[0].chords = vec![
        ChordSymbol { at: Frac::ZERO, text: "C".into(), id: 9001, kind: SymbolKind::Fret },
        ChordSymbol { at: Frac::new(1, 2), text: "G7".into(), id: 9002, kind: SymbolKind::Fret },
    ];
    s.parts[1].chords = vec![
        ChordSymbol { at: Frac::ZERO, text: "I".into(), id: 9003, kind: SymbolKind::Roman },
        ChordSymbol { at: Frac::new(1, 2), text: "V6/5".into(), id: 9004, kind: SymbolKind::Roman },
        ChordSymbol { at: Frac::new(1, 2), text: "6 5".into(), id: 9005, kind: SymbolKind::Figures },
        ChordSymbol { at: Frac::int(1), text: "D C B | E F G A".into(), id: 9006, kind: SymbolKind::Harp },
    ];
    let l = layout_line(&s, &Options::default());
    let of = |id: u64| l.items.iter().filter(|i| i.id() == id).cloned().collect::<Vec<_>>();
    // A diagram: six strings, five fret lines, dots, the name above it all.
    let c = of(9001);
    let lines = c.iter().filter(|i| matches!(i, Item::Line { .. })).count();
    assert_eq!(lines, 11);
    let dots = c.iter().filter(|i| matches!(i, Item::Glyph { glyph, .. } if *glyph == Glyph::FretDot.codepoint())).count();
    assert_eq!(dots, 3, "C: three fingers");
    let name_y = c.iter().find_map(|i| match i { Item::Text { text, at, .. } if text == "C" => Some(at.y), _ => None }).unwrap();
    let grid_top = c.iter().filter_map(|i| match i { Item::Line { from, .. } => Some(from.y), _ => None }).fold(f32::MAX, f32::min);
    assert!(name_y < grid_top && grid_top < l.staves[0].top, "name over the diagram over the staff");
    // Under the bass staff: the figures (6 over 5), then the numerals.
    let bass_bottom = l.staves[1].top + 4.0;
    let figs: Vec<(String, f32)> = of(9005).iter().filter_map(|i| match i { Item::Text { text, at, .. } => Some((text.clone(), at.y)), _ => None }).collect();
    assert_eq!(figs.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), ["6", "5"]);
    assert!(figs[0].1 > bass_bottom && figs[1].1 > figs[0].1);
    let v: Vec<(String, f32)> = of(9004).iter().filter_map(|i| match i { Item::Text { text, at, .. } => Some((text.clone(), at.y)), _ => None }).collect();
    assert_eq!(v[0].0, "V");
    assert!(v[0].1 > figs[1].1, "numerals under the figures");
    assert_eq!(v.len(), 3, "V and its 6/5 stacked");
    // The harp: seven pedals and the divider.
    assert_eq!(of(9006).iter().filter(|i| matches!(i, Item::Glyph { .. })).count(), 8);
    preview("symbols", &l);
}

#[test]
fn small_staves_shrink_about_their_columns_and_an_ossia_shows_only_its_bars() {
    let full = score(&[("treble", &["c''4 d'' e'' f'' g''1"]), ("treble", &["c'4 d' e' f' g'1"])], (4, 4), 0);
    let mut small = full.clone();
    small.parts[1].scale = 0.75;
    let (a, b) = (layout_line(&full, &Options::default()), layout_line(&small, &Options::default()));
    // The small staff: lines 0.75 apart; the other unchanged.
    assert_eq!(b.staves[0].space, 1.0);
    assert!((b.staves[1].space - 0.75).abs() < 1e-6);
    let lines: Vec<f32> = b.staves[1].line_ys().collect();
    assert!((lines[4] - lines[0] - 3.0).abs() < 1e-4);
    // Its heads: smaller, at the same columns as the full staff above.
    let heads = |l: &corinzia_layout::DisplayList, lo: f32, hi: f32| -> Vec<(f32, f32)> {
        l.items.iter().filter_map(|i| match i { Item::Glyph { glyph, at, scale, .. } if *glyph == Glyph::NoteheadBlack.codepoint() && at.y > lo && at.y < hi => Some((at.x, *scale)), _ => None }).collect()
    };
    let mid = (b.staves[0].top + 4.0 + b.staves[1].top) / 2.0;
    let top_heads = heads(&b, -100.0, mid);
    let small_heads = heads(&b, mid, 100.0);
    assert_eq!(small_heads.len(), 4);
    assert!(small_heads.iter().all(|h| (h.1 - 0.75).abs() < 1e-6));
    for (t, s) in top_heads.iter().zip(&small_heads) {
        assert!((t.0 - s.0).abs() < 0.01, "same columns: {t:?} {s:?}");
    }
    // The full-size staff is as before.
    assert_eq!(heads(&a, -100.0, (a.staves[0].top + 4.0 + a.staves[1].top) / 2.0), top_heads);
    // An ossia over bar 2 only: its staff lines just there, nothing in bar 1.
    let mut o = score(&[("treble", &["r1 a''2 b''2"]), ("treble", &["c''4 d'' e'' f'' g''1"])], (4, 4), 0);
    o.parts[0].ossia = true;
    o.parts[0].scale = 0.75;
    let l = layout_line(&o, &Options::default());
    let ossia: Vec<&corinzia_layout::display::StaffGeom> = l.staves.iter().filter(|s| s.part == 0).collect();
    assert_eq!(ossia.len(), 1);
    let main = l.staves.iter().find(|s| s.part == 1).unwrap();
    assert!(ossia[0].left > main.left + 5.0 && (ossia[0].right - main.right).abs() < 0.5, "{:?} vs {:?}", (ossia[0].left, ossia[0].right), (main.left, main.right));
    let in_ossia_band = |y: f32| y < (ossia[0].top + 3.0 + main.top) / 2.0;
    assert!(!l.items.iter().any(|i| matches!(i, Item::Glyph { glyph, at, .. } if *glyph == Glyph::RestWhole.codepoint() && in_ossia_band(at.y))), "no rest in bar 1");
    preview("small-staff", &b);
    preview("ossia", &l);
}

#[test]
fn ledger_lines_are_centred_on_every_fonts_heads() {
    use corinzia_layout::font::{Font, MusicFont};
    let s = score(&[("treble", &["<a'' c'''>1 c'4 a''4 c'''2"])], (4, 4), 0);
    for f in MusicFont::ALL {
        let l = layout_line(&s, &Options { music_font: f, ..Options::default() });
        let font = Font::get(f);
        let top = l.staves[0].top;
        let heads: Vec<[f32; 4]> = l.items.iter().filter(|i| matches!(i, Item::Glyph { at, .. } if at.y < top - 0.2 || at.y > top + 4.2)).filter(|i| matches!(i, Item::Glyph { id, .. } if *id != 0)).map(|i| i.bounds(font)).collect();
        let ledgers: Vec<(f32, f32, f32)> = l.items.iter().filter_map(|i| match i { Item::Line { from, to, .. } if (from.y - to.y).abs() < 1e-4 && (to.x - from.x) < 4.0 && (from.y < top - 0.1 || from.y > top + 4.1) => Some((from.x, to.x, from.y)), _ => None }).collect();
        assert!(!ledgers.is_empty(), "{f:?}");
        let mut checked = 0;
        for (x0, x1, y) in &ledgers {
            // The head on (or next to) it: centred under the line, inside it.
            let h = heads.iter().filter(|h| h[0] < *x1 && h[2] > *x0 && (y - (h[1] + h[3]) / 2.0).abs() < 1.1).min_by(|a, b| (y - (a[1] + a[3]) / 2.0).abs().total_cmp(&(y - (b[1] + b[3]) / 2.0).abs()));
            let Some(h) = h else { continue };
            let (lc, hc) = ((x0 + x1) / 2.0, (h[0] + h[2]) / 2.0);
            assert!((lc - hc).abs() < 0.08, "{f:?}: line {x0}..{x1} centre {lc}, head {}..{} centre {hc}", h[0], h[2]);
            assert!(*x0 < h[0] && *x1 > h[2], "{f:?}: the line reaches past the head");
            checked += 1;
        }
        assert!(checked >= 3, "{f:?}: {checked} ledger lines checked");
    }
}

#[test]
fn fermatas_and_other_marks_centre_on_every_fonts_heads() {
    use corinzia_layout::font::{Font, MusicFont};
    use corinzia_score::score::art;
    let mut s = score(&[("treble", &["<fis'' a'' c'''>1 c''2 c''4 c''4"])], (4, 4), 0);
    for e in s.parts[0].voices[0].events.iter_mut() {
        e.art |= art::FERMATA;
    }
    for f in MusicFont::ALL {
        let l = layout_line(&s, &Options { music_font: f, ..Options::default() });
        let font = Font::get(f);
        let heads: Vec<(u64, [f32; 4])> = l.items.iter().filter_map(|i| match i { Item::Glyph { glyph, id, .. } if [Glyph::NoteheadWhole, Glyph::NoteheadHalf, Glyph::NoteheadBlack].iter().any(|g| g.codepoint() == glyph & !corinzia_layout::font::FONT_FLAGS) => Some((*id, i.bounds(font))), _ => None }).collect();
        let fermatas: Vec<[f32; 4]> = l.items.iter().filter(|i| matches!(i, Item::Glyph { glyph, .. } if [Glyph::FermataAbove, Glyph::FermataBelow].iter().any(|g| g.codepoint() == glyph & !corinzia_layout::font::FONT_FLAGS))).map(|i| i.bounds(font)).collect();
        assert_eq!(fermatas.len(), 4, "{f:?}");
        for r in &fermatas {
            let c = (r[0] + r[2]) / 2.0;
            // The nearest head in x: the fermata is over its middle.
            let h = heads.iter().map(|h| h.1).min_by(|a, b| (c - (a[0] + a[2]) / 2.0).abs().total_cmp(&(c - (b[0] + b[2]) / 2.0).abs())).unwrap();
            assert!((c - (h[0] + h[2]) / 2.0).abs() < 0.08, "{f:?}: fermata centre {c}, head {}..{}", h[0], h[2]);
        }
    }
}

/// A syllable: its text, left and right.
type Syllable = (String, f32, f32);

/// The syllables of one verse in a line of a page, left to right.
fn verse_lines(p: &corinzia_layout::DisplayList) -> Vec<Vec<Syllable>> {
    let mut rows: Vec<(f32, Vec<Syllable>)> = Vec::new();
    for i in &p.items {
        if let Item::Text { text, at, size, anchor: 1, .. } = i {
            if (*size - 11.0 / 5.0 * 1.122_462_1).abs() > 1e-3 || text == "-" {
                continue;
            }
            let w = corinzia_layout::display::text_width(text, *size, false);
            let row = match rows.iter_mut().find(|r| (r.0 - at.y).abs() < 1e-3) {
                Some(r) => &mut r.1,
                None => {
                    rows.push((at.y, Vec::new()));
                    &mut rows.last_mut().unwrap().1
                }
            };
            row.push((text.clone(), at.x - w / 2.0, at.x + w / 2.0));
        }
    }
    rows.into_iter()
        .map(|(_, mut r)| {
            r.sort_by(|a, b| a.1.total_cmp(&b.1));
            r
        })
        .collect()
}

#[test]
fn lyrics_keep_apart_in_full_systems() {
    use corinzia_layout::{layout_pages, PageSpec};
    // A song with wordy syllables on short notes, many bars: the breaker
    // fills each system, and justifying must not squeeze words together.
    let bar = "b'2\\ly=leaves a'4\\ly=hang | g'4\\ly=trem- a'4\\ly=bling, b'4\\ly=The | d''2\\ly=wind c''4\\ly=is | b'4\\ly=pass- a'4\\ly=ing g'4\\ly=through.";
    let song = std::iter::repeat_n(bar, 6).collect::<Vec<_>>().join(" | ");
    let s = score(&[("treble", &[song.as_str()])], (3, 4), 1);
    let pages = layout_pages(&s, &Options::default(), &PageSpec::default());
    let mut checked = 0;
    for (k, p) in pages.iter().enumerate() {
        preview(&format!("lyrics_full_systems{}", k + 1), p);
        for row in verse_lines(p) {
            for w in row.windows(2) {
                let ((a, _, ar), (b, bl, _)) = (&w[0], &w[1]);
                // LyricSpace minimum-distance 0.45 between words,
                // LyricHyphen minimum-distance 0.1 inside one.
                let least = if ["trem", "pass"].contains(&a.as_str()) { 0.1 } else { 0.45 };
                assert!(bl - ar >= least - 1e-3, "\"{a}\" and \"{b}\" too close: {:.2}", bl - ar);
                checked += 1;
            }
        }
    }
    assert!(checked > 50, "{checked} gaps");
}

#[test]
fn voices_on_one_note_merge_or_move_apart_as_lilypond_does() {
    let heads = |l: &corinzia_layout::DisplayList, g: Glyph| {
        let mut v = glyphs(l, g);
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    };
    // A whole note against a quarter on the same E: whole notes never
    // merge; they touch, so the down-stem quarter goes right of the whole.
    let s = score(&[("treble", &["e'1", "e'4 g' b' d''"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("collision_whole_quarter", &l);
    let (whole, quarter) = (heads(&l, Glyph::NoteheadWhole), heads(&l, Glyph::NoteheadBlack));
    let w = corinzia_layout::font::Font::bravura().bbox(Glyph::NoteheadWhole).width();
    assert!((quarter[0].0 - whole[0].0 - w).abs() < 0.05, "the quarter just right of the whole: {:?} {:?}", whole[0], quarter[0]);
    // The same quarter in both voices: one head, shared.
    let s = score(&[("treble", &["e'4 r2.", "e'4 r2."])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let q = heads(&l, Glyph::NoteheadBlack);
    assert!(q.len() == 2 && (q[0].0 - q[1].0).abs() < 1e-3 && (q[0].1 - q[1].1).abs() < 1e-3, "merged: {q:?}");
    // A second between the voices (F above, stem up; E below, stem down):
    // the heads just touch, so the down-stem E goes one head right and the
    // two stems share a line.
    let s = score(&[("treble", &["f'4 r2.", "e'4 r2."])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let q = heads(&l, Glyph::NoteheadBlack);
    let (e, f) = if q[0].1 > q[1].1 { (q[0], q[1]) } else { (q[1], q[0]) };
    let wq = corinzia_layout::font::Font::bravura().bbox(Glyph::NoteheadBlack).width();
    assert!((e.0 - f.0 - wq).abs() < 0.05, "E a head right of F: {e:?} {f:?}");
    preview("collision_second", &l);
    // A half note against a quarter on one note: not merged (they would
    // read as one), moved apart.
    let s = score(&[("treble", &["g'2 r2", "g'4 r4 r2"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let (h, q) = (heads(&l, Glyph::NoteheadHalf), heads(&l, Glyph::NoteheadBlack));
    assert!((h[0].0 - q[0].0).abs() > 0.5, "apart: {h:?} {q:?}");
}

#[test]
fn barlines_do_not_cut_through_lyrics() {
    // Two bracketed voices with words, then two bracketed strings: the
    // barlines join each group's staves (LilyPond's StaffGroup span bars),
    // through the singers' words, which the spacing keeps clear of them.
    let mut s = score(&[("treble", &["c''4\\ly=All d''\\ly=the e''\\ly=earth f''\\ly=sing"]), ("bass", &["c4\\ly=All d\\ly=the e\\ly=earth f\\ly=sing"]), ("treble", &["c''1"]), ("bass", &["c1"])], (4, 4), 0);
    for (k, p) in s.parts.iter_mut().enumerate() {
        p.group = if k < 2 { 1 } else { 2 };
    }
    let l = layout_line(&s, &Options::default());
    preview("barlines_lyrics", &l);
    let tops: Vec<f32> = l.staves.iter().map(|st| st.top).collect();
    // The barline at the end of bar 1, by staff: its bottom.
    // (Not the system's opening line, which spans every staff.)
    let left = l.staves[0].left + 1.0;
    let bars: Vec<(f32, f32)> = l.items.iter().filter_map(|i| match i {
        Item::Line { from, to, .. } if (from.x - to.x).abs() < 1e-4 && from.x > left && (to.y - from.y).abs() > 3.9 => Some((from.y.min(to.y), from.y.max(to.y))),
        _ => None,
    }).collect();
    let reaches = |staff: usize| bars.iter().any(|b| (b.0 - tops[staff]).abs() < 0.1 && b.1 > tops[staff + 1] - 0.1);
    assert!(reaches(0), "the singers' barline runs through their words");
    assert!(reaches(2), "the strings' barline joins their staves");
    let xs: Vec<f32> = l.items.iter().filter_map(|i| match i {
        Item::Line { from, to, .. } if (from.x - to.x).abs() < 1e-4 && from.x > left && (from.y.min(to.y) - tops[0]).abs() < 0.1 && from.y.max(to.y) > tops[1] - 0.1 => Some(from.x),
        _ => None,
    }).collect();
    let font = corinzia_layout::font::Font::bravura();
    for i in &l.items {
        if let Item::Text { .. } = i {
            let b = i.bounds(font);
            if b[1] > tops[0] + 4.0 && b[3] < tops[1] {
                assert!(xs.iter().all(|&x| x < b[0] - 0.05 || x > b[2] + 0.05), "a word clear of the barline: {b:?} {xs:?}");
            }
        }
    }
}

#[test]
fn a_whole_note_in_voice_two_sits_right_of_voice_ones_quarter_as_in_lilypond() {
    // LilyPond 2.26, << { \voiceOne e4 g a b } \new Voice { \voiceTwo e1 } >>:
    // the whole E starts one quarter head right of the quarter E (they
    // touch), the quarter's stem between them.
    let s = score(&[("treble", &["e'4 g' a' b'", "e'1"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("collision_lilypond_example", &l);
    let whole = glyphs(&l, Glyph::NoteheadWhole);
    let mut quarters = glyphs(&l, Glyph::NoteheadBlack);
    quarters.sort_by(|a, b| a.0.total_cmp(&b.0));
    let wq = corinzia_layout::font::Font::bravura().bbox(Glyph::NoteheadBlack).width();
    assert!((whole[0].0 - quarters[0].0 - wq).abs() < 0.05, "{whole:?} {quarters:?}");
    // The G after the whole note clears it.
    let ww = corinzia_layout::font::Font::bravura().bbox(Glyph::NoteheadWhole).width();
    assert!(quarters[1].0 > whole[0].0 + ww, "{quarters:?}");
}

/// Longer than a whole note: a breve (a double whole note, its head with
/// side bars; its rest a block from the middle line to the fourth) and a
/// longa (a square breve with a stem; its rest from the second line to
/// the fourth), each filling a bar of 4/2 and 8/2, the next bar's rest
/// (a whole bar's) of the same length, as LilyPond writes it.
#[test]
fn breves_and_longas_with_their_heads_stems_and_rests() {
    let s = score(&[("treble", &["b'\\breve r\\breve"])], (4, 2), 0);
    let l = layout_line(&s, &Options::default());
    let head = glyphs(&l, Glyph::NoteheadDoubleWhole);
    assert_eq!(head.len(), 1, "a breve's head");
    assert_eq!(head[0].1, 2.0, "on the middle line");
    assert!(glyphs(&l, Glyph::NoteheadWhole).is_empty());
    let rest = glyphs(&l, Glyph::RestDoubleWhole);
    assert_eq!(rest.len(), 1, "a breve rest");
    assert_eq!(rest[0].1, 2.0, "standing on the middle line");
    // No stem on a breve.
    let stems = |l: &corinzia_layout::DisplayList| l.items.iter().filter(|i| matches!(i, Item::Line { from, to, .. } if from.x == to.x && (from.y - to.y).abs() > 2.5)).count();
    let barlines = stems(&layout_line(&score(&[("treble", &["r\\breve r\\breve"])], (4, 2), 0), &Options::default()));
    assert_eq!(stems(&l), barlines, "a breve has no stem");
    preview("breve", &l);
    let s = score(&[("treble", &["b'\\longa r\\longa"])], (8, 2), 0);
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::NoteheadDoubleWholeSquare).len(), 1, "a longa's head");
    assert_eq!(glyphs(&l, Glyph::RestLonga).len(), 1, "a longa rest");
    assert_eq!(glyphs(&l, Glyph::RestLonga)[0].1, 2.0);
    let barlines = stems(&layout_line(&score(&[("treble", &["r\\longa r\\longa"])], (8, 2), 0), &Options::default()));
    assert_eq!(stems(&l), barlines + 1, "a longa has a stem");
    // On its head's right edge (down here, from the middle line).
    let head = glyphs(&l, Glyph::NoteheadDoubleWholeSquare)[0];
    let right = head.0 + corinzia_layout::font::Font::bravura().bbox(Glyph::NoteheadDoubleWholeSquare).width();
    let stem = l.items.iter().find_map(|i| match i {
        Item::Line { from, to, .. } if from.x == to.x && (from.y - to.y).abs() > 2.5 && (from.x - right).abs() < 0.3 => Some((from.y, to.y)),
        _ => None,
    });
    let (y0, y1) = stem.expect("a stem at the head's right edge");
    assert!(y0.min(y1) <= 2.01 && y0.max(y1) > 4.0, "down from the middle line: {y0}..{y1}");
    preview("longa", &l);
}

/// The breve's and longa's glyphs are Bravura's: each code point's outline
/// has the size the font's metadata gives its SMuFL name (a wrong code
/// point would draw another symbol).
#[test]
fn the_long_values_glyphs_are_the_right_code_points() {
    let face = ttf_parser::Face::parse(corinzia_layout::font::FONT_DATA, 0).unwrap();
    let font = corinzia_layout::font::Font::bravura();
    let u = face.units_per_em() as f32 / 4.0;
    for g in [Glyph::NoteheadDoubleWhole, Glyph::NoteheadDoubleWholeSquare, Glyph::RestDoubleWhole, Glyph::RestLonga] {
        let id = face.glyph_index(char::from_u32(g.codepoint()).unwrap()).expect("in Bravura");
        let r = face.glyph_bounding_box(id).unwrap();
        let (w, h) = ((r.x_max - r.x_min) as f32 / u, (r.y_max - r.y_min) as f32 / u);
        let b = font.bbox(g);
        assert!((w - b.width()).abs() < 0.05 && (h - (b.ne.1 - b.sw.1)).abs() < 0.05, "{g:?}: outline {w}×{h}, metadata {}×{}", b.width(), b.ne.1 - b.sw.1);
    }
}

#[test]
fn ledger_lines_of_close_notes_stay_apart() {
    // Sixteenths high over the staff, close together: each note's ledger
    // lines are its own, with room between them and the next note's.
    let s = score(&[("treble", &["r8 <a'' c'''>16 <g'' b''> <a'' c'''> <g'' b''> <a'' c'''> <g'' b''> <a'' c'''> <g'' b''> <a'' c'''> <g'' b''> <a'' c'''> <g'' b''> r8"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    preview("ledgers_close", &l);
    let top = l.staves[0].top;
    // The first ledger line above the staff: one space over the top line.
    let mut ledgers: Vec<(f32, f32)> = l
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Line { from, to, .. } if (from.y - to.y).abs() < 1e-4 && (from.y - (top - 1.0)).abs() < 1e-3 => Some((from.x.min(to.x), from.x.max(to.x))),
            _ => None,
        })
        .collect();
    ledgers.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(ledgers.len(), 12, "one per note: {ledgers:?}");
    for w in ledgers.windows(2) {
        assert!(w[1].0 - w[0].1 >= 0.25, "neighbours' ledger lines touch: {w:?}");
    }
}

/// High notes slurred over a staff never meet the dynamics and hairpins
/// under the staff above: the slur belongs to its own staff, and the
/// staves move apart until each has the room it needs.
#[test]
fn a_high_slur_keeps_clear_of_the_dynamics_above() {
    let s = score(
        &[
            ("bass", &["d4\\ff r d r | r2 r4 a, | r1 | d4 r r2 | r1 | a,1\\cr | a,1\\fff | d1"]),
            ("treble", &["d'''2\\ff( cis''' | b''2 d''') | e'''2( cis''') | d'''4( a'' fis'' a'') | fis'''2( e''' | d''' e''') | fis'''2\\fff e''' | d'''1"]),
        ],
        (4, 4),
        0,
    );
    let l = layout_line(&s, &Options::default());
    preview("slur-under-dynamics", &l);
    let font = corinzia_layout::font::Font::bravura();
    let slur_ids: Vec<u64> = s.slurs.iter().map(|x| x.id).collect();
    let slurs: Vec<[f32; 4]> = l.items.iter().filter(|i| matches!(i, Item::Crescent { id, .. } if slur_ids.contains(id))).map(|i| i.bounds(font)).collect();
    assert!(slurs.len() >= 3, "the slurs drawn: {}", slurs.len());
    // Everything of the upper staff drawn below its lines: the dynamics and the hairpin.
    let top0 = l.staves.iter().find(|st| st.part == 0).unwrap().top;
    let under: Vec<[f32; 4]> = l.items.iter().map(|i| i.bounds(font)).filter(|r| r[1] > top0 + 4.5 && r[3] < top0 + 9.0 && !slurs.contains(r)).collect();
    assert!(!under.is_empty(), "the dynamics under the bass staff");
    for a in &under {
        for b in &slurs {
            let overlap = a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
            assert!(!overlap, "{a:?} meets the slur {b:?}");
        }
    }
}

#[test]
fn a_hidden_time_signature_hides_its_restatements() {
    use corinzia_score::score::Meter;
    use corinzia_score::Frac;
    let music = std::iter::repeat_n("c''4 d'' e'' f''", 6).collect::<Vec<_>>().join(" | ");
    let mut s = score(&[("treble", &[music.as_str()])], (4, 4), 0);
    let m = |at: i64, num: i64, hidden: bool| Meter { at: Frac::int(at), num, den: 4, pickup: false, beams: [0; 8], hidden, common: false };
    // A 4/4 hidden at the start, restated (unhidden) in bars 3 and 4.
    s.meter = vec![m(0, 4, true), m(2, 4, false), m(3, 4, false)];
    let l = layout_line(&s, &Options::default());
    assert!(glyphs(&l, Glyph::TimeSigDigit(4)).is_empty(), "the restatements stay hidden with it");
    // A real change after it is written, and the 4/4 coming back after that.
    let music = "c''4 d'' e'' f'' | c''4 d'' e'' f'' | c''4 d'' e'' f'' | c''4 d'' e'' f'' | c''4 d'' e'' | c''4 d'' e'' f''";
    let mut s = score(&[("treble", &[music])], (4, 4), 0);
    s.meter = vec![m(0, 4, true), m(2, 4, false), m(3, 4, false), m(4, 3, false), m(19, 4, false)];
    s.meter[4].at = Frac::new(19, 4);
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::TimeSigDigit(3)).len(), 1);
    assert_eq!(glyphs(&l, Glyph::TimeSigDigit(4)).len(), 3, "the 3/4's 4, then the 4/4 after it");
}

#[test]
fn a_half_note_in_four_four_gets_its_rest() {
    // The editor stores no rests: a gap in a voice is silence.
    let mut s = score(&[("treble", &["c''2 r2 | d''1"])], (4, 4), 0);
    for p in s.parts.iter_mut() {
        for v in p.voices.iter_mut() {
            v.events.retain(|e| !e.pitches.is_empty());
        }
    }
    let l = layout_line(&s, &Options::default());
    assert_eq!(glyphs(&l, Glyph::RestHalf).len(), 1, "the bar's second half is a half rest");
}

#[test]
fn a_slur_keeps_a_turn_inside() {
    // `avoid-slur` inside: the slur goes over the turn, which stays by its note.
    let s = score(&[("treble", &["e''4( f''\\turn g'' a'')"])], (4, 4), 0);
    let l = layout_line(&s, &Options::default());
    let turn = glyphs(&l, Glyph::Turn);
    assert_eq!(turn.len(), 1);
    let t = l.items.iter().find(|i| matches!(i, Item::Glyph { glyph, .. } if *glyph == Glyph::Turn.codepoint())).unwrap();
    let tb = t.bounds(corinzia_layout::font::Font::bravura());
    let slur = l
        .items
        .iter()
        .find_map(|i| match i {
            Item::Crescent { from, c1, c2, to, .. } if from.x < tb[0] && to.x > tb[2] => Some((*from, *c1, *c2, *to)),
            _ => None,
        })
        .expect("a slur over the turn");
    // The slur's curve over the turn's middle, y down.
    let xm = (tb[0] + tb[2]) / 2.0;
    let (a, b, c, d) = slur;
    let mut best = (f32::INFINITY, 0.0);
    for k in 0..=200 {
        let t = k as f32 / 200.0;
        let u = 1.0 - t;
        let x = u * u * u * a.x + 3.0 * u * u * t * b.x + 3.0 * u * t * t * c.x + t * t * t * d.x;
        let y = u * u * u * a.y + 3.0 * u * u * t * b.y + 3.0 * u * t * t * c.y + t * t * t * d.y;
        if (x - xm).abs() < best.0 {
            best = ((x - xm).abs(), y);
        }
    }
    assert!(best.1 < tb[1], "slur at {} not above the turn's top {}", best.1, tb[1]);
    preview("turn-in-slur", &l);
}

#[test]
fn panorama_headers_follow_key_and_clef_changes() {
    // Bar 3 changes key: a header for bar 1 and one from bar 3's barline,
    // with the new key's sharps and the clef and time restated.
    let mut s = score(&[("treble", &["c'1 d'1 e'1 f'1"]), ("bass", &["c1 d1 e1 f1"])], (4, 4), 0);
    s.keys.push(corinzia_score::score::Key { at: corinzia_score::Frac::int(2), fifths: 2, minor: false });
    let l = layout_line(&s, &Options::default());
    assert_eq!(l.headers.len(), 2, "{:?}", l.headers.iter().map(|h| h.x).collect::<Vec<_>>());
    let count = |h: &corinzia_layout::display::Header, g: Glyph| h.items.iter().filter(|i| matches!(i, Item::Glyph { glyph, .. } if *glyph & !corinzia_layout::font::FONT_FLAGS == g.codepoint())).count();
    let (a, b) = (&l.headers[0], &l.headers[1]);
    assert!(b.x > a.x && a.width > 0.0);
    assert_eq!(count(a, Glyph::Sharp), 0);
    assert_eq!(count(b, Glyph::Sharp), 4); // two on each staff
    assert_eq!(count(b, Glyph::GClef) + count(b, Glyph::FClef), 2);
    assert_eq!(count(b, Glyph::TimeSigDigit(4)), 4);
    // Every mark inside the band.
    for h in &l.headers {
        assert!(h.items.iter().all(|i| match i { Item::Glyph { at, .. } => at.x >= 0.0 && at.x < h.width, _ => true }));
    }
    // Pages have none.
    assert!(corinzia_layout::layout_pages(&s, &Options::default(), &Default::default()).iter().all(|p| p.headers.is_empty()));
}
