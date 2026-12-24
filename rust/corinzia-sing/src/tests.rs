use super::*;

fn note(on: f64, len: f64, key: f64, lyric: Option<(&str, bool)>) -> Note {
    Note { on, off: on + len, key, velocity: 0.6, lyric: lyric.map(|(t, h)| Word { text: t.into(), hyphen: h, lang: Default::default() }) }
}

#[test]
fn words_are_read_whole_and_split_as_the_notes_are() {
    // "A-maz-ing grace", the "-ing" held over two notes.
    let notes = [note(0.0, 0.5, 62.0, Some(("A", true))), note(0.5, 1.0, 67.0, Some(("maz", true))), note(1.5, 0.5, 71.0, Some(("ing", false))), note(2.0, 0.5, 67.0, None), note(2.5, 1.0, 71.0, Some(("grace", false)))];
    let s = syllables(&notes);
    assert_eq!(s.len(), 5);
    assert!(s[1].onset.iter().any(|x| x.ipa.as_str() == "m"), "{:?}", s[1]);
    assert_eq!(s[3].melisma, Some(true), "a note without a syllable holds the one before");
    assert_eq!(s[3].nucleus, s[2].nucleus);
    assert!(s[4].onset.len() == 2 && s[4].coda.iter().any(|x| x.ipa.as_str() == "s"), "{:?}", s[4]);
}

#[test]
fn a_word_split_differently_still_gives_each_note_one_syllable() {
    // The score splits "fire" in two; the dictionary has one syllable.
    let notes = [note(0.0, 0.5, 60.0, Some(("fi", true))), note(0.5, 0.5, 62.0, Some(("re", false)))];
    let s = syllables(&notes);
    assert_eq!(s.len(), 2);
    assert!(s.iter().all(|x| x.melisma.is_none()));
}

#[test]
fn lines_breathe_at_rests() {
    let notes = [note(0.0, 0.5, 60.0, None), note(0.5, 0.5, 62.0, None), note(1.5, 0.5, 64.0, None)];
    assert_eq!(phrases(&notes), vec![0..2, 2..3]);
}

/// The strongest period (autocorrelation) of the middle of a sound, in Hz.
fn pitch(x: &[f32], sr: f64) -> f64 {
    let mid = &x[x.len() / 3..x.len() / 3 + 4096];
    let (lo, hi) = ((sr / 1000.0) as usize, (sr / 70.0) as usize);
    let best = (lo..hi).max_by(|&a, &b| {
        let c = |l: usize| mid[..mid.len() - l].iter().zip(&mid[l..]).map(|(p, q)| p * q).sum::<f32>();
        c(a).total_cmp(&c(b))
    });
    sr / best.unwrap_or(1) as f64
}

#[test]
fn a_phrase_is_sung_at_its_pitch_by_each_body() {
    let sr = 48_000.0;
    for (body, key) in [(Body::Male, 52.0), (Body::Female, 64.0), (Body::Child, 69.0)] {
        let notes = [note(0.0, 1.2, key, Some(("la", false)))];
        let sung = sing_line(&notes, body, 1, sr);
        assert_eq!(sung.len(), 1);
        let s = &sung[0];
        assert!((s.start + LEAD).abs() < 1e-9, "starts LEAD before its beat");
        let peak = s.samples.iter().fold(0f32, |a, v| a.max(v.abs()));
        assert!(peak > 0.05, "{body:?}: sounds ({peak})");
        let want = 440.0 * 2f64.powf((key - 69.0) / 12.0);
        let got = pitch(&s.samples[(LEAD * sr) as usize..], sr);
        let cents = 1200.0 * (got / want).log2();
        assert!(cents.abs() < 60.0, "{body:?}: {got:.1} Hz for {want:.1}");
        // Rendered once: the same phrase again is the same sound.
        let again = sing_line(&notes, body, 1, sr);
        assert!(Arc::ptr_eq(&s.samples, &again[0].samples));
    }
}

#[test]
fn a_section_is_more_than_one_singer() {
    let notes = [note(0.0, 0.6, 60.0, Some(("oh", false)))];
    let two = sing_line(&notes, Body::Female, 2, 48_000.0);
    assert_eq!(two.len(), 2);
    assert!(!Arc::ptr_eq(&two[0].samples, &two[1].samples) && two[0].start != two[1].start);
}

/// Lyrics are read by the language their staff sings in: "jo" is [dʒoʊ]
/// in English, [jo] in Finnish, [ʒo] in Turkish; "hy" a Finnish [y].
#[test]
fn lyrics_are_read_in_their_language() {
    let read_as = |w: &str, h: bool, lang: LyricLanguage| {
        let n = [Note { on: 0.0, off: 0.5, key: 60.0, velocity: 0.6, lyric: Some(Word { text: w.into(), hyphen: h, lang }) }];
        let s = syllables(&n).remove(0);
        (s.onset.iter().map(|x| x.ipa.to_string()).collect::<Vec<_>>().concat(), s.nucleus.ipa.to_string())
    };
    assert_eq!(read_as("jo", false, LyricLanguage::English), ("dʒ".into(), "oʊ".into()));
    assert_eq!(read_as("jo", false, LyricLanguage::Finnish), ("j".into(), "o".into()));
    assert_eq!(read_as("jo", false, LyricLanguage::Turkish), ("ʒ".into(), "o".into()));
    assert_eq!(read_as("hy", true, LyricLanguage::Finnish).1, "y");
    // Spanish: "j" is [x].
    assert_eq!(read_as("jo", false, LyricLanguage::Spanish), ("x".into(), "o".into()));
    assert_ne!(read_as("vää", false, LyricLanguage::Finnish).1, read_as("vää", false, LyricLanguage::English).1);
}
