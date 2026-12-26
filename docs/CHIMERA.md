# CHIMERA (the singing voice)

Corinzia's sung voices are to come from CHIMERA, a physical-modelling voice
synthesizer by Jameson Hodge: every sound is a simulated airway (lungs,
glottis, vocal tract, lips and nose), driven by articulatory gestures planned
from the lyrics. No recordings, no neural models. This page tracks the
upstream project alongside ours: the version we build against, what we use of
it, what changed upstream since, and how to move to a newer version.

**Status:** built in (crate `rust/corinzia-sing`): voices sing their lyrics in playback and audio export.

## Repositories

| | |
|---|---|
| Our fork | https://github.com/GitHuhl/chimera-vocal-synth: what Corinzia builds against, and where our fixes land first |
| Upstream | https://github.com/jamesondh/chimera-vocal-synth: the original; our fixes are offered here afterwards |
| Author | Jameson Hodge (GitHub: `jamesondh`) |
| Licence | MIT ("Copyright (c) 2026 Jameson Hodge"); compatible with our AGPL-3.0-or-later |
| Data it needs | CMU Pronouncing Dictionary (`public/data/cmudict.txt.gz`, BSD-style, `CMUDICT-LICENSE.txt`); Mandarin lexicon (`public/data/mandarin.txt.gz`, MIT, `MANDARIN-PINYIN-LICENSE.txt`) |
| Language | Rust (edition 2024); the engine crate depends on `libm` (pinned `=0.2.16`), `serde`, `serde_json`, `smallvec` |
| Activity | Very active: 438 commits from 2026-11-05 to 2026-11-30, several merges a day; many PRs written with coding agents |
| Contributing | `CONTRIBUTING.md` (one problem per PR, evidence in the PR, scope set by the README's "Vision & scope"); rules for code in `AGENTS.md` |

## Pinned version

| Field | Value |
|---|---|
| Commit | `c485e8a41a0cd94e20a3e6eae13338d3630537df` |
| Commit date | 2026-12-25 12:47 UTC (upstream `main`, after the 0.2.4 tag) |
| Workspace version | 0.2.4 (`Cargo.toml`) |
| Pinned on | 2026-12-26 |
| From | our fork (`GitHuhl/chimera-vocal-synth`), synced with upstream `main` at this commit: no changes of ours yet |
| How | a git dependency on the fork's `chimera` crate at that exact `rev` (not a branch) in `rust/corinzia-sing/Cargo.toml`, so a build never moves on its own |

When the pin moves, update this table and add a line to the review log below.

## Credit

Plainly, where Corinzia's licence is stated (README): "The singing voices
are made with CHIMERA, a voice synthesizer by Jameson Hodge, under the MIT
License", linked to the upstream repository. Its licence and the
dictionaries' licences ship in `assets/chimera/`.

## What we use

The engine crate only (`crates/chimera`): headless, no I/O, deterministic,
allocation-free while rendering, output independent of block size (its
`docs/rust-engine.md` contract). Not its web app, WASM bridge, CLI or plugin
(CLAP/VST3/AU) wrappers.

The API surface we depend on (pinned commit; `crates/chimera-cli/src/render.rs`
`notes()` is upstream's own example of it):

- `chimera::init()`: parse the embedded tables up front (never on the audio thread).
- `voice::human_voice::HumanVoice::new(rate, body, …)`, `set_source(&SourcePatch { f0, voiced, pressure, tension, .. })`, `schedule(&gestures)`, `render(&mut [f32])` (blocks of 128).
- `phonetics::sing::{plan_song, SungNote { midi, beats, syl }, SongOptions { body, bpm, t0, vibrato, .. }}`: a phrase of notes, each with its syllable, planned into gestures. With `bpm: 60.0`, `beats` are seconds, so our performed timeline (tempo, rubato, fermatas) maps straight on.
- `phonetics::syllables::{Syllable, lyrics_in, Lang}` and the language front ends (`english.rs` with the CMU dictionary, `turkish.rs`, `finnish.rs`, `spanish.rs`, `korean.rs`, `japanese.rs`, `russian.rs`, `mandarin.rs`): lyrics to syllables (IPA onset, nucleus, coda). `Lang` (English, Turkish, Finnish, Spanish) is how Latin script is read: each instrument's **Lyrics language** in Corinzia. `Syllable.melisma = Some(true)` carries the vowel on to further notes; the coda waits for the last.
- Bodies: `male`, `female`, `child` (`BodyMix`).

Anything else we start calling goes in this list.

## How Corinzia drives it

- **Lyrics:** each sung note's syllable comes from the lyrics the user typed
  under it; a note under a melisma line (or a slur from a syllable's note)
  carries the syllable on (`melisma`), a hyphen joins syllables of a word.
  Several verses: the verse the playback pass is on.
- **Body (vocal tract) by instrument:**

  | Instrument | Body |
  |---|---|
  | Boy soprano, Boys' choir, Children's choir, Treble (boy) | `child` |
  | Soprano, Mezzo-soprano, Alto, Contralto | `female` |
  | Countertenor, Tenor, Baritone, Bass | `male` |
  | Choir (SATB on shared staves) | per voice: the upper voices `female`, the lower `male` (a boys' or children's choir: `child` throughout) |
  | Voice (unspecified) | by range: `female` above middle C mostly, else `male` |

  Boy soprano and boys' choir always use the child tract. The catalogue has
  "Boy soprano", "Boys' choir" and "Children's choir" (`corinzia_sing::body_of`;
  tested in `corinzia-audio/tests/engine.rs`).
- **Cost:** at the pinned commit, upstream's CLI renders a 22.7 s hymn
  melody (16 notes, one voice) in 5.7 s (child), 6.0 s (female) and 7.4 s
  (male) on one core: 3 to 4 times faster than real time per voice.
- **Rendering:** each phrase (notes joined without a rest) is rendered when
  the playback plan is built, lines in parallel, and kept while its notes,
  syllables and timing are unchanged (about 20 minutes of sound kept); the
  audio thread only reads samples. A choir is three singers per line (a set
  section size: that many, up to four), each a few cents and milliseconds
  apart. A track with a program chosen keeps the built-in choir sound.
- **Data:** the CMU dictionary and the Mandarin lexicon are embedded from
  `assets/chimera/` (copied from upstream's `public/data/` at the pin; copy
  them again when the pin moves if they changed).
- **Nix:** the flake's `chimeraHashes` holds the hash of the pinned source
  (`nix hash path` of `git archive <rev>`); update it with the pin.

## Our changes (the fork)

Fixes and improvements we make to CHIMERA go to our fork first, so Corinzia
can use them at once without waiting on upstream review:

1. A branch in the fork per change, named `corinzia/<topic>` (for example
   `corinzia/melisma-final-consonant`), from the fork's `main`.
2. Follow upstream's rules for the code (`AGENTS.md`: the engine's contract,
   its tests and goldens), so the change can go upstream unchanged later.
3. A pull request into the fork's `main`; once merged there, move Corinzia's
   pin to the fork's new commit.
4. Later, offer it upstream: a pull request from the same branch to
   `jamesondh/chimera-vocal-synth`, written as its `CONTRIBUTING.md` asks.
5. Record each change below, with where it stands.

| Fork branch | What | Fork PR | Upstream PR | Upstream status |
|---|---|---|---|---|
| 2026-12-26 | `b2e681c` → `c485e8a` (31 commits; 0.2.4) | Fork synced with upstream. Airway keeps what unchanged geometry gives the solver between steps (#265: same samples, about 9–11 % less CPU); node geometry is now read-only from outside (we never wrote it). Turkish: long words split, stressed and voiced in linear time. Windows CLAP/VST3 plugin release and fixes: not used by us. No API we use changed. |
| 2026-12-23 | `ea1e935` → `b2e681c` (#226; 85 commits) | Fork synced with upstream. Spanish front end (rule-based, with a dialect setting; trills and taps): offered as a staff's lyrics language (default dialect). Mandarin speech and many Mandarin consonant/vowel fixes; English curly-apostrophe and quote handling in lyrics. Fixes that reach us: a plan over 4000 gestures is scheduled whole (its tail was dropped before, so long phrases could go silent partway), and long words are no longer planned in quadratic time. `SongOptions.lang` dropped upstream (we never set it). Plugin fixes: not used by us. No API we use changed; Corinzia builds unchanged. |
| | (none yet) | | | |

## Keeping the fork current

Bring upstream's new work into the fork's `main` on purpose, not
automatically (GitHub's "Sync fork", or `git fetch upstream && git merge
upstream/main` in a clone with `upstream` pointing at the original):

1. Before merging, list what is coming:
   `git log --oneline <fork main>..upstream/main -- crates/chimera`.
2. Merge, resolving any conflict with our changes in favour of keeping both.
3. Then follow "Updating Corinzia's pin" below.

## Updating Corinzia's pin

1. In a clone of the fork, list what changed in the engine since the pin:
   `git log --oneline <pinned>..origin/main -- crates/chimera`
   and the API we use: `git diff <pinned>..origin/main -- crates/chimera/src/voice crates/chimera/src/phonetics/sing.rs crates/chimera/src/phonetics/syllables.rs crates/chimera/src/lib.rs`.
2. Read upstream's own notes for the range: merged PR titles, `docs/architecture.md`,
   `docs/language-front-ends.md`, `docs/rust-engine.md`.
3. Move the `rev` in `rust/corinzia-sing/Cargo.toml` to the fork's commit,
   and the hash in `flake.nix` (`chimeraHashes`); copy `public/data/` files
   that changed into `assets/chimera/`; build; run our tests (they render a
   short SATB excerpt and check pitch, timing and that every syllable sounds).
4. Listen to the reference excerpt before and after; note what changed.
5. Update "Pinned version" and add a line to the review log.

Move the pin on purpose, not on every upstream merge: when one of our fixes
lands in the fork, when an upstream change we want lands, or about monthly.

## Review log

What we read upstream, and what it means for us. Newest first.

| Date | Upstream range | Notes |
|---|---|---|
| 2026-12-09 | `3bcba2f` → `ea1e935` (#225; 42 commits) | Fork synced with upstream. Finnish front end (`Lang::Fi`): now offered as a staff's lyrics language, with Turkish (there before, never offered). English: regular suffixes stripped before the letter-to-sound fallback, so inflected words missing from the dictionary read better. Sung vibrato depth reaches a held note (`Engine::set_sung_vibrato`; live playing, not used by us). Scored pitch glide settable (`score_glide`, at least 30 ms; the default is the 30 ms we had), pitch-bend glide, and the plugin's mouth parameters: live playing and the plugin, not used by us. No API we use changed. |
| 2026-12-01 | `3bcba2f` | Built in (`corinzia-sing`). The model's level varies with body and pitch (a male tract about 6 dB over a female one here), so each phrase is normalised to one RMS before its dynamics. |
| 2026-12-01 | start → `3bcba2f` (#195) | Fork made at this commit. First read. Engine API as listed above. Bodies male/female/child. Lyric front ends: English, Turkish, Korean, Japanese (kana), Russian, Mandarin. Not built upstream yet (and not needed by us): two-mass vocal folds, sung Mandarin tones, kanji. Plugin marked "early". |

## Talking to the author

We intend to contact Jameson Hodge about Corinzia's use of CHIMERA. Things to
raise, when we do:

- That Corinzia builds the engine crate into a notation program (AGPL), with
  credit in the About box and the docs; ask how he would like it credited.
- Whether he would publish the `chimera` crate on crates.io, or tag engine
  releases, so we can pin versions rather than commits.
- Which parts of the engine API he considers stable (`HumanVoice`,
  `plan_song`, `Syllable`), and whether he would take a small "render a
  score's phrase" entry point.
- Fixes and improvements we make while integrating, offered upstream as PRs
  following his `CONTRIBUTING.md`.

Channels: GitHub issues and pull requests on the repository; his commits
carry a contact address.

| Date | Who | What |
|---|---|---|
| | | (no contact yet) |
