# Developing Corinzia

Corinzia is written in Rust. The score is engraved by its own engraver
(Bravura/SMuFL, and Neanes/SBMuFL for Byzantine chant) and drawn on the GPU
with iced; playback hosts CLAP and VST3 instruments in a lock-free realtime
engine, rendering instruments in parallel on every core, that outputs
through PipeWire (WASAPI on Windows, CoreAudio on macOS).

The design is described in [ARCHITECTURE.md](ARCHITECTURE.md); how
Corinzia compares with DAWproject, in [DAW-PARITY.md](DAW-PARITY.md).
How ready it is to publish scores, against the professional notation
editors and MuseScore, is in [NOTATION-PARITY.md](NOTATION-PARITY.md).
Which of the engraver's rules are ported from LilyPond's source, and which
are still measured or our own, is charted in
[ENGRAVING-SOURCES.md](ENGRAVING-SOURCES.md).
The singing voice comes from CHIMERA, built from our fork of it; the
version pinned, our changes to it and how to update are in
[CHIMERA.md](CHIMERA.md).

## Run, build & test (Nix only)

Nix is the only supported build environment: build, run and test only
through it (`nix build`, `nix run`, or cargo inside `nix develop`),
never with a toolchain from outside it.

```sh
nix run                                       # the app (a demo score)
nix run . -- score.project                    # open a project
nix build                                     # sandboxed build of the app (no tests)
nix flake check                               # every test, sandboxed (CI runs it on PRs)
nix build .#appimage                          # the portable AppImage (x86-64)
nix build .#windows                           # the Windows zip (cross-compiled)
nix build .#release                           # both: result/ holds the AppImage and the zip
```

macOS is not built with Nix: the release workflow builds it on a macOS
runner with Cargo (`cargo build --release -p corinzia-app --features
portable`) and packs `Corinzia.app`.

```sh

nix develop                                   # pinned nixos-26.05 toolchain
cd rust && cargo test --workspace             # all crates
cargo run -p corinzia-app                     # the app from source
scripts/screenshot.sh out.png --keys "n c d e" # headless screenshot (Xvfb + lavapipe)
```

The piano roll is set aside while it is reworked: releases cannot open
it, but its code is still built and tested. To try it, build with the
`piano-roll` feature (`cargo run -p corinzia-app --features piano-roll`)
and double-click an instrument track's lane in the arrange view.

The README's screenshots are remade by `scripts/readme-screenshots.sh`
(headless at 1920x1080, with a private PipeWire session), from public-domain scores in
the music21 corpus and the demo project.

The built-in strings' intonation and level tables are made by ignored
tests, rerun when the physical model or its bowing changes:

```bash
cargo test --release -p corinzia-ensemble make_tuning_table -- --ignored
```

```bash
cargo test --release -p corinzia-ensemble make_level_table -- --ignored
```

## Layout

| Path | What |
|---|---|
| `rust/corinzia-app` | the application (iced): score canvas, editor, panels, playback, Mix tab, files |
| `rust/corinzia-byz` | Byzantine chant (Chrysanthine notation): neumes, modes, scales in moria, the melody a chant spells |
| `rust/corinzia-edit` | pure editing operations: note input, ranges, structure, popover parsing, pitch and interval names |
| `rust/corinzia-model` | project model and `.project` storage (SQLite, `../schema/project.sql`) |
| `rust/corinzia-layout` | the engraver: display lists, page layout, PDF |
| `rust/corinzia-perform` | performance: repeats, ties, ornaments, dynamics; tempo maps; export documents |
| `rust/corinzia-audio` | CLAP and VST3 host, plugin editors, realtime engine, PipeWire output |
| `rust/corinzia-ensemble` | Corinzia Ensemble, the built-in instruments and effects (CLAP) |
| `rust/corinzia-export` | MIDI, MusicXML and LilyPond writers |
| `rust/corinzia-score` | exact fractions, note values, the engraver's input types |
| `assets/fonts/bravura` | Bravura (SIL OFL) and its SMuFL metadata |
| `assets/fonts/neanes` | Neanes (SIL OFL), a Byzantine notation font, and its SBMuFL metadata |
| `scripts/` | headless screenshots, a private PipeWire session for the live audio test |


## Planned: one metrics source for every font

Not yet built (noted 2026-12-03). The goal: anyone can bring their own
music or text font and it lays out correctly, with no corrective work for
that font.

The engraver already reads each built-in music font's SMuFL metadata
(glyph boxes, anchors, engraving defaults), falling back to Bravura's for
missing keys and to boxes measured from the outlines when a font has no
metadata (`corinzia-layout/src/font.rs`). The placement problems fixed so
far came from places that bypassed those metrics: icons drawn as text on a
baseline, a guessed text baseline (`score_view::draw_text`, 0.4 of the
size), and offsets tuned by eye for one font.

1. **One source of metrics.** Every placement, the app's panels included,
   comes from the font in use: music glyphs from their metadata or
   outlines, text from the text font's real ascent, descent and advance
   widths (read with `ttf-parser`), never a constant tuned on one font.
   Audit the engraver for remaining hand-tuned offsets.
2. **Anchors, not only boxes.** Boxes cannot give stem attachment points,
   accidental cut-outs or optical centres; those come from the font's
   metadata. A font without them is measured where possible, and the app
   says plainly what it is missing (for example "no stem anchors: stems
   placed by the notehead's box").
3. **A conformance test for every font.** Engrave a test sheet in each
   font and assert what can be checked by machine: stems meet noteheads,
   accidentals do not collide, icons stay inside their buttons, letters
   sit centred in rehearsal-mark boxes. A font that breaks a rule fails
   a test instead of being caught by eye.

## Planned: CC lanes in the score

Not yet built (brainstormed 2026-12-04). The model has them already:
`AutoTarget::Cc { track, cc }` (and pitch bend), drawn today in the Mix
tab's arrange view; dynamics can drive CC1 or CC11 (`Track::dynamics_cc`).
The open question is how they look and behave in a notation editor.

* **Score time is not linear.** A lane is drawn through the engraver's
  columns (each knows its beat), so its curve stretches with the spacing
  and breaks at each system's end.
* **Where:** first in Panorama view (one long system: a collapsible,
  screen-only lane under each staff); then in Page view as a band under
  the selected staff only, overlaid in the gap below it without reflowing
  the page. Never printed or exported.
* **Writing them:** a popover over the selection ("cc1 40 → 90",
  "cc11 swell"); a pencil, line and curve tools in the lane, snapping to
  the Auto grid; recording a controller (the mod wheel) while playing.
* **The real decision, absolute or relative to the dynamics:** the
  dynamics draw a faint baseline in the CC1/CC11 lane and hand-drawn
  points are offsets on it, so changing a p to mf later still works;
  other controllers (vibrato, brightness) absolute.
* **Smaller questions:** lanes belong to tracks (a doubling player has one
  per instrument; a grand staff shares one); CC64 is the pedal markings
  (one thing, edited from either side, not a second copy); controllers by
  name for the usual sample-library ones (1 Dynamics, 11 Expression,
  21 Vibrato, 64 Pedal), with presets from the expression maps.
* **Order:** Panorama lanes on the same data as the Mix tab; the
  relative-to-dynamics baseline; the Page view lane and the popover;
  recording from a controller.

