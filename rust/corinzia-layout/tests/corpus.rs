//! Small scores, each about one thing, engraved by us and by LilyPond and
//! compared object by object (see `common`). Reports go to
//! `target/tmp/engraving/corpus-*`.

mod common;

use corinzia_layout::PageSpec;

#[test]
fn the_corpus_against_lilypond() {
    let mut summaries = Vec::new();
    for (name, s) in common::scores::corpus() {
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
