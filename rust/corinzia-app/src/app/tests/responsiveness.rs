//! Fast feedback: edits never wait for the engraving. The ignored probes
//! time where an edit's time goes, on the Beethoven demo:
//! `cargo test --release -p corinzia-app probe_ -- --ignored --nocapture`.
use super::*;
use std::time::Instant;

#[test]
#[ignore]
fn probe_edit_costs() {
    let mut a = app(View::Page);
    a.open_demo(5);
    a.sync();
    let id = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| !e.heads.is_empty()).unwrap().heads[0].id;
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(id), at: None, shift: false }));
    for _ in 0..3 {
        let t = Instant::now();
        let _ = a.update(Message::Act(Action::Transpose(1)));
        let total = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now(); a.engrave(); let eng = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now();
        let rev = a.editor.music_revision + 1000;
        a.playback.sync(&a.editor.project, rev, rev, None);
        let snap = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now(); let _c = a.editor.project.clone(); let cl = t.elapsed().as_secs_f64() * 1e3;
        eprintln!("PROBE project clone {cl:.2} ms");
        let t = Instant::now(); let _ = a.view(); let view = t.elapsed().as_secs_f64() * 1e3;
        a.score.engraver = Some(engraving::Worker::start());
        let t = Instant::now();
        let _ = a.update(Message::Act(Action::Transpose(1)));
        let bg = t.elapsed().as_secs_f64() * 1e3;
        while a.score.engraving { std::thread::sleep(std::time::Duration::from_millis(5)); a.poll_engraving(); }
        a.score.engraver = None;
        {
            let mut p = a.editor.project.clone();
            let mut ids = corinzia_edit::Ids(p.next_id);
            let t = Instant::now(); let _p2 = std::hint::black_box(a.editor.project.clone()); let c = t.elapsed().as_secs_f64() * 1e3;
            let m = &mut p.movements[0];
            let t = Instant::now(); corinzia_edit::sync_bar_repeats(m, &mut ids); let br = t.elapsed().as_secs_f64() * 1e3;
            let t = Instant::now(); corinzia_edit::split_written(m, &mut ids); let sw = t.elapsed().as_secs_f64() * 1e3;
            let t = Instant::now(); m.tidy_slurs(); let ts = t.elapsed().as_secs_f64() * 1e3;
            let id = a.editor.selection.unwrap();
            let t = Instant::now(); let _ = a.editor.locate(id); let lo = t.elapsed().as_secs_f64() * 1e3;
            eprintln!("PROBE clone {c:.2} bar_repeats {br:.1} split_written {sw:.1} tidy_slurs {ts:.1} locate {lo:.2}");
        }
        let t = Instant::now(); a.editor.transpose_selection(1); let tr = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now(); a.sync(); let sy = t.elapsed().as_secs_f64() * 1e3;
        while a.score.engraving { std::thread::sleep(std::time::Duration::from_millis(5)); a.poll_engraving(); }
        let t = Instant::now(); a.audition(); let au = t.elapsed().as_secs_f64() * 1e3;
        let t = Instant::now(); let _ = a.view(); let vw = t.elapsed().as_secs_f64() * 1e3;
        eprintln!("PROBE transpose {tr:.1} sync {sy:.1} audition {au:.1} view {vw:.1}");
        eprintln!("PROBE background update {bg:.1} ms");
        a.score.engraver = None;
        eprintln!("PROBE update total {total:.1} ms | engrave {eng:.1} | playback snapshot {snap:.1} | view {view:.1}");
    }
}

#[test]
#[ignore]
fn probe_layout_stages() {
    let mut a = app(View::Page);
    a.open_demo(5);
    let p = &a.editor.project;
    let s = corinzia_perform::score_as(p, &p.movements[0], false);
    let (opt, spec) = files::page_setup(&p.layout, false);
    let t = Instant::now();
    let (pages, lines) = corinzia_layout::trace::capture(|| corinzia_layout::layout_pages(&s, &opt, &spec));
    let traced = t.elapsed().as_secs_f64() * 1e3;
    let t = Instant::now();
    let par = corinzia_layout::layout_pages(&s, &opt, &spec);
    assert_eq!(format!("{pages:?}"), format!("{par:?}"), "in parallel as in turn");
    let plain = t.elapsed().as_secs_f64() * 1e3;
    let count = |k: &str| lines.iter().filter(|l| l.starts_with(k)).count();
    eprintln!("PROBE pages {} systems engraved {} respaced {} chosen {} | {plain:.0} ms ({traced:.0} traced)", pages.len(), count("STAGE system"), count("STAGE respace"), count("CHOSEN"));
}

/// Panorama's one long system on the largest demo: how long engraving it
/// takes (the best of five).
#[test]
#[ignore]
fn probe_panorama_line() {
    let mut a = app(View::Panorama);
    a.open_demo(5);
    let p = &a.editor.project;
    let s = corinzia_perform::score_as(p, &p.movements[0], false);
    let (opt, _) = files::page_setup(&p.layout, false);
    let best = (0..5).map(|_| {
        let t = Instant::now();
        std::hint::black_box(corinzia_layout::layout_line(&s, &opt));
        t.elapsed().as_secs_f64() * 1e3
    }).fold(f64::MAX, f64::min);
    eprintln!("PROBE panorama line {best:.1} ms");
}

#[test]
fn edits_return_before_the_engraving_and_its_pages_follow() {
    let mut a = app(View::Page);
    a.sync();
    a.score.engraver = Some(engraving::Worker::start());
    let id = a.editor.project.movements[0].lanes[0].voices[0].events.iter().find(|e| !e.heads.is_empty()).unwrap().heads[0].id;
    let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(id), at: None, shift: false }));
    let before = a.score.pages_gen;
    let _ = a.update(Message::Act(Action::Transpose(1)));
    assert!(a.score.engraving, "the same pages, other music: engraved on the side");
    let t = Instant::now();
    while a.score.engraving {
        assert!(t.elapsed().as_secs() < 60, "the engraving thread finishes");
        std::thread::sleep(std::time::Duration::from_millis(5));
        let _ = a.update(Message::Frame);
    }
    assert!(a.score.pages_gen > before);
    // What came from the thread is what engraving in place gives.
    let side = format!("{:?}", a.score.pages);
    a.score.engraver = None;
    a.score.engraved = None;
    a.sync();
    assert_eq!(side, format!("{:?}", a.score.pages));
    // Another view: engraved at once, never the old view's pages.
    a.score.engraver = Some(engraving::Worker::start());
    a.score.view = View::Panorama;
    a.score.engraved = None;
    a.sync();
    assert!(!a.score.engraving && a.score.pages.len() == 1);
}

#[test]
fn systems_engraved_on_every_core_match_those_engraved_in_turn() {
    // (The trace engraves in turn.)
    let a = app(View::Page);
    let p = &a.editor.project;
    let s = corinzia_perform::score_as(p, &p.movements[0], false);
    let (opt, spec) = files::page_setup(&p.layout, false);
    let (serial, _) = corinzia_layout::trace::capture(|| corinzia_layout::layout_pages(&s, &opt, &spec));
    assert_eq!(format!("{serial:?}"), format!("{:?}", corinzia_layout::layout_pages(&s, &opt, &spec)));
}

/// Repitches notes one at a time across the demo, the systems of earlier
/// engravings reused: every engraving is exactly what engraving from
/// nothing gives.
fn reused_matches_full(demo: usize, edits: usize) {
    let mut a = app(View::Page);
    a.open_demo(demo);
    let (opt, spec) = files::page_setup(&a.editor.project.layout, false);
    let heads: Vec<u64> = a.editor.project.movements[0].lanes.iter().flat_map(|l| &l.voices).flat_map(|v| v.events.iter()).flat_map(|e| e.heads.iter().map(|h| h.id)).collect();
    let score = |a: &App| corinzia_perform::score_as(&a.editor.project, &a.editor.project.movements[0], false);
    let _ = corinzia_layout::layout_pages(&score(&a), &opt, &spec);
    for k in 0..edits {
        let id = heads[(k * 7919 + heads.len() / 3) % heads.len()];
        let _ = a.update(Message::Canvas(ViewEvent::Click { hit: Some(id), at: None, shift: false }));
        a.editor.transpose_selection(if k % 2 == 0 { 2 } else { -1 });
        a.sync();
        let s = score(&a);
        let t = Instant::now();
        let reused = corinzia_layout::layout_pages(&s, &opt, &spec);
        let fast = t.elapsed().as_secs_f64() * 1e3;
        corinzia_layout::set_reuse(false);
        let t = Instant::now();
        let full = corinzia_layout::layout_pages(&s, &opt, &spec);
        let slow = t.elapsed().as_secs_f64() * 1e3;
        corinzia_layout::set_reuse(true);
        let _ = corinzia_layout::layout_pages(&s, &opt, &spec);
        eprintln!("PROBE edit {k}: reused {fast:.0} ms, from nothing {slow:.0} ms");
        assert!(format!("{reused:?}") == format!("{full:?}"), "edit {k}: reused systems differ from a full engraving");
    }
}

#[test]
fn reused_systems_match_a_full_engraving() {
    reused_matches_full(0, 6);
}

#[test]
#[ignore]
fn probe_reused_systems_beethoven() {
    reused_matches_full(5, 8);
}
