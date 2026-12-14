//! Corinzia: a music notation editor and CLAP DAW (iced).
//!
//! `corinzia [file.project] [--view page|panorama] [--keys "n c d"]
//! [--screenshot out.png] [--size 1920x1080] [--export out.pdf|mid|musicxml|wav|wv|mp3] [--part N] [--chant N] [--demo N]`
//! (in `--keys`, `type:TEXT` and `enter` fill and submit an open popover)
//!
//! The score is engraved by the native engraver (corinzia-layout) and drawn
//! as vector geometry; playback runs through corinzia-audio.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod arrange;
mod browser;
mod cli;
mod command;
mod command_mix;
mod mcp;
mod demo;
mod dialogs;
mod dropdown;
pub(crate) use corinzia_editor as editor;
mod fader;
mod files;
mod keys;
mod midi_in;
mod mix;
mod motif_view;
mod navigator;
mod room_view;
mod drum_view;
mod panels;
mod playback;
mod prefs;
mod presets;
mod roll;
mod score_canvas;
mod score_view;
mod splitter;
#[cfg(target_os = "linux")]
mod wayland_dnd;
mod theme;

use app::*;
use iced::Size;
use cli::*;

/// Engraving on a thread of its own (the app; tests and screenshots
/// engrave in place, so what they check is on the pages at once).
static BACKGROUND_ENGRAVING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LIVE_AUDIO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The score's text font (serif) and its bold cut next to it (Foo.ttf /
/// Foo-Bold.ttf), from CORINZIA_TEXT_FONT (set by the dev shell and the
/// package wrapper). The engraver measures text with the fonts that draw
/// it; the returned bytes are for the window.
fn load_text_fonts() -> Vec<Vec<u8>> {
    // Else fonts/DejaVuSerif.ttf next to the executable (the Windows zip),
    // or in the app bundle's Resources (macOS: Contents/MacOS/corinzia).
    let beside = || {
        let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
        [dir.join("fonts"), dir.join("../Resources/fonts")].into_iter().map(|d| d.join("DejaVuSerif.ttf")).find(|p| p.is_file())
    };
    let Some(path) = std::env::var("CORINZIA_TEXT_FONT").ok().or_else(|| beside().map(|p| p.to_string_lossy().into_owned())) else { return vec![] };
    let bold = std::fs::read(path.replace(".ttf", "-Bold.ttf").replace(".otf", "-Bold.otf")).ok();
    let Ok(regular) = std::fs::read(&path) else { return vec![] };
    corinzia_layout::display::set_text_font(regular.clone(), bold.clone());
    std::iter::once(regular).chain(bold).collect()
}

/// `--do`, `--script` and `--stdin`: the commands in that order. A script
/// or `--do` stops at the first failure; standard input goes on.
fn run_scripted_in(app: &mut App, a: &cli::Args) -> bool {
    // A file that does not open is an error here, not the demo instead.
    if a.file.is_some() && app.doc.path.is_none() && app.editor.status.starts_with("Could not open") {
        let error = app.editor.status.trim_end_matches(" — showing the demo");
        println!("{}", serde_json::json!({"ok": false, "command": "open", "error": error}));
        return false;
    }
    let mut ok = app.run_commands(a.commands.clone(), true);
    if let (true, Some(path)) = (ok, &a.script) {
        match std::fs::read_to_string(path) {
            Ok(text) => ok = app.run_commands(text.lines().map(String::from), true),
            Err(e) => {
                eprintln!("--script {}: {e}", path.display());
                return false;
            }
        }
    }
    if ok && a.stdin {
        use std::io::BufRead;
        ok = app.run_commands(std::io::stdin().lock().lines().map_while(Result::ok), false);
    }
    ok
}

fn run_scripted(mut app: App, a: &cli::Args) -> bool {
    run_scripted_in(&mut app, a)
}

fn main() -> iced::Result {
    // The plugin scanner's child process: one bundle, its plugins as JSON.
    let raw: Vec<String> = std::env::args().collect();
    if raw.get(1).map(String::as_str) == Some("--scan-plugin") {
        match raw.get(2).map(|b| corinzia_audio::scan::bundle_json(std::path::Path::new(b))) {
            Some(Ok(json)) => {
                println!("{json}");
                std::process::exit(0);
            }
            Some(Err(e)) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
            None => std::process::exit(2),
        }
    }
    let a = args();
    if a.mcp {
        // An MCP server for AI agents on standard input and output.
        load_text_fonts();
        mcp::serve(App::from_args_keeping(&a));
        return Ok(());
    }
    let scripted = !a.commands.is_empty() || a.script.is_some() || a.stdin;
    if scripted && a.export.is_none() && a.screenshot.is_none() {
        // Headless: open, run the commands (one JSON line of answer each), exit.
        load_text_fonts();
        let ok = run_scripted(App::from_args_keeping(&a), &a);
        std::process::exit(if ok { 0 } else { 1 });
    }
    if let Some(out) = a.export.clone() {
        // Headless: open, apply scripted keys and commands, export, exit.
        load_text_fonts();
        let mut app = App::from_args_keeping(&a);
        if scripted && !run_scripted_in(&mut app, &a) {
            std::process::exit(1);
        }
        let Some(format) = files::format_of(&out) else {
            eprintln!("--export: use a .pdf, .mid, .musicxml, .wav, .wv (WavPack) or .mp3 file name");
            std::process::exit(2);
        };
        if format.is_audio() {
            let folder = app.doc.path.as_deref().and_then(|p| p.parent());
            let done = corinzia_audio::bounce::Bounce::new(&app.editor.project, app.editor.movement, app.playback.sample_rate, 1024, folder, out.clone()).and_then(|mut b| {
                for w in &b.warnings {
                    eprintln!("corinzia: {w}");
                }
                while !b.step(10.0) {}
                b.finish()
            });
            match done {
                Ok(s) => println!("exported {} ({:.1} s, {:.1} LUFS, true peak {:.1} dBTP)", out.display(), s.seconds, s.lufs, s.true_peak_db),
                Err(e) => {
                    eprintln!("export failed: {e}");
                    std::process::exit(1);
                }
            }
            return Ok(());
        }
        // A chant shown (--chant N): its pages.
        if let (Some(c), files::Format::Pdf) = (app.editor.shown_chant(), format) {
            if let Err(e) = std::fs::write(&out, files::chant_pdf(c)) {
                eprintln!("export failed: {e}");
                std::process::exit(1);
            }
            println!("exported {}", out.display());
            return Ok(());
        }
        match files::export_to(&app.editor.project, app.editor.movement, format, app.editor.transposed, &out) {
            Ok(()) => println!("exported {}", out.display()),
            Err(e) => {
                eprintln!("export failed: {e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    let mut app = iced::application(App::boot, App::update, App::view)
        .title(App::title)
        .subscription(App::subscription)
        .theme(|_: &App| theme::theme())
        .window_size(cli::args().size.map_or(Size::new(1280.0, 860.0), |(w, h)| Size::new(w, h)))
        .antialiasing(true)
        .font(corinzia_layout::font::FONT_DATA)
        .font(corinzia_layout::byz_font::BYZ_FONT_DATA);
    // The shipped text fonts, for the score's text in its chosen family.
    for face in corinzia_layout::display::TEXT_FAMILIES.iter().flat_map(|f| f.faces()).filter(|d| !d.is_empty()) {
        app = app.font(face);
    }
    LIVE_AUDIO.store(true, std::sync::atomic::Ordering::Relaxed);
    BACKGROUND_ENGRAVING.store(cli::args().screenshot.is_none(), std::sync::atomic::Ordering::Relaxed);
    for font in load_text_fonts() {
        app = app.font(font);
    }
    // A packaged interface font (fonts/DejaVuSans.ttf next to the
    // executable, as in the Windows zip) replaces the system's sans-serif.
    let ui_font = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("fonts")));
    if let Some(dir) = ui_font.filter(|d| d.join("DejaVuSans.ttf").is_file()) {
        for name in ["DejaVuSans.ttf", "DejaVuSans-Bold.ttf"] {
            if let Ok(bytes) = std::fs::read(dir.join(name)) {
                app = app.font(bytes);
            }
        }
        app = app.default_font(iced::Font::with_name("DejaVu Sans"));
    }
    app.run()
}
