//! How long laying out a file's movements on pages takes (A4, the
//! engraver's defaults): `cargo run --release -p corinzia-layout --example
//! page_timing -- <score.musicxml|score.ly>...`.

use corinzia_layout::{layout_pages, Options, PageSpec};

fn main() {
    for path in std::env::args().skip(1) {
        let bytes = std::fs::read(&path).expect("the file");
        let project = if path.ends_with(".ly") { corinzia_import::lilypond_str(&String::from_utf8_lossy(&bytes)).expect("a score") } else { corinzia_import::musicxml(&bytes).expect("a score") };
        for (i, m) in project.movements.iter().enumerate() {
            let s = corinzia_model::notation::score(&project, m);
            let t = std::time::Instant::now();
            let pages = layout_pages(&s, &Options::default(), &PageSpec::default());
            let systems: usize = pages.iter().map(|p| p.staves.iter().map(|st| st.system as usize + 1).max().unwrap_or(0)).sum();
            let ms = t.elapsed().as_secs_f64() * 1e3;
            // (Traced again: how many systems were engraved to choose.)
            let (_, trace) = corinzia_layout::trace::capture(|| layout_pages(&s, &Options::default(), &PageSpec::default()));
            let engraved = trace.iter().filter(|l| l.starts_with("STAGE system")).count();
            let tried = trace.iter().filter(|l| l.starts_with("PAGES")).count();
            println!("{path} movement {}: {} pages, {systems} systems ({engraved} engraved, {tried} configurations), {ms:.1} ms", i + 1, pages.len());
        }
    }
}
