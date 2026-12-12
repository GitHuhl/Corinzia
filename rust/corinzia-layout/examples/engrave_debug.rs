//! The engraving debugger: a score engraved by us and by LilyPond, and
//! where the two part, explained from both engines' own reckoning.
//!
//! ```text
//! cargo run --release -p corinzia-layout --example engrave_debug -- <score> [options]
//! ```
//!
//! `<score>` is a LilyPond (.ly) or MusicXML (.musicxml, .xml, .mxl) file,
//! or `sample:<name>` for one of the test scores (`sample:list` lists
//! them). See `docs/ENGRAVING-DEBUG.md` for what each section says.
//!
//! Options:
//! - `--line-width <spaces>`: the line's width in staff spaces (default:
//!   the page's)
//! - `--movement <n>`: which movement of the file (from 1)
//! - `--out <dir>`: where the report and pictures go (default
//!   `target/engrave-debug/<name>`)
//! - `--all`: list every column, not only those that differ
//! - `--no-names`: no instrument names (on either side)
//! - `--page-height <spaces>`: break pages this tall (staff spaces, with
//!   the margins), and compare the systems on each page and the page
//!   breakers' scores; without it (and with `--line-width`) one tall page
//!
//! LilyPond's side comes from a LilyPond built with Corinzia's trace
//! (`nix build .#lilypond-trace`): the program finds it with Nix, or at
//! `CORINZIA_LILYPOND_TRACE` (the `lilypond` program to run).

#[path = "../tests/common/mod.rs"]
mod common;

use corinzia_export::lilypond;
use corinzia_layout::{layout_pages, PageSpec};
use corinzia_score::score::Score;
use corinzia_score::Frac;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// LilyPond's staff space at a 20-point staff, in millimetres.
const LY_SPACE_MM: f32 = 5.0 * 25.4 / 72.27;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(input) = args.iter().find(|a| !a.starts_with("--") && !is_value(&args, a)) else {
        eprintln!("usage: engrave_debug <score.ly|score.musicxml|sample:NAME> [--line-width SPACES] [--movement N] [--out DIR] [--all]");
        std::process::exit(2);
    };
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let all = args.iter().any(|a| a == "--all");
    let (name, score) = match load(input, opt("--movement").and_then(|m| m.parse().ok()).unwrap_or(1)) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let mut spec = PageSpec { space_pt: LY_SPACE_MM * 72.0 / 25.4, ..Default::default() };
    if let Some(w) = opt("--line-width").and_then(|w| w.parse::<f32>().ok()) {
        spec.width = w + 2.0 * spec.margin_x;
        // One tall page: line breaking alone, not page filling.
        spec.height = 10_000.0;
    }
    if let Some(h) = opt("--page-height").and_then(|h| h.parse::<f32>().ok()) {
        spec.height = h;
    }
    let out = opt("--out").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/engrave-debug").join(slug(&name)));
    std::fs::create_dir_all(&out).expect("the output folder");
    let names = !args.iter().any(|a| a == "--no-names");
    let report = debug(&name, &score, &spec, &out, all, names);
    std::fs::write(out.join("report.txt"), &report).expect("the report");
    print!("{report}");
    eprintln!("\n(report and pictures in {})", out.display());
}

fn is_value(args: &[String], a: &String) -> bool {
    args.windows(2).any(|w| w[1] == *a && matches!(w[0].as_str(), "--line-width" | "--movement" | "--out" | "--page-height"))
}

fn slug(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect()
}

/// The score to engrave: (its name, the score).
fn load(input: &str, movement: usize) -> Result<(String, Score), String> {
    if let Some(sample) = input.strip_prefix("sample:") {
        let mut all: Vec<(String, Score)> = common::scores::line_break_pieces().into_iter().map(|(n, s)| (n.to_string(), s)).collect();
        all.extend(common::scores::corpus().into_iter().map(|(n, s)| (n.to_string(), s)));
        all.push(("stress".into(), common::scores::stress_score()));
        if sample == "list" {
            return Err(format!("samples: {}", all.iter().map(|(n, _)| format!("\"{n}\"")).collect::<Vec<_>>().join(", ")));
        }
        return all.into_iter().find(|(n, _)| n == sample).ok_or_else(|| format!("no sample \"{sample}\" (sample:list lists them)"));
    }
    let path = Path::new(input);
    let bytes = std::fs::read(path).map_err(|e| format!("{input}: {e}"))?;
    let project = match path.extension().and_then(|e| e.to_str()) {
        Some("ly") => corinzia_import::lilypond_str(&String::from_utf8_lossy(&bytes))?,
        _ => corinzia_import::musicxml(&bytes)?,
    };
    let m = project.movements.get(movement.saturating_sub(1)).ok_or("no such movement")?;
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Ok((name, corinzia_model::notation::score(&project, m)))
}

/// The traced LilyPond: `CORINZIA_LILYPOND_TRACE`, else built with Nix.
fn traced_lilypond() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("CORINZIA_LILYPOND_TRACE") {
        return Ok(PathBuf::from(p));
    }
    let flake = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    eprintln!("building LilyPond with the trace (nix build .#lilypond-trace; the first time takes a while)…");
    let out = std::process::Command::new("nix")
        .args(["build", "--no-link", "--print-out-paths"])
        .arg(format!("{}#lilypond-trace", flake.canonicalize().map_err(|e| e.to_string())?.display()))
        .output()
        .map_err(|e| format!("nix: {e} (or set CORINZIA_LILYPOND_TRACE to a traced lilypond)"))?;
    if !out.status.success() {
        return Err(format!("nix build .#lilypond-trace failed:\n{}", String::from_utf8_lossy(&out.stderr)));
    }
    let dir = String::from_utf8_lossy(&out.stdout).lines().last().unwrap_or("").trim().to_string();
    Ok(Path::new(&dir).join("bin/lilypond"))
}

/// Runs the traced LilyPond on `ly` in `dir`: its standard output.
fn run_traced(bin: &Path, ly: &str, dir: &Path) -> Result<String, String> {
    std::fs::write(dir.join("lilypond.ly"), ly).map_err(|e| e.to_string())?;
    let mut cmd = std::process::Command::new(bin);
    cmd.current_dir(dir).args(["--png", "-dresolution=110", "-ddebug-page-breaking-scoring", "-o", "lilypond", "lilypond.ly"]).env("LILYPOND_TRACE_SPACING", "1");
    if let Some(conf) = std::env::var_os("CORINZIA_LILYPOND_FONTCONFIG") {
        let cache = std::env::temp_dir().join("corinzia-lilypond-cache");
        let _ = std::fs::create_dir_all(cache.join("fontconfig"));
        cmd.env("FONTCONFIG_FILE", conf).env("XDG_CACHE_HOME", cache);
    }
    let out = cmd.output().map_err(|e| format!("{}: {e}", bin.display()))?;
    let _ = std::fs::write(dir.join("lilypond.log"), &out.stderr);
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn frac(s: &str) -> Option<Frac> {
    let (n, d) = s.split_once('/')?;
    Some(Frac::new(n.parse().ok()?, d.parse().ok()?))
}

/// A spring: ideal, least, stretch and compress flexibility.
type Spring = [f64; 4];

#[derive(Default, Debug)]
struct Columns {
    /// Per column: (moment, breakable, grace).
    cols: Vec<(Frac, bool, bool)>,
    spring: BTreeMap<usize, Spring>,
    /// A breakable column's spring as a line's start.
    start: BTreeMap<usize, Spring>,
    rods: BTreeMap<usize, Vec<(usize, f64)>>,
    /// (first column, end column) -> (force, penalised force).
    lines: BTreeMap<(usize, usize), (f64, f64)>,
    /// Per count of lines: the chosen lines' ends and forces.
    picks: BTreeMap<usize, Vec<(usize, f64)>>,
}

fn nums<const N: usize>(f: &[&str]) -> [f64; N] {
    std::array::from_fn(|i| f.get(i).and_then(|v| v.parse().ok()).unwrap_or(f64::NAN))
}

/// LilyPond's trace: its columns (by their index in the line breaker's
/// list), springs and rods, every candidate line's force, and the best
/// lines for each count.
fn lilypond_columns(text: &str) -> Columns {
    let mut c = Columns::default();
    let mut rank_to_col: BTreeMap<usize, usize> = BTreeMap::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split_whitespace().collect();
        match f.first().copied() {
            Some("LYCOL") if f.len() >= 7 => {
                let i: usize = f[1].parse().unwrap_or(0);
                rank_to_col.insert(f[2].parse().unwrap_or(0), i);
                if c.cols.len() <= i {
                    c.cols.resize(i + 1, (Frac::ZERO, false, false));
                }
                // (A barline's column takes the grace time of graces
                // opening its bar: it is still the bar's column.)
                let grace = f[5] != "1" && frac(f[4]).is_some_and(|g| g != Frac::ZERO);
                c.cols[i] = (frac(f[3]).unwrap_or(Frac::ZERO), f[5] == "1", grace);
            }
            Some("LYSPRING") if f.len() >= 7 => {
                let i: usize = f[2].parse().unwrap_or(0);
                let s = nums::<4>(&f[3..]);
                match f[1] {
                    "mid" => {
                        c.spring.insert(i, s);
                    }
                    "start" => {
                        c.start.insert(i, s);
                    }
                    _ => {}
                }
            }
            Some("LYROD") if f.len() >= 5 && f[1] == "mid" => {
                c.rods.entry(f[2].parse().unwrap_or(0)).or_default().push((f[3].parse().unwrap_or(0), f[4].parse().unwrap_or(f64::NAN)));
            }
            Some("LYLINE") if f.len() >= 5 => {
                let [force, pen] = nums::<2>(&f[3..5]);
                c.lines.insert((f[1].parse().unwrap_or(0), f[2].parse().unwrap_or(0)), (force, pen));
            }
            Some("LYPICK") if f.len() >= 2 => {
                let ends = f[2..]
                    .iter()
                    .filter_map(|p| {
                        let (r, force) = p.split_once(':')?;
                        Some((rank_to_col.get(&r.parse().ok()?).copied().unwrap_or(usize::MAX), force.parse().ok()?))
                    })
                    .collect();
                c.picks.insert(f[1].parse().unwrap_or(0), ends);
            }
            _ => {}
        }
    }
    c
}

/// Our trace, the natural line's stage: its columns, springs, rods; and
/// the line breaker's stage: each candidate line, the best lines per count.
fn our_columns(trace: &[String]) -> (Columns, Vec<String>) {
    let mut c = Columns::default();
    let mut stage = "";
    let mut breaking = Vec::new();
    for l in trace {
        let f: Vec<&str> = l.split_whitespace().collect();
        if matches!(f.first(), Some(&("BREAKS" | "PICK" | "PAGES"))) {
            breaking.push(l.clone());
            continue;
        }
        if f.first() == Some(&"STAGE") {
            stage = if f.get(1) == Some(&"system") { "system" } else if f.get(1) == Some(&"breaking") { "breaking" } else { "natural" };
            continue;
        }
        match (stage, f.first().copied()) {
            ("natural", Some("COL")) if f.len() >= 5 => {
                let i: usize = f[1].parse().unwrap_or(0);
                if c.cols.len() <= i {
                    c.cols.resize(i + 1, (Frac::ZERO, false, false));
                }
                c.cols[i] = (frac(f[2]).unwrap_or(Frac::ZERO), f[3] != "-", false);
            }
            ("natural", Some("SPRING")) if f.len() >= 6 => {
                c.spring.insert(f[1].parse().unwrap_or(0), nums::<4>(&f[2..]));
            }
            ("natural", Some("START")) if f.len() >= 6 => {
                c.start.insert(f[1].parse().unwrap_or(0), nums::<4>(&f[2..]));
            }
            ("natural", Some("ROD")) if f.len() >= 4 => {
                c.rods.entry(f[1].parse().unwrap_or(0)).or_default().push((f[2].parse().unwrap_or(0), f[3].parse().unwrap_or(f64::NAN)));
            }
            ("breaking", Some("LINE")) if f.len() >= 5 => {
                let [force, pen] = nums::<2>(&f[3..5]);
                c.lines.insert((f[1].parse().unwrap_or(0), f[2].parse().unwrap_or(0)), (force, pen));
            }
            _ => {}
        }
    }
    (c, breaking)
}

/// The bars' starts, from our breakable columns: bar index -> moment.
fn bar_starts(ours: &Columns) -> Vec<Frac> {
    ours.cols.iter().filter(|c| c.1).map(|c| c.0).collect()
}

fn debug(name: &str, s: &Score, spec: &PageSpec, out: &Path, all: bool, names: bool) -> String {
    let opts = corinzia_layout::Options { names, ..common::lilypond_options() };
    let mut r = String::new();
    let _ = writeln!(r, "Engraving debugger: {name} (line {:.2} staff spaces)\n", spec.width - 2.0 * spec.margin_x);

    // Ours, traced.
    let (pages, trace) = corinzia_layout::trace::capture(|| layout_pages(s, &opts, spec));
    let _ = std::fs::write(out.join("ours.trace"), trace.join("\n"));
    if let Some(p) = pages.first() {
        let _ = corinzia_layout::raster::render(p, 16.0, 1.0).save_png(out.join("ours.png"));
    }
    let (ours, our_breaking) = our_columns(&trace);
    let bars = bar_starts(&ours);
    let bar_of = |t: Frac| bars.iter().position(|&b| b == t);

    // LilyPond's, traced, breaking its own lines.
    let page = lilypond::Page { width: spec.width, height: spec.height, margin_x: spec.margin_x, margin_y: spec.margin_y, space_mm: spec.space_pt * 25.4 / 72.0 };
    let mut s = s.clone();
    if !names {
        for p in &mut s.parts {
            p.name.clear();
            p.abbr.clear();
        }
    }
    let s = &s;
    let mut ly = lilypond::score(s, &lilypond::Options { report: true, page: Some(page), ..Default::default() });
    // The systems on each page; no headers or footers (ours stand in the
    // margins, LilyPond's take room from the page).
    ly.push_str("\\paper { oddHeaderMarkup = ##f evenHeaderMarkup = ##f oddFooterMarkup = ##f evenFooterMarkup = ##f\n  #(define (page-post-process layout pages) (for-each (lambda (p) (format #t \"LYPAGE ~a\\n\" (length (filter (lambda (l) (not (ly:prob-property l 'is-title #f))) (ly:prob-property p 'lines))))) pages)) }\n");
    let lily = match traced_lilypond().and_then(|bin| run_traced(&bin, &ly, out)) {
        Ok(t) => t,
        Err(e) => {
            let _ = writeln!(r, "LilyPond's side is missing: {e}");
            return r;
        }
    };
    let _ = std::fs::write(out.join("lilypond.trace"), lily.lines().filter(|l| l.starts_with("LY")).collect::<Vec<_>>().join("\n"));
    let lc = lilypond_columns(&lily);
    // A LilyPond column's bar (the bar it opens; past the last: the end).
    let ly_bar = |i: usize| -> usize { lc.cols.get(i).and_then(|c| bar_of(c.0)).unwrap_or(bars.len() - 1) };

    // 1. Line breaking.
    let _ = writeln!(r, "== Line breaking ==\n");
    let _ = writeln!(r, "Forces: a line's springs solved for its width (positive: stretched). Each side's breaking");
    let _ = writeln!(r, "is scored by both engines: the sum of its lines' forces squared, which LilyPond's page");
    let _ = writeln!(r, "breaker minimises among the best breakings for each number of lines.\n");
    let ly_count = lc.picks.keys().copied();
    let mut ly_choice: Option<(usize, Vec<(usize, usize)>)> = None;
    {
        // LilyPond's chosen breaking: the systems it drew.
        let side = common::lilypond_side(&lily);
        let mut starts: Vec<Frac> = Vec::new();
        for sys in 0.. {
            let Some(t) = side.columns.iter().filter(|c| c.0 == sys).map(|c| c.1).reduce(f64::min) else { break };
            starts.push(Frac::new((t * 64.0).round() as i64, 64));
        }
        let mut lines: Vec<(usize, usize)> = Vec::new();
        let starts: Vec<usize> = starts.iter().filter_map(|&t| bar_of(t)).collect();
        for (k, &a) in starts.iter().enumerate() {
            let b = starts.get(k + 1).copied().unwrap_or(bars.len() - 1);
            lines.push((a, b));
        }
        if !lines.is_empty() {
            ly_choice = Some((lines.len(), lines));
        }
    }
    let our_choice: Vec<(usize, usize)> = {
        // (The systems the breakers chose; others are engraved to try.)
        let mut v = Vec::new();
        for l in &trace {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.first() == Some(&"CHOSEN") {
                if let (Some(a), Some(b)) = (f.get(1).and_then(|v| v.parse().ok()), f.get(2).and_then(|v| v.parse().ok())) {
                    v.push((a, b));
                }
            }
        }
        v
    };
    // LilyPond's force for bars a..b: its columns from bar a's to bar b's.
    let ly_col_of_bar = |b: usize| -> Option<usize> {
        if b + 1 >= bars.len() {
            return lc.lines.keys().map(|k| k.1).max();
        }
        lc.cols.iter().position(|&(t, brk, _)| brk && t == bars[b])
    };
    let ly_force = |a: usize, b: usize| -> Option<f64> { lc.lines.get(&(if a == 0 { 0 } else { ly_col_of_bar(a)? }, ly_col_of_bar(b)?)).map(|v| v.1) };
    let our_force = |a: usize, b: usize| -> Option<f64> { ours.lines.get(&(a, b)).map(|v| v.1) };
    let show = |r: &mut String, who: &str, lines: &[(usize, usize)]| {
        let _ = writeln!(r, "{who} ({} systems):", lines.len());
        let _ = writeln!(r, "  {:>9}  {:>12} {:>12} {:>9}", "bars", "LilyPond f", "ours f", "diff");
        let (mut sl, mut so) = (0.0, 0.0);
        for &(a, b) in lines {
            let (l, o) = (ly_force(a, b), our_force(a, b));
            sl += l.map_or(f64::NAN, |v| v * v);
            so += o.map_or(f64::NAN, |v| v * v);
            let d = match (l, o) {
                (Some(l), Some(o)) => format!("{:+9.4}", o - l),
                _ => String::new(),
            };
            let fmt = |v: Option<f64>| v.map_or("-".to_string(), |v| format!("{v:12.6}"));
            let _ = writeln!(r, "  {:>4}-{:<4}  {} {} {d}", a + 1, b, fmt(l), fmt(o));
        }
        let _ = writeln!(r, "  sum of forces squared: LilyPond {sl:.6}, ours {so:.6}\n");
    };
    if let Some((_, lines)) = &ly_choice {
        show(&mut r, "LilyPond's breaking", lines);
    }
    show(&mut r, "Our breaking", &our_choice);
    if ly_choice.as_ref().is_some_and(|(_, l)| *l == our_choice) {
        let _ = writeln!(r, "Same breaking.\n");
    }
    let _ = writeln!(r, "Best breaking for each number of systems (LilyPond's Constrained_breaking, then ours):");
    for n in ly_count {
        let sum: f64 = lc.picks[&n].iter().map(|p| p.1 * p.1).sum();
        if sum > 100.0 && !all {
            continue;
        }
        let ends: Vec<String> = lc.picks[&n].iter().map(|&(c, f)| format!("{}:{f:.6}", ly_bar(c))).collect();
        let _ = writeln!(r, "  LilyPond {n:>2} {sum:10.6} {}", ends.join(" "));
    }
    for l in our_breaking.iter().filter(|l| l.starts_with("BREAKS")) {
        let score: f64 = l.split_whitespace().nth(2).and_then(|v| v.parse().ok()).unwrap_or(0.0);
        if score > 100.0 && !all {
            continue;
        }
        let _ = writeln!(r, "  ours {l}");
    }
    let _ = writeln!(r);

    // 2. Page breaking (a page shorter than the music).
    if spec.height < 10_000.0 {
        let _ = writeln!(r, "== Page breaking ==\n");
        let _ = writeln!(r, "Demerits: the lines' forces squared plus ten times the pages' (the last page, ragged, left out).\n");
        let ly_pages: Vec<&str> = lily.lines().filter_map(|l| l.strip_prefix("LYPAGE ")).collect();
        let our_pages: Vec<String> = pages.iter().map(|p| p.staves.iter().map(|st| st.system as usize + 1).max().unwrap_or(0).to_string()).collect();
        let _ = writeln!(r, "Systems per page: LilyPond [{}], ours [{}]\n", ly_pages.join(", "), our_pages.join(", "));
        let log = std::fs::read_to_string(out.join("lilypond.log")).unwrap_or_default();
        let _ = writeln!(r, "LilyPond's best score for each number of systems:");
        let mut count = String::new();
        for l in log.lines() {
            if let Some(n) = l.strip_prefix("trying ") {
                count = n.split_whitespace().next().unwrap_or("").to_string();
            } else if let Some(v) = l.strip_prefix("best score for this sys-count: ") {
                let _ = writeln!(r, "  LilyPond {count:>2} {v}");
            }
        }
        let _ = writeln!(r, "Ours, each configuration tried (systems, demerits, division, systems:force per page):");
        for l in our_breaking.iter().filter(|l| l.starts_with("PAGES") || l.starts_with("PICK")) {
            let _ = writeln!(r, "  {l}");
        }
        let _ = writeln!(r);
    }

    // 3. Columns: springs side by side.
    let _ = writeln!(r, "== Columns (natural line) ==\n");
    let _ = writeln!(r, "Each column's spring to the next: ideal, least, stretch and compress flexibility; LilyPond's,");
    let _ = writeln!(r, "then ours. Bar columns are a barline with what follows it; `start` is the same at a line's start.");
    let _ = writeln!(r, "Ours sit grace notes in their note's column: a LilyPond column followed by grace columns is");
    let _ = writeln!(r, "shown `+grace`, its ideal the sum of the springs through them to the note.{}\n", if all { "" } else { " Only differences over 0.01 are listed (--all: every column)." });
    let key = |c: &(Frac, bool, bool)| (c.0, c.1);
    let our_index: BTreeMap<(Frac, bool), usize> = ours.cols.iter().enumerate().map(|(i, c)| (key(c), i)).collect();
    let fmt = |s: &Spring| format!("{:7.3} {:6.3} {:6.3} {:6.3}", s[0], s[1], s[2], s[3]);
    let differs = |a: &Spring, b: &Spring| a.iter().zip(b).any(|(x, y)| (x - y).abs() > 0.01);
    let (mut shown, mut differ) = (0, 0);
    for (i, c) in lc.cols.iter().enumerate() {
        if c.2 {
            continue;
        }
        let Some(&j) = our_index.get(&key(c)) else {
            let _ = writeln!(r, "  @{}/{} {}: LilyPond's column, none of ours", c.0.num, c.0.den, if c.1 { "bar" } else { "notes" });
            continue;
        };
        let what = if c.1 { format!("bar {}", bar_of(c.0).map_or(0, |b| b + 1)) } else { "notes".into() };
        // Through LilyPond's grace columns to the next column of ours.
        let graces = lc.cols[i + 1..].iter().take_while(|c| c.2).count();
        let through = |l: Option<&Spring>| -> Option<Spring> {
            let mut l = *l?;
            for k in i + 1..=i + graces {
                l[0] += lc.spring.get(&k)?[0];
            }
            Some(l)
        };
        for (kind, l, o) in [(if graces > 0 { " +grace" } else { "" }, through(lc.spring.get(&i)), ours.spring.get(&j)), (if graces > 0 { " start+grace" } else { " start" }, through(lc.start.get(&i)), ours.start.get(&j))] {
            let (Some(l), Some(o)) = (l.as_ref(), o) else { continue };
            let d = differs(l, o);
            differ += d as usize;
            if d || all {
                shown += 1;
                let _ = writeln!(r, "  @{:>3}/{:<2} {what:<7}{kind:<6} LilyPond {}  ours {}", c.0.num, c.0.den, fmt(l), fmt(o));
            }
        }
    }
    let _ = writeln!(r, "\n  {differ} springs differ ({shown} listed).\n");

    // 3. Objects, with the systems broken as ours.
    let _ = writeln!(r, "== Objects (LilyPond's systems broken as ours) ==\n");
    match common::compare(&slug(name), s, spec) {
        Some(c) => {
            let _ = writeln!(r, "{}", c.summary(name));
            let _ = writeln!(r, "{}", c.report.lines().skip_while(|l| !l.starts_with("By class")).collect::<Vec<_>>().join("\n"));
            let _ = std::fs::write(out.join("objects.txt"), &c.report);
            let _ = writeln!(r, "Every object: objects.txt.");
        }
        None => {
            let _ = writeln!(r, "(lilypond not found on PATH: object comparison skipped)");
        }
    }
    r
}
