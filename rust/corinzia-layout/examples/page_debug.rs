//! The vertical spacing debugger: a score laid out on pages by us and by
//! LilyPond, with the same systems on the same pages, and where the staves
//! and systems land on each, with both engines' page springs side by side.
//!
//! ```text
//! cargo run --release -p corinzia-layout --example page_debug -- <score> [options]
//! ```
//!
//! `<score>` as for `engrave_debug` (a .ly or MusicXML file, or
//! `sample:<name>`). Options:
//! - `--page-height <spaces>`: a shorter (or taller) page than A4's, to
//!   spread a short piece over pages
//! - `--movement <n>`, `--out <dir>` (default `target/page-debug/<name>`),
//!   `--no-names`: as for `engrave_debug`
//!
//! LilyPond's side comes from the traced LilyPond (`nix build
//! .#lilypond-trace`, or `CORINZIA_LILYPOND_TRACE`): its `LYVPAGE` and
//! `LYVSPRING` lines are the springs of each page as `Page_layout_problem`
//! solved them, top of the page to its foot.

#[path = "../tests/common/mod.rs"]
mod common;
mod shared;

use corinzia_export::lilypond;
use corinzia_layout::{layout_pages, PageSpec};
use corinzia_score::score::Score;
use shared::{load, run_traced, slug, traced_lilypond};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// LilyPond's staff space at a 20-point staff, in millimetres.
const LY_SPACE_MM: f32 = 5.0 * 25.4 / 72.27;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let valued = ["--page-height", "--movement", "--out"];
    let is_value = |a: &String| args.windows(2).any(|w| w[1] == *a && valued.contains(&w[0].as_str()));
    let Some(input) = args.iter().find(|a| !a.starts_with("--") && !is_value(a)) else {
        eprintln!("usage: page_debug <score.ly|score.musicxml|sample:NAME> [--page-height SPACES] [--movement N] [--out DIR] [--no-names]");
        std::process::exit(2);
    };
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let (name, mut score) = match load(input, opt("--movement").and_then(|m| m.parse().ok()).unwrap_or(1)) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    if args.iter().any(|a| a == "--no-names") {
        for p in &mut score.parts {
            p.name.clear();
            p.abbr.clear();
        }
    }
    let mut spec = PageSpec { space_pt: LY_SPACE_MM * 72.0 / 25.4, ..Default::default() };
    if let Some(h) = opt("--page-height").and_then(|h| h.parse::<f32>().ok()) {
        spec.height = h;
    }
    let out = opt("--out").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/page-debug").join(slug(&name)));
    std::fs::create_dir_all(&out).expect("the output folder");
    let report = debug(&name, &score, &spec, &out);
    std::fs::write(out.join("report.txt"), &report).expect("the report");
    print!("{report}");
    eprintln!("\n(report and pictures in {})", out.display());
}

/// One side's pages: per page, its systems; per system, its staves'
/// middle lines (y down from the paper's top edge).
type Pages = Vec<Vec<Vec<f32>>>;

/// A page's springs: (ideal, least, stretch, compress, solved length).
#[derive(Default)]
struct Springs {
    force: f64,
    springs: Vec<[f64; 5]>,
}

fn springs(trace: &[&str], page_tag: &str, spring_tag: &str) -> Vec<Springs> {
    let mut v: Vec<Springs> = Vec::new();
    for l in trace {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.first() == Some(&page_tag) {
            v.push(Springs { force: f.get(2).and_then(|x| x.parse().ok()).unwrap_or(0.0), springs: vec![] });
        } else if f.first() == Some(&spring_tag) && f.len() >= 7 {
            if let Some(p) = v.last_mut() {
                let n = |i: usize| f[i].parse::<f64>().unwrap_or(0.0);
                p.springs.push([n(2), n(3), n(4), n(5), n(6)]);
            }
        }
    }
    v
}

fn debug(name: &str, s: &Score, spec: &PageSpec, out: &Path) -> String {
    let opts = common::lilypond_options();
    let mut r = String::new();
    let _ = writeln!(r, "Vertical spacing debugger: {name} (page {:.2} × {:.2} staff spaces, margins {:.2}, {:.2})\n", spec.width, spec.height, spec.margin_x, spec.margin_y);

    let (pages, trace) = corinzia_layout::trace::capture(|| layout_pages(s, &opts, spec));
    let _ = std::fs::write(out.join("ours.trace"), trace.join("\n"));
    for (k, p) in pages.iter().enumerate() {
        let _ = corinzia_layout::raster::render(p, 16.0, 1.0).save_png(out.join(format!("ours-page{}.png", k + 1)));
    }
    let ours: Pages = pages
        .iter()
        .map(|p| {
            let n = p.staves.iter().map(|st| st.system + 1).max().unwrap_or(0);
            (0..n).map(|sys| p.staves.iter().filter(|st| st.system == sys).map(|st| st.top + 2.0 * st.space).collect()).collect()
        })
        .collect();

    // LilyPond, with our systems on our pages.
    let starts = common::system_starts(&pages);
    let mut page_starts = Vec::new();
    let mut k = 0;
    for p in &ours {
        if let Some(&t) = starts.get(k) {
            page_starts.push(t);
        }
        k += p.len();
    }
    let page = lilypond::Page { width: spec.width, height: spec.height, margin_x: spec.margin_x, margin_y: spec.margin_y, space_mm: common::space_mm(spec) };
    let ly = lilypond::score(s, &lilypond::Options { report: true, page: Some(page), systems: Some(starts), pages: Some(page_starts.clone()), ..Default::default() });
    let lily = match traced_lilypond().and_then(|bin| run_traced(&bin, &ly, out)) {
        Ok(t) => t,
        Err(e) => {
            let _ = writeln!(r, "LilyPond's side is missing: {e}");
            return r;
        }
    };
    let _ = std::fs::write(out.join("lilypond.trace"), lily.lines().filter(|l| l.starts_with("LY") || l.starts_with("SYSPOS") || l.starts_with("STAFF")).collect::<Vec<_>>().join("\n"));
    // Its staves by system (y up, relative to the system), and where each
    // system is on which page.
    let mut ly_staves: Vec<Vec<f32>> = Vec::new();
    let mut ly_pos: Vec<(usize, f32)> = Vec::new();
    for l in lily.lines() {
        // (LilyPond's progress messages may share a line with the report.)
        let l = ["STAFF ", "SYSPOS "].iter().filter_map(|t| l.find(t)).min().map_or(l, |i| &l[i..]);
        let f: Vec<&str> = l.split(' ').collect();
        let num = |i: usize| f.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
        match f[0] {
            "STAFF" if f.len() >= 4 => {
                let sys = f[1].parse::<usize>().unwrap_or(1) - 1;
                if ly_staves.len() <= sys {
                    ly_staves.resize(sys + 1, vec![]);
                }
                ly_staves[sys].push((num(2) + num(3)) / 2.0);
            }
            "SYSPOS" if f.len() >= 4 => {
                let sys = f[1].parse::<usize>().unwrap_or(1) - 1;
                if ly_pos.len() <= sys {
                    ly_pos.resize(sys + 1, (0, 0.0));
                }
                ly_pos[sys] = (f[2].parse().unwrap_or(1), num(3));
            }
            _ => {}
        }
    }
    let mut lilys: Pages = Vec::new();
    for (sys, st) in ly_staves.iter_mut().enumerate() {
        st.sort_by(|a, b| b.total_cmp(a));
        let (pg, off) = ly_pos.get(sys).copied().unwrap_or((1, 0.0));
        let pg = pg.max(1) - 1;
        if lilys.len() <= pg {
            lilys.resize(pg + 1, vec![]);
        }
        lilys[pg].push(st.iter().map(|y| spec.margin_y - off - y).collect());
    }

    // 1. Where the staves land.
    let _ = writeln!(r, "== Staves ==\n");
    let _ = writeln!(r, "Each staff's middle line, down from the paper's top edge (ours, LilyPond's, difference), and");
    let _ = writeln!(r, "the distance from the staff above (or the last staff of the system above).\n");
    let mut total = (0.0f32, 0usize);
    for pg in 0..ours.len().max(lilys.len()) {
        let (o, l) = (ours.get(pg).cloned().unwrap_or_default(), lilys.get(pg).cloned().unwrap_or_default());
        let _ = writeln!(r, "Page {}: systems ours {}, LilyPond's {}", pg + 1, o.len(), l.len());
        let (mut po, mut pl) = (None::<f32>, None::<f32>);
        for sys in 0..o.len().max(l.len()) {
            let (os, ls) = (o.get(sys).cloned().unwrap_or_default(), l.get(sys).cloned().unwrap_or_default());
            for st in 0..os.len().max(ls.len()) {
                let (a, b) = (os.get(st).copied(), ls.get(st).copied());
                let gap = |y: Option<f32>, prev: Option<f32>| y.zip(prev).map(|(y, p)| y - p);
                let (ga, gb) = (gap(a, po), gap(b, pl));
                let f = |v: Option<f32>| v.map_or("      -".into(), |v| format!("{v:7.2}"));
                let d = a.zip(b).map(|(a, b)| a - b);
                if let Some(d) = d {
                    total.0 += d.abs();
                    total.1 += 1;
                }
                let kind = if st == 0 { if sys == 0 { "top" } else { "system" } } else { "staff" };
                let _ = writeln!(
                    r,
                    "  system {} staff {}: {} {} {:>7}   from above ({kind:6}) {} {} {:>7}",
                    sys + 1,
                    st + 1,
                    f(a),
                    f(b),
                    d.map_or("-".into(), |d| format!("{d:+.2}")),
                    f(ga),
                    f(gb),
                    ga.zip(gb).map_or("-".into(), |(a, b)| format!("{:+.2}", a - b))
                );
                po = a.or(po);
                pl = b.or(pl);
            }
        }
        let _ = writeln!(r);
    }
    if total.1 > 0 {
        let _ = writeln!(r, "Mean |difference| over {} staves: {:.2}\n", total.1, total.0 / total.1 as f32);
    }

    // 2. The page springs.
    let _ = writeln!(r, "== Page springs ==\n");
    let _ = writeln!(r, "Each page's springs from its top to its foot (the space above each system, then those between");
    let _ = writeln!(r, "its staves, then the foot's): ideal, least, stretch and compress flexibility, solved length.\n");
    let tr: Vec<&str> = trace.iter().map(|s| s.as_str()).collect();
    let ly_tr: Vec<&str> = lily.lines().collect();
    let (os, ls) = (springs(&tr, "VPAGE", "VSPRING"), springs(&ly_tr, "LYVPAGE", "LYVSPRING"));
    for pg in 0..os.len().max(ls.len()) {
        let (o, l) = (os.get(pg), ls.get(pg));
        let _ = writeln!(r, "Page {}: force ours {}, LilyPond's {}", pg + 1, o.map_or("-".into(), |p| format!("{:.4}", p.force)), l.map_or("-".into(), |p| format!("{:.4}", p.force)));
        let n = o.map_or(0, |p| p.springs.len()).max(l.map_or(0, |p| p.springs.len()));
        for i in 0..n {
            let fmt = |s: Option<&[f64; 5]>| s.map_or(format!("{:>39}", "-"), |s| format!("{:6.2} {:6.2} {:6.2} {:6.2} {:7.2}", s[0], s[1], s[2], s[3], s[4]));
            let (a, b) = (o.and_then(|p| p.springs.get(i)), l.and_then(|p| p.springs.get(i)));
            let _ = writeln!(r, "  {i:3}  ours {}   LilyPond {}", fmt(a), fmt(b));
        }
        let _ = writeln!(r);
    }
    r
}
