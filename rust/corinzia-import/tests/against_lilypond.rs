//! Real scores against LilyPond: the MusicXML test file and the demo
//! pieces, imported, engraved by us and by LilyPond, and compared object by
//! object (see corinzia-layout/tests/common). The reports go to
//! target/tmp/engraving/<name>-vs-lilypond.txt; how each stands is held
//! to tests/data/lilypond/<name>.txt. Skipped without LilyPond.

#[path = "../../corinzia-layout/tests/common/mod.rs"]
mod common;

use corinzia_import::musicxml_str;
use corinzia_layout::PageSpec;

fn check(name: &str, xml: &str) {
    let p = musicxml_str(xml).expect("imports");
    for (k, m) in p.movements.iter().enumerate() {
        let s = corinzia_model::notation::score(&p, m);
        let name = if p.movements.len() > 1 { format!("{name}-{}", k + 1) } else { name.to_string() };
        let Some(c) = common::compare(&name, &s, &PageSpec::default()) else {
            eprintln!("lilypond not found: skipped");
            return;
        };
        eprintln!("{}", c.summary(&name));
        assert!(c.complaints.is_empty(), "LilyPond could not read the export of {name}:\n{}", c.complaints.join("\n"));
        common::hold(&name, &c);
    }
}

#[test]
fn the_musicxml_test_file_against_lilypond() {
    check("features", include_str!("data/features.musicxml"));
}

#[test]
fn the_demo_pieces_against_lilypond() {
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
