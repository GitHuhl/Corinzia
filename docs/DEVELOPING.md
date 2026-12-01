# Developing Corinzia

Corinzia is written in Rust. The score is engraved by its own engraver
(Bravura/SMuFL, and Neanes/SBMuFL for Byzantine chant) and drawn on the GPU
with iced; playback hosts CLAP and VST3 instruments in a lock-free realtime
engine, rendering instruments in parallel on every core, that outputs
through PipeWire (WASAPI on Windows).

The design is described in [ARCHITECTURE.md](ARCHITECTURE.md); how
Corinzia compares with DAWproject, in [DAW-PARITY.md](DAW-PARITY.md).
How ready it is to publish scores, against the professional notation
editors and MuseScore, is in [NOTATION-PARITY.md](NOTATION-PARITY.md).
The singing voice comes from CHIMERA, built from our fork of it; the
version pinned, our changes to it and how to update are in
[CHIMERA.md](CHIMERA.md).

## Run, build & test (Nix only)

```sh
nix run                                       # the app (a demo score)
nix run . -- score.project                    # open a project
nix build                                     # sandboxed build running every test
nix build .#appimage                          # the portable AppImage (x86-64)
nix build .#windows                           # the Windows zip (cross-compiled)
nix build .#release                           # both: result/ holds the AppImage and the zip

nix develop                                   # pinned nixos-26.05 toolchain
cd rust && cargo test --workspace             # all crates
cargo run -p corinzia-app                     # the app from source
scripts/screenshot.sh out.png --keys "n c d e" # headless screenshot (Xvfb + lavapipe)
```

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
| `rust/corinzia-export` | MIDI and MusicXML writers |
| `rust/corinzia-score` | exact fractions, note values, the engraver's input types |
| `assets/fonts/bravura` | Bravura (SIL OFL) and its SMuFL metadata |
| `assets/fonts/neanes` | Neanes (SIL OFL), a Byzantine notation font, and its SBMuFL metadata |
| `scripts/` | headless screenshots, a private PipeWire session for the live audio test |
