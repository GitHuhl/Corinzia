//! What the engraving debuggers share: loading a score, and running the
//! LilyPond built with Corinzia's trace.

use corinzia_score::score::Score;
use std::path::{Path, PathBuf};

pub fn slug(s: &str) -> String {
    s.chars().map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect()
}

/// The score to engrave: (its name, the score).
pub fn load(input: &str, movement: usize) -> Result<(String, Score), String> {
    if let Some(sample) = input.strip_prefix("sample:") {
        let mut all: Vec<(String, Score)> = crate::common::scores::line_break_pieces().into_iter().map(|(n, s)| (n.to_string(), s)).collect();
        all.extend(crate::common::scores::corpus().into_iter().map(|(n, s)| (n.to_string(), s)));
        all.push(("stress".into(), crate::common::scores::stress_score()));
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
pub fn traced_lilypond() -> Result<PathBuf, String> {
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
pub fn run_traced(bin: &Path, ly: &str, dir: &Path) -> Result<String, String> {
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
