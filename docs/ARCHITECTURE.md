# Corinzia architecture

Corinzia is a music notation editor and CLAP/VST3 DAW for Linux, written in Rust.
One process, one window (iced on wgpu), one project file (SQLite).

## 1. Crates and threads

```
rust/
  corinzia-app       the application: UI, playback glue, files
  corinzia-editor    the editing session: selection, undo, every edit of a project (no UI)
  corinzia-edit      pure editing operations (note input, ranges, structure, names)
  corinzia-model     project model + .project storage
  corinzia-byz       Byzantine chant: neumes, modes, scales in moria, the melody
  corinzia-layout    the engraver: display lists, pages, PDF (Western and Byzantine)
  corinzia-perform   the performance of a movement; tempo maps; export documents
  corinzia-audio     CLAP and VST3 host, plugin editors, realtime engine, PipeWire output
  corinzia-ensemble  Corinzia Ensemble, the built-in instruments and effects (CLAP)
  corinzia-export    MIDI, MusicXML and LilyPond writers
  corinzia-import    MusicXML (.musicxml, .xml, compressed .mxl) and LilyPond (.ly) readers
  corinzia-score     fractions, note values, the engraver's input types
```

| Thread | Does | Never |
|---|---|---|
| UI (iced) | editing, engraving (milliseconds), plan building, plugin main-thread calls, plugin editors | blocks on audio |
| Audio (PipeWire's RT thread; WASAPI's on Windows) | `Engine::process`: notes, plugins, mixing | allocates, locks, touches the model |
| Worker (iced executor) | autosave, file dialogs | — |

Engraving runs on the UI thread because it is fast: the demo score engraves
in about 3 ms in a release build. Every edit re-engraves the movement.

## 2. Model (`corinzia-model`)

* A `Project` owns:
  * players with their instruments (name, abbreviation, clef, track);
  * DAW tracks (instrument plugin node, MIDI channel, gain, pan, mute, solo);
  * the audio graph (nodes, edges, plugin state chunks);
  * movements.
* A `Movement` holds:
  * maps: tempo, meter, key;
  * structure: barlines, repeat endings, rehearsal marks;
  * per player, a `Lane`: instrument changes, clef changes, text, chord
    symbols, and up to four voices.
* A voice's events are `Arc<Vec<Event>>`. An event is a note, chord or rest:
  start and duration as exact whole-note fractions, heads (pitch, tie,
  velocity), articulation bits, dynamic, span bits (slurs, hairpins) and
  lyrics (verse, syllable, hyphen, extender).
* A voice also lists its tuplets: `actual` in the time of `normal` over a
  span (3:2, 5:4, 2:3), nestable. Events inside keep their sounding
  durations; the engraver writes them `actual/normal` longer. Edits keep
  the list in step: a tuplet goes when an event crosses its edge, moves
  with inserted or deleted bars, and travels with copy, paste and Alt+arrow
  moves.
* A meter may be a pickup: a short first bar, written in the following
  meter and numbered 0.
* Navigation marks: segno and coda signs at the start of their bar; To
  Coda, Fine and D.C./D.S. (to the end, al Fine, al Coda) at the end of
  theirs. They move with inserted and deleted bars.
* Each lane has lines: octave lines (8va, 8vb, 15ma, 15mb) and the sustain
  pedal over a span. Notes stay at sounding pitch; the engraver writes
  them octaves away under an octave line.
* An event may carry grace notes (single notes or chords, a written value
  and an optional slash). They belong to the note they precede, take no
  time in the score, and play on the beat, taking a 32nd each (a 64th
  slashed, at most half the note) from the note.
* Every object has a persistent element id. The id is used in the file, in
  the engraving (hit testing) and in playback (highlighting).
* **The instrument catalogue** (`catalog.rs`) says what each kind of
  instrument is, in one table: its family (brackets), the name,
  abbreviation, clef and transposition it is added with, the General MIDI
  program the built-in instruments play, whether strings may play as a
  section (and a section's usual size: `section_size`), its players'
  timing feel, and the drum map or tablature tuning it starts with. Each
  `Instrument` remembers its `kind` and how many `players` play it (none:
  as the score suggests, a section of the usual size for bowed strings in
  an orchestral score; 1: one player; n: a section of n, set in the
  Players card), fixed when it is added or imported, so renaming a staff
  changes none of this. A name is read once
  (`catalog::infer`): an exact alias first ("fl", "Horn in F"), else the
  most specific kind whose words it contains ("Flauto 2", "Violins I").
  Projects saved before kinds find theirs from their names when opened.
* `notation::score` converts a movement into the engraver's input
  (`corinzia_score::score::Score`), at concert pitch. `notation::score_as`
  can instead give a transposed score:
  * Music is stored at concert pitch. Each instrument has a transposition,
    an interval of steps and semitones (written minus sounding).
  * The transposed score writes each transposing instrument's notes and
    chord symbols at that interval.
  * Its key moves round the circle of fifths. It is kept within seven
    accidentals, so C♯ major for a B♭ instrument becomes E♭ major.
  * In the transposed view, typed letters are written pitches. Playback
    and MIDI stay at concert pitch; PDF follows the view; MusicXML is
    written as MusicXML expects (written pitch with `<transpose>`).

**Storage** (`store.rs`, `schema/project.sql`):

* lanes are keyed by their position in the movement (a player may have
  several: a piano's two staves), and so are their clefs, text, chord
  symbols and lines;

* one SQLite file per project;
* voice content is stored as JSONB in chunks of four whole notes;
* structure marks, clefs, text and chord symbols go in one JSONB column per
  movement;
* plugin state chunks have their own table, and a hash skips rewriting
  unchanged state;
* instruments' kinds, drum maps and tunings are settings (JSON by
  instrument id);
* the motif bank is a setting too (JSON, serde).

`save` upserts every row and deletes rows that no longer exist.

**The motif bank** (`motif.rs`): `Project::motifs` holds passages of one
staff the user chose, each a `Motif`: its notes relative to its start
(spelling, length, voice, articulations, dynamic), where it came from
(movement, staff, player, instrument and kind, passage, bars) and the key,
meter and tempo there; then what the user says it is: `roles` (melody,
countermelody, bass, inner voice, pad, accompaniment, arpeggio, ostinato,
riff, hook, call, response, fill, groove, pedal, intro, cadence,
transition), free `tags` and a `comment`. `motif::analyse` reads off the
facts: range, voice range and register, texture, the top line's contour
(Parsons code) and shape, steps, leaps and repeats, density, syncopation
and dotted rhythms, the onsets on a sixteenth grid, pitch classes and the
top line's scale degrees in the key, open or closed ending, notes outside
the key, internal repetition, articulation and dynamics. It guesses no
roles: the user chooses the passage and says what it is. In the app,
`corinzia-editor`'s `motifs.rs` takes a motif from the selection and keeps the bank
(undoable), the Motif card (`dialogs/motif.rs`) names and tags it, and
`motif_view.rs` draws the bank (the Motifs side-panel page and the
Explore tab). The Explore tab plays along with a performer from the bank
(see "Playing along" in section 5).

## 3. Editing (`corinzia-edit`, `corinzia-editor`)

* `corinzia-edit` holds the pure functions. Each takes a voice's events (or
  a movement) and returns the new state.
* **Note input** uses the overwrite model. A new event occupies
  `[pos, pos + duration)`: what it covers is removed, and what it partly
  covers is truncated. Voice 1 stays contiguous, because remainders and
  gaps become rests. Voices 2–4 may have holes.
* **Pitches** follow the key. The octave is the one nearest the previous
  note.
* **Ranges** support erase, slice, paste, transpose and spanners. A passage
  is the notes *starting* in `[from, to)`.
* **Selections** change rhythm and position: a new duration lays the
  selected events end to end (longer overwrites what follows, shorter
  leaves rests), and Alt+arrows move them by the rhythmic grid. Rests left
  behind join within each bar, never across a barline or tuplet edge.
* **Tuplets** (`tuplets.rs`): the `;` popover takes "3", "5", "5:4", "7:8"
  or "2" (duplet). In note input it starts tuplet input: each note goes into
  the tuplet at the caret, a new one starting when it fills, until `:`.
  On a selected note it makes a tuplet in that note's value, the note
  first.
* **Grace notes**: `/` (slashed) or `?` (plain) in note input; letters then
  add grace notes before the note at the caret, and the main note typed
  next keeps them. Backspace removes the last one; a selected grace note
  transposes or deletes alone.
* **Structure** covers:
  * popover parsing: key ("Eb", "f#" minor), time, clef, barline, tempo
    ("Allegro 132", "q=96"), endings ("1, 2"), ornaments, chord symbols
    ("F#m7b5/E" is written F♯m7♭5/E);
  * insertion and deletion of bars. Map entries at 0 stay; a barline at the
    cut closes the gap; endings are clipped.
* **Filters** (`select.rs`): a query of a few words (notes by default, or
  rests, dynamics, lyrics, chord symbols, text; for notes: top/bottom of
  chords, chords, voice, pitch, above/below a pitch, articulations, tied)
  is matched over staves and a time span, giving element ids as the
  engraving tags them. The editor keeps them as a third kind of selection,
  `picked`, which Delete, articulations, dynamics, accidentals and
  transposition apply to element by element.
* **`Editor`** (in the app, UI-independent and unit-tested) holds:
  * the caret, input state, selection or passage, clipboard and popover
    targets;
  * undo. Each action snapshots the project, which is cheap because voices
    are `Arc`-shared. Slider drags merge into one step.
  * the movement shown, with new (same staves, opening key, meter and
    tempo), rename and delete as undoable steps;
  * two counters. `revision` moves on every change; `music_revision` moves
    only when the music changes. The app re-engraves and rebuilds the
    playback plan on `music_revision`, so mixer edits do neither.

## 4. Engraving (`corinzia-layout`)

**Output.** The engraver produces a renderer-independent **display list**
in staff spaces, y pointing down. It contains:
* SMuFL glyphs (Bravura), text, lines, beam quads and tie crescents, each
  tagged with an element id;
* staff geometry and a time→x column map, both tagged with their system.

The app's canvas, the PDF writer (`pdf.rs`, glyph and text outlines with no
fonts embedded) and the tiny-skia previews in the tests all draw the same
list.

**Code.** `layout/mod.rs` holds the options, the data the engraver's
modules share (measures, notes, spanners) and the `Engraver`'s core: its
construction, the order things are drawn in, and the skylines. The rest is
one module per concern:
* `music`: clefs and keys, measures, events split at barlines into notes;
* `spacing`: horizontal spacing and justification;
* `staff`: staff lines, clefs, keys, times, barlines, names, brackets;
* `notes`: heads, stems, flags, rests, graces, tablature, accidentals, dots;
* `beams`: beam groups, and drawing beams placed by `beam.rs`;
* `ties`: ties;
* `scripts`: articulations, ornaments, fermatas and fingering;
* `spanners`: slurs, placed by `slur.rs`, and the spanners of a system;
* `tuplets`: tuplet brackets and numbers;
* `dynamics`: dynamics and hairpins;
* `text`: octave and pedal lines, text, chord symbols, lyrics, tempo marks
  and endings;
* `pages`: line breaking and systems on pages.

**Spacing** follows LilyPond's model and defaults, on rhythmic columns
shared by all staves:
* The movement's *common shortest duration* is the shortest note most bars
  have, capped at a dotted eighth (`base-shortest-duration`).
* A note of that duration gets 2 increments of 1.2 spaces
  (`shortest-duration-space`, `spacing-increment`); each doubling of
  duration adds one increment.
* As in LilyPond, the distance runs from the left note's head: one increment
  is replaced by the head's width. The head widths are LilyPond's, so bars
  are as wide as LilyPond's, though the heads are drawn in Bravura.
* Optical corrections:
  * facing stems (up, then down) get room in proportion to their overlap,
    and lose it the other way round;
  * stems in the same direction gain or lose a quarter space for a leap of a
    third or more;
  * stems next to barlines are corrected by how much of the stem lies inside
    the staff;
  * a bar holding a single note gets an extra space before it.
* Minimum distances keep accidentals, dots and flags apart.
* Lyric syllables and chord symbols also widen columns, so they never
  collide horizontally.

`tests/lilypond.rs` checks this against LilyPond itself. It writes each
test score as a `.ly` file, has LilyPond report every notehead and rest
position (`-dbackend=null`), and compares the gaps. The current corpus has
106 gaps, with a mean error of 0.4 % and a worst case of 7.3 %.

**Notes.**
* Notes are split at barlines into tied, notatable values.
* Stems follow the furthest-head rule, or the voice in polyphony.
* Seconds in chords are offset. Accidentals follow key and bar, and stack
  in columns.
* Beams are grouped with LilyPond's defaults: one beam per beat (dotted
  quarters in compound meters). Groups of only eighths span half a bar in
  4/4 and the whole bar in 3/4; 5/8, 7/8 and 8/8 group 3+2, 2+2+3 and
  3+3+2. A meter may carry its own groups (`Meter::beams`, in 1/den). By
  hand (event span bits): a beam breaks before a note, joins into it (its
  whole beat group with it), or leaves it flagged.
* Beams are placed as in LilyPond's quanting:
  * ideal stem ends (LilyPond's beamed stem lengths) are fitted by least
    squares;
  * the slope is damped (0.6·tanh), and further for concave groups;
  * the best allowed position wins, scored on stem length and slope. Allowed
    positions put the beam centre on a staff line or 0.19 off it.
  Stems match LilyPond's in direction everywhere in the test corpus. Their
  lengths are within 0.15 spaces on average.
* Also drawn: ledger lines, dots, flags, secondary beams and hooks, rests
  and whole-bar rests.
* Rests are split by the meter: each piece starts on a multiple of its own
  length and none hides a beat (no half rest on beat 2 of 4/4); dotted
  rests fill whole dotted beats.
* Tuplets: their notes are written by the ratio, and beams break at their
  edges (LilyPond beams 4/4 triplet eighths in threes). One beam over a
  whole tuplet carries just the number, following the beam; otherwise a
  bracket with the number in a gap. Spacing uses sounding time, and
  matches LilyPond's for triplets, quintuplets and sextuplets.
* Bar numbers start every system but the first.
* A staff's key shift (a transposing instrument in the transposed score)
  can change at an instrument change: it takes effect at the next bar,
  where the staff's new key signature is drawn.
* Parts (`Options::multirest`): runs of bars where nothing sounds or
  changes become one bar with an H-bar and its count, as LilyPond's
  compressed multi-measure rests; a run breaks at key, time, tempo,
  rehearsal marks, barlines, endings, jumps, clef changes, text and lines.
  `notation::part_score` gives a player's staves as written, named in the
  header.
* Octave lines: the SMuFL sign, a dashed line to the last note and a hook
  at the end, above (8va, 15ma) or below (8vb, 15mb). The pedal: Ped.
  under its first note and the release sign at its end (before the
  barline when it ends a bar).
* Segno and coda signs sit over their barline above the top staff; To
  Coda (with a small coda sign), Fine and the jumps in italics end at
  theirs, all stacked against the skyline.
* Staves of one instrument family next to each other (woodwinds, brass,
  percussion, voices, strings; from the instruments' kinds) share a bracket
  with serifs, as LilyPond's StaffGroup, and their barlines run through.
* Fingering (SMuFL digits) sits just above the note, or above its stem
  tip, stacked for a chord; bowings stack above the staff with fermatas
  and ornaments.
* Grace notes are drawn at LilyPond's grace size (0.707) left of their
  note and its accidentals, with their own accidentals and ledger lines,
  stems up in voices 1 and 3, a flag or a beam over a group, and the
  acciaccatura's slash; the spacing keeps room for them, and compression
  never squeezes them into the note before. Slurs encompass the graces
  inside them; graces on a beat end an automatic beam.
* Articulations follow LilyPond's Script settings: on the head side,
  stacked by script-priority, padding 0.2 from the note; staccato,
  staccatissimo, tenuto and marcato quantized into spaces; accents clear of
  the staff by staff-padding 0.25. Fermatas, trills, turns, mordents and
  bowings stack above in script-priority order (fermata padding 0.4).
* Chord dots follow LilyPond's dot configuration: one per head, each in a
  space, shifted up or down at the least cost when two would meet.
* Tuplet brackets follow `tuplet-bracket.cc`: the side most stems point to,
  sloped by the outer notes (at most 0.5), padding 1.1 from every column,
  staff-padding 0.25, level ones kept off staff lines, the number centred
  on the bracket.

**Marks around the staff.** Each staff has a skyline: the boxes of
everything drawn so far. Outer marks are placed against it from the staff
outwards, stacking instead of colliding, in this order:
* tuplets;
* fermatas and ornaments;
* technique text;
* chord symbols, on a common baseline above the staff, with SMuFL chord
  accidentals and qualities;
* hairpins with their dynamics, on a shared baseline;
* expression text;
* lyrics: one line per verse, with syllables centred under their notes,
  hyphens centred in the gaps and extenders through melismas;
* on the top staff: volta brackets, rehearsal marks and tempo marks.

Items that join staves (barlines) belong to no staff's skyline.

**Vertical spacing** follows LilyPond's `staff-staff-spacing`:
* Staves are 9 spaces apart (`basic-distance`).
* They move apart only where one staff's music would come within 1 space
  (`padding`) of the next staff's music.
* The two staves' skylines are compared box by box where they overlap
  horizontally. A system is engraved, measured and, if needed, engraved
  again with the new distances.
* The spacing test matches LilyPond's staff distances to within 0.1 space.

**Pages.**
* System breaks follow LilyPond's optimal breaker. A dynamic program over
  bar boundaries minimises, over all lines, each line's force squared plus a
  fixed per-line cost. Force is the room a line must gain or give up,
  divided by its stretchability.
* Lines may be compressed as well as stretched.
* Justification shares the room out by each spring's stretchability, as
  LilyPond does. Every line is justified, the last one included (LilyPond's
  `ragged-last = ##f`).
* `tests/lilypond.rs` also checks justified lines and system breaks against
  LilyPond. The breaks match at 23 of 30 line widths.
* Ties and endings that cross a break are split.
* Systems are spaced on pages by LilyPond's flexible vertical spacing,
  between the middle lines of the nearest staves: `top-system-spacing`
  (6, padding 1), `system-system-spacing` (12, at least 8, padding 1 between
  the two systems' skylines, stretchability 60), `last-bottom-spacing`
  (1, padding 1, stretchability 30), and below the title block padding 0.5.
  The layout's system gap is the padding between systems.
* Page breaks follow LilyPond's optimal page breaker: each page costs the
  square of the force that fills it (stretched or squeezed towards the
  minima), the last page only if squeezed, and the cheapest set wins. Every
  page but the last is filled to its bottom margin (`ragged-bottom = ##f`,
  `ragged-last-bottom = ##t`).
* Pages are by default A4
  (132.3 × 187.1 staff spaces at an 18 pt staff), with the title block on
  page 1: title, subtitle, the movement's title; the instrument and the
  lyricist flush left; the composer and the arranger flush right. The
  copyright goes at the foot of the first page; page numbers in the outer
  corners from page 2, with a part's instrument as the running header.
* The project's `Layout` (one for the full score, one for the parts) gives
  the page in millimetres, the staff size (so staff spaces in mm and
  points per space for the PDF), margins, note spacing, staff and system
  distances, bars per system and page numbers (`files::page_setup`).
* Breaks by hand (`Movement::breaks`, at bar starts, for the full score or
  one player's part): the breaker ends a system there and a page break
  starts a new page; with bars per system set, systems hold that many bars
  between them. Multi-bar rests do not run across a break.

**Text** is measured with the font that draws it (`set_text_font`; the app
uses DejaVu Serif). The test notation (`notation.rs`, LilyPond-like) builds
scores for the engraving tests.

## 4a. Byzantine chant (`corinzia-byz`, `corinzia-layout::byz`)

Chrysanthine notation is a second notation, not a staff. `corinzia-byz`
holds the model: a `Chant` is a mode signature (`ModeKey`: the mode, its
base note and genus) and a line of elements (neumes, martyriae, breaks).
A neume is a quantity sign (steps from the note before; some sing two
notes), with an optional time sign, fthora and syllable. Scales are in the
72 moria of the 1881 Patriarchal Commission; `Chant::sing` reads the chant
as a singer does and returns each note's time, register and pitch, and
anything that does not add up (a martyria naming another note, a gorgon too
early). Neume values follow Neanes.

`corinzia-layout::byz` engraves a chant with Neanes, an SBMuFL font
(`assets/fonts/neanes`): marks go on neumes by the font's anchors (the base
glyph's anchor minus the mark's), martyriae pair a note with its root sign
for the genus and register, and lines are filled greedily and justified,
with syllables centred under their neumes, hyphens and extenders.
Display-list glyphs with the `BYZ` bit are drawn from Neanes by every
renderer; at scale 1 an em is 4 staff spaces in both fonts.

In the app, `Project::chants` holds the chants (saved as JSON in the `setting` table) and the
editor's `chant` names the one shown in place of the movement, with a caret
between its elements (`corinzia-editor`'s `chant.rs`; every change one undo step).
`app/chant.rs` maps keys and clicks to it; the Notes panel becomes a neume
palette, and PDF export prints the chant shown.

## 4b. Import (`corinzia-import`)

`corinzia_import::musicxml` reads a `score-partwise` file (plain or `.mxl`)
into a new project with one movement:
* Each part becomes a player, an instrument and a track; each of its staves
  becomes a lane. A piano's left hand starts with a clef change at bar 1.
* Notes, rests, chords (cross-staff ones split between the staves), ties
  and voices come across. MusicXML voices are renumbered 1–4 per staff, and
  voice 1 is filled with rests where it is silent.
* Also imported:
  * keys, time signatures, clefs and tempo marks;
  * dynamics, hairpins, slurs, articulations and ornaments;
  * lyrics, chord symbols and expression text;
  * barlines, repeats, voltas and rehearsal marks.
* A pickup bar is padded with rests to a full bar.
* Grace and cue notes are skipped for now.

Every example score in the W3C MusicXML repository imports and engraves
(`CORINZIA_MUSICXML_DIR=… cargo test -p corinzia-import`).

`corinzia_import::lilypond_str` reads a `.ly` file straight into a project
(no other format between). It lexes the file, expands top-level variables,
and walks contexts (staves, piano and grand staves, groups, voices, lyrics,
chord names) and music (`\relative`, `\fixed`, `\transpose`, chords,
tuplets, graces, repeats and alternatives, post-events), then hands the
staves to the same assembly as the MusicXML reader (`add_part`,
`finish_staff` with voices kept in order, `finish_movement`). Scheme and
layout settings are passed over. The LilyPond popover uses it for typed
music.

**The round trip** (`tests/lilypond_round_trip.rs`): the MusicXML test
file, the demo pieces, the stress score and the engraving corpus are
written as LilyPond by the export, read back, and must come back the same
music: notes as they sound (tied pieces joined), marks, dynamics,
hairpins, lyrics, graces, fingering, slurs, tuplets, clefs, texts, chord
symbols, lines, keys, meters, tempi, barlines, endings, navigation and
rehearsal marks.

## 5. Performance (`corinzia-perform`)

* **Playback order** follows a performer's path. An end repeat jumps back
  to the start repeat (or the beginning) until its passes are done. An
  ending not marked for the current pass is skipped. A repeat with endings
  takes as many passes as its highest ending number; without endings, two.
  At a D.C. or D.S. the music goes back to the start or the segno and is
  played straight through, repeats not taken and only the last ending of
  each set, to Fine, or to To Coda and on from the coda sign.
* **Notes:**
  * grace notes play on the beat, taking their time from the note;
  * a note let go while the player's pedal is down sounds until it lifts;
  * ties are merged;
  * ornaments are written out (trills in the key, turns, mordents,
    tremolos);
  * articulations become gate times, as the instrument articulates (see
    below);
  * dynamics become velocities, with hairpins interpolated in time and
    legato inside slurs;
  * arpeggios roll from the bottom up;
  * accents add weight.
* **Tempo map:** constant segments and linear ramps; seconds ↔ performed
  quarters; bars and beats.
* **Timing** (`timing`, with phrasing on): every note moves a little off
  its beat by its player's `Feel`, mostly close, never far. A slow,
  correlated drift (smooth noise over 0.5–16 s, a 1/f^0.8 spectrum, as
  measured in human playing) plus note-to-note jitter, shared by one
  player's chord. Feels by the instrument's kind (`PlayerFeel::for_instrument`,
  chosen in `Style::of`): strings 14/8 ms (drift/jitter), winds and brass 12/7,
  voices 16/10, keyboards 9/5 with a 15 ms melody lead and a 4 ms chord
  spread, plucked 10/6, percussion 8/5. A drum kit (three or more drum
  sounds) is placed per sound: hi-hat and ride 5/3, the snare 6 ms behind,
  the bass drum 2 ms ahead, toms and crashes looser. Deterministic: drawn
  from the instrument and the note's time, so playback and exports repeat
  and an edit moves no other note. A note's `on_sec`/`off_sec` apply it
  (with the arpeggio roll) for playback and MIDI export alike.
* **Articulation** (`articulation`, a `Profile` per instrument by its kind,
  chosen in `Style::of`): how much of an unmarked note sounds, the
  staccatos' lengths, and a slur's move. An unmarked note is parted from
  the next by a break that grows with its length (measured articulation
  leaves more room at slower tempi), within a share of the note: bowed
  strings 50 to 150 ms (a quarter at 120 sounds about three quarters of
  its length), winds 40 to 150, brass 40 to 160, voices 40 to 120,
  keyboards 20 to 150, plucked and struck 20 to 60. A slur's move by the
  leap and the note's length: a string player's finger within reach 3 to
  12 ms, a shift (past a fifth) 30 to 200 ms; keyed woodwinds 3 to 8 ms
  (their keys: no slide); brass lips 10 to 40, longer on a wide leap;
  voices 20 to 80; never more than 30 % of the note. A bow's speed over
  its stroke (a note, or a slur's notes together): the bow's length shared
  over it, quicker on a short stroke and slower on a long one (0.8 to 1.25
  times the usual, the pressure in proportion). Vibrato by the note's
  length: none on a quick note, full on a long one (strings from 0.1 to
  0.35 s, winds 0.15 to 0.45, brass 0.2 to 0.6, voices 0.12 to 0.4).
* The playback tells the built-in instruments what the profile says,
  before each note: a slurred note's move (CC88, `slide_value`), a
  stroke's bow at its first note (CC90, `pace_value`), the note's vibrato
  (CC91). The instruments play as told; a host that sends none gets each
  sound's own.
* `document` builds the export document: the notation plus one MIDI track
  per sounding DAW track, with gate and roll applied in time as in
  playback.
* **Harmony heard as it is played** (`harmony`):
  * chords by template matching (Pardo and Birmingham's scoring): each
    root and quality (15: triads, sus, sevenths, sixths, add9) scored by
    the share of weight on its tones, less the share off them, less a
    little for each tone missing (the fifth least; a seventh, sixth or
    ninth missing unless clearly there, and then explaining nothing),
    less its rarity; the root in the bass counts for it, and names the
    inversion;
  * the `Listener` weighs held notes by velocity, a note just struck
    fully only after 0.2 s (a passing note weighs little), notes let go
    fading over 0.35 s (a broken chord is one), little once a full chord
    is held; a new root takes over only when clearly better (a margin),
    another quality on the same root at once; silence keeps the chord;
  * keys by correlating a fading pitch-class histogram (8 s half-life,
    the bass a little more) with the Krumhansl–Kessler profiles over the
    24 keys, from the score's key, named on a few notes and changed only
    on about six notes' worth heard lately, and a margin;
  * a chord's Roman numeral in the key, and its scale (the key's, the
    chord's tones in place of their neighbours).
* **Accompaniment from the bank** (`accompany`): a motif read against its
  own harmony (the chord its notes make in its key): each note a tone of
  the triad or seventh, or scale steps above one, an octave above the
  root's placement. Over another chord: the same tone, or the same steps
  of the new chord's scale; the whole pattern at the nearest placement of
  the new root (a tritone at most); a tone the chord lacks becomes its
  root an octave up; a bass part takes an inversion's bass. The
  `Accompanist` loops each part and hands out the notes due up to a
  moment, each realised on the chord heard then.
* **Playing along** (the app's `along.rs`): MIDI keys are heard (and
  sound on the caret staff's instrument as before); "Play along" arms the
  parts (up to three: a motif, a track, octaves, bass), started by the
  first chord. Every 8 ms the notes due a little ahead (two blocks and
  10 ms) are sent timed on the engine's own clock (`Command::Live`), so
  they fall on the sample; stopping drops those waiting
  (`Command::ClearLive`) and ends those sounding. Listening runs on the
  engine clock too. Scriptable: `along part|on|off|tempo`, `hear`, `get
  heard`.

## 6. Audio (`corinzia-audio`)

* **`host`** loads plugin bundles with `libloading`. It scans `CLAP_PATH`,
  `~/.clap`, `/usr/lib/clap`, `VST3_PATH`, `~/.vst3`, `/usr/lib/vst3`, the
  Nix profiles and `/run/current-system/sw/lib/{clap,vst3}`. A `Library` is
  a `.clap` bundle (`clap-sys`), a `.vst3` bundle (`vst3`), or Corinzia Ensemble,
  hosted in-process through the same CLAP entry point. A `Plugin` is one
  instance of either format; the engine sees CLAP only.
  * Lifecycle follows the formats' thread rules:
    * create, activate, deactivate, destroy, state, `on_main_thread` and
      editors run on the UI thread;
    * `start_processing`, `process` and `stop_processing` (VST3:
      `setProcessing`, `process`) run on the audio thread.
  * The CLAP host provides the `thread-check`, `state`, `gui`,
    `timer-support`, `posix-fd-support`, `params` and `log` extensions.
    Plugins that only speak MIDI get MIDI events.
* **`vst3`** hosts VST3 modules through the `vst3` crate's bindings:
  * the module's factory lists its audio processors (the class id in hex is
    the plugin id; the subcategories are its features);
  * an instance is the component, its audio processor and its edit
    controller. A separate controller is connected to the processor both
    ways and given its state. `IHostApplication` creates messages and
    attribute lists for them;
  * `process` translates the engine's CLAP call: notes and MIDI become VST3
    events, the transport a `ProcessContext`, and the engine's stereo
    buffers are the main output bus (other buses get scratch buffers);
  * parameters moved in the editor reach our `IComponentHandler` on the UI
    thread; a wait-free queue takes them to the audio thread, where they
    are given to the processor as `IParameterChanges` in the next block.
* **`gui`** holds the editors' windows and the run loop their GUIs need:
  * editors are embedded in a window the host owns: X11 through `x11rb` on
    Linux (XWayland under Wayland), Win32 on Windows, an NSWindow's content
    view (`objc2-app-kit`) on macOS. Plugins that only
    float open their own (CLAP). Closing the window closes the editor;
    resizing follows the plugin's constraints, and plugins may resize it;
  * the run loop carries the timers and file descriptors plugins register
    (CLAP `timer-support`/`posix-fd-support`, VST3 `Linux::IRunLoop` on the
    editor's frame). On Linux plugin GUIs have no event loop of their own;
  * the app pumps it about 60 times a second while an editor is open, from
    a clock subscription independent of the main window's redraws.
  * Before a plugin is made, the X connection interns the window-manager
    atoms toolkits such as JUCE look up "only if they exist".
* **`pool`** keeps one activated instance per track. Instances survive plan
  rebuilds; state is restored from the project and written back on save
  (CLAP only for now). Editors open from here, and close when a track's
  plugin changes or the track goes.
* **`snapshot`** is the render plan. It holds the performance compiler's
  notes, resolved to tracks and placed in samples, with movements laid end
  to end. Notes are sorted with note-offs before note-ons at the same
  sample. A `Timeline` maps samples back to written positions for the
  playhead.
* **`engine`** is the realtime core.
  * The UI's `EngineHandle` sends commands through wait-free SPSC queues
    (`rtrb`): swap plan, play, stop, seek, live mixer values, preview
    notes, and live notes timed on the engine's own clock (samples
    rendered, playing or not: `EngineHandle::clock`), sent ahead and
    played to the sample.
  * Retired plans come back through a second queue and are dropped on the
    UI thread. Plugins that leave a plan stop processing on the audio
    thread first, and are deactivated and destroyed only when the last
    plan using them is dropped.
  * Per block, the engine schedules notes sample-accurately into
    preallocated event lists, gives the plugins a transport (beats, tempo,
    bar, time signature), and mixes with equal-power pan, mute and solo.
  * Atomics carry the playhead back to the UI.
  * `render_offline` drives the same code for tests.
* **`backend`** is the live output, on its own thread, whose realtime
  callback runs `Engine::process` (32-bit float, stereo):
  * on Linux, a PipeWire playback stream;
  * on Windows, the default WASAPI device through `cpal`;
  * on macOS, the default CoreAudio device through `cpal` (the `coreaudio`
    feature).

Not yet: buses and plugin delay compensation (tracks mix straight to the
output), automation, VST3 state in the project.

### Corinzia Ensemble's electric bass (`corinzia-ensemble`)

* **The model**: GatorBass (`gatorbass-dsp`, MIT), a git dependency pinned
  to a commit in `rust/corinzia-ensemble/Cargo.toml` (its source hash in
  `flake.nix`). Every change to the model is made in its own repository,
  https://github.com/GitHuhl/gatorbass, and reaches Corinzia by moving the
  pin. Per string a dual-polarisation waveguide with dispersion and tension
  modulation, exciters (finger, pick, slap, pop), magnetic pickups, playing
  noises, sympathetic open strings and an active tone stage.
* **Sounds** (`patches.rs`, `bass.rs`): Electric bass (finger), (pick),
  Slap bass and Fretless bass (flatwounds, sliding joins), General MIDI
  programs 33 to 37, `Model::ElectricBass`. The bass guitar of the
  instrument catalogue plays the fingered one.
* **One instrument per part** (`bass::BassPool`): four GatorBasses (about
  1 MB each) allocated with the voices; a channel playing an electric bass
  binds one (a fifth takes the one played longest ago), and its notes go to
  it, each placed on a string and fret as a bassist would and ringing there
  (Poly, keyswitches off). The voices only keep the notes' account (ids,
  their end when the string falls silent); the instrument renders once per
  block, scaled by the sound's calibration (`patches::trims`, measured on a
  fresh instrument as every other sound is) and the channel's volume and
  expression. Pitch bend and CC120/123 reach it.

### Corinzia Ensemble's drum kit (`corinzia-ensemble`)

* **The model**: StruckKit (`struckkit-dsp`, MIT), a git dependency pinned
  to a commit in `rust/corinzia-ensemble/Cargo.toml` (its source hash in
  `flake.nix`; optimised in debug builds too, being about 7x slower
  without). Every change to the model is made in its own repository,
  https://github.com/GitHuhl/StruckKit, and reaches Corinzia by moving the
  pin (a move that changes its `tests/fingerprints/` changes the sound).
  Heads as coupled membranes, shells, snare wires, cymbals as shells with
  their modes built ahead, the hi-hat's air, the stick's contact, and
  sympathetic ringing between the drums.
* **Sounds** (`patches.rs`, `kit.rs`): the Drum kit (`Model::Kit`, bank
  128), General MIDI keys; CC 4 is the hi-hat pedal.
* **One kit per drummer** (`kit::KitPool`): two kits allocated with the
  voices; a channel playing the kit binds one and its hits go to it (a
  hit's voice ends at once; the drum rings on in the kit). Each block the
  kit renders its stereo close-mic mix (the track's sound: its middle
  with the other sounds, its side added to the stereo output) and eight
  dry mono sources (kick, snare, rack toms, floor tom, hi-hat, crashes,
  ride, percussion), which add up to the mix's middle. Calibrated like
  every other sound (`patches::trims`).
* **The Drum Room** (`corinzia-audio` `room::place_kit`): the sources go
  out of the "Sources" port, and each one's direct sound reaches every
  microphone from where its pieces stand (`kit::source_positions`,
  StruckKit's `PIECE_INFO` around the kit's place); the reflections and
  reverberation come from the kit's middle.

### Corinzia Ensemble's piano (`corinzia-ensemble`)

* **The model**: unsampled-piano's engine (`piano-core`, by Mathieu Grenet,
  GPL-3.0-or-later), a git dependency pinned to a commit in
  `rust/corinzia-ensemble/Cargo.toml` (its source hash in `flake.nix`).
  Every change to the model is made in its own repository,
  https://github.com/mgth/unsampled-piano. Hammers with a nonlinear felt,
  stiff strings as modes with two polarisations and unison coupling,
  dampers, and a soundboard, frame and rim shared by all strings
  (sympathetic resonance, the pedal's halo). Its own room is off: the piano
  sounds in Corinzia's room. Built at `Quality::Balanced`.
* **Sounds** (`patches.rs`, `piano.rs`): the Piano sound (`Model::Piano`,
  General MIDI programs 0 to 5, as before).
* **One instrument per pianist** (`piano::PianoPool`): two engines sharing
  one instrument (built once, ≈ 0.5 s, when the plugin activates); a
  channel playing the piano binds one, its notes and pedals (CC 64, 66,
  67) go to it. The voices keep the notes' account; a note ends when its
  key is up, the pedal is up and its damper has had 0.5 s (4 s above the
  dampers). Calibrated like every other sound (`patches::trims`).
* **Pedals from the score** (`corinzia-audio` `snapshot.rs`): each pedal
  line on the track's staves sends CC 64 down 40 ms after it starts (a
  legato pedal) and up at its end, through the playback order.

### Corinzia Ensemble's bowed strings (`corinzia-ensemble`)

* **The model** (`bowed.rs`, adapted from Strings, MIT; see
  `THIRD-PARTY-NOTICES.md`): per player, four strings with two
  polarisations each (waveguides with loss and dispersion, split at the
  bow), stick-slip friction at the bow (a friction curve, solved by
  bisection every sample, warmed by its own work) and an eight-mode passive
  body behind the bridge that the open strings ring along with; the
  body's radiation (a shelf and a low-pass by the instrument's size) on
  its output. High notes run at 2 to 8 times the sample rate so their
  short segments are placed exactly; a slur keeps the rate.
* **Intonation** (`bowed_tuning.rs`): the model's own deviation (open
  strings pulling their neighbours, the discretisation high up), measured
  per instrument and key at 44.1, 48, 88.2 and 96 kHz and corrected as a
  player corrects by ear. Within about 5 cents over most of the range,
  10 to 18 at a few of the highest violin and viola notes.
* **Bowing** (`voice::bowing`): the dynamic chosen as bow speed and
  pressure (heavy enough at every dynamic for the string to speak; see the
  `playability` test), an accent's or marked attack's bite as a faster,
  harder stroke on a brighter string, the contact point for sul
  ponticello, sul tasto and harmonics, the body damped for con sordino,
  the bow reversed for tremolo (10 to 13 strokes a second). Pizzicato
  plucks the string (each player's finger its own width, strength and
  moment); col legno taps it with the wood.
* **Level** (`bowed_levels.rs`): a soloist's level per instrument, key and
  dynamic, measured by playing voices (attack, vibrato, bowing), so a
  note's loudness follows the sound's calibrated dynamics (the same
  balance as the other instruments) and the model gives the timbre; every
  technique goes through it, so a pluck against a bowed note is the
  instrument's own. A section's players add up against the sound's own
  size, so more players are louder.
* **Players** (`voice::PlayerPool`): 32 soloists and 16 groups of eight
  allocated with the voices; a note takes as many players as its channel's
  part has (CC86, sent with the program): one alone takes a soloist (a group
  when none is free), a section whole groups, and gives
  them back when it ends; with every one busy, the oldest notes already
  ending give theirs up. In a section each has their own tuning and its
  slow wander, vibrato rate (4.8 to 6.8 a second) and start, entry
  (together on an accent), and in a slur their own moment and pace of
  sliding. Bowed strings have no other engine (the earlier spectral one is
  in the history before 0def168).
* **Side by side** (`lanes.rs`, `bowed::Instrument<N>`): one code path for
  a soloist (`Instrument<1>`, `Player`) and a group of eight; every value
  that differs between players is an `Fx<N>`/`Dx<N>` (plain arrays with
  arithmetic, which the compiler turns into vector instructions; no
  intrinsics). The delay lines interleave the players' samples, and a read
  loads the few rows the players' lengths span; the friction's bisection
  runs on all of them at once. `tick` is compiled twice, plain and for
  AVX2, chosen at run time. The arithmetic is each player's own, so a
  player in a group sounds exactly as alone (the `side_by_side` test).
  A soloist costs about 12 ms of computing a second of sound, each player
  of a group about 7 ms (`cost_of_a_group`, ignored).
* The two tables are made by ignored tests (`make_tuning_table`,
  `make_level_table`); run them when the model or the bowing changes.

## 7. The application (`corinzia-app`)

The editing session is its own crate, `corinzia-editor` (§3), which builds
and tests without the interface: `lib.rs` holds the state, undo/redo and
movements, with one file per area (input, selection, spanners, structure,
page items, clipboard, filters, players, tracks, mixer, automation, chant,
motifs) and `instruments.rs` (typed instrument lists through the catalogue,
and new blank projects). The app uses it as `crate::editor`.

| Module | Holds |
|---|---|
| `main.rs` | startup: the module list, fonts, `main()` (headless `--export`, `--scan-plugin`, the window) |
| `cli.rs` | command-line arguments, `--keys` parsing, saving screenshots |
| `app/` | the iced application: `mod.rs` holds `App` (its state grouped by area: `score` the pages on screen and the side panel, `mix` the Mix tab, `dialogs` the cards, `exports` audio exports under way, `doc` the file and autosave, `midi` the MIDI keyboard), `Message` and the shared work (engraving, syncing playback, scrolling); `update.rs` and `view.rs`; `actions.rs` (keys and menus), `document.rs` (open, save, export), `mixing.rs` (the Mix tab), `piano_roll.rs`, `midi_keys.rs`; the app's tests in `tests/` (score, dialogs, document, playback, mixing, and editing with the demo piece; shared helpers in `tests/mod.rs`) |
| `dialogs/` | the modal cards, each with its state, messages, handler and view: New score, Players, Layout, Preferences, the shortcut help |
| `keys.rs` | the keyboard map |
| `score_view.rs` | the score canvas |
| `panels.rs` | the Notes and Structure panels (SMuFL glyph buttons) |
| `playback.rs` | the engine handle, PipeWire output, plugin pool; the plan kept in step with the editor |
| `mix.rs`, `arrange.rs` | mixer strips (a click on the instrument shows its editor), plugin browser, arrange view |
| `files.rs` | score templates; PDF/MIDI/MusicXML export |

**The score canvas** (`score_view.rs`):
* Pages are drawn as vector geometry and cached until the engraving, zoom,
  pan or selection changes.
* The caret, rubber band and playhead go on an uncached overlay.
* A click is located on a staff (part, time, staff step) from the system's
  columns. That drives mouse note input.
* Hit testing covers notes, rests, chord symbols and lyrics.

**Players.** The Players card edits a list of players (kept ones by id,
new ones), each with its instruments (the first, then doublings), and
applies it with `Editor::set_players` as one undo step. A kept player's
instruments are matched by name: a name still listed keeps its instrument,
a new one takes the place of one no longer listed (changed in place, so
its music and track stay; a name the catalogue does not know only renames
it, keeping its kind, clef and transposition), and further ones are doublings with tracks of
their own. Otherwise: dropped players take their
staves in every movement, their instruments and the tracks only they used
(with plugin nodes); new ones get an instrument, a track on a free MIDI
channel and staves of whole-bar rests in every movement; players, staves
and mixer tracks then follow the list's order.

**Files and saving.**
* File dialogs go through the XDG desktop portal (`rfd`).
* Projects with a file are saved 0.8 s after a change, on a worker thread.
* Untitled projects ask before their changes are discarded.

## 8. Packaging

`nix build .#appimage` builds `Corinzia-x86_64.AppImage` for other Linux
distributions:
* The binary is compiled with `cargo-zigbuild` against glibc 2.31, with
  SQLite compiled in (the `portable` feature). It links only the system's
  `libpipewire`; Vulkan, Wayland/X11 and the file-dialog portal load at run
  time.
* `packaging/AppRun` points at the bundled DejaVu Serif. It also switches to
  a stand-in `libpipewire` (`packaging/pipewire-stub.c`) when the system has
  none, so Corinzia runs without sound instead of failing to start.
* The squashfs image is appended to the pinned AppImage type-2 runtime.
`nix build .#windows` builds `Corinzia-x86_64-windows.zip`:
* It is cross-compiled with the official Rust binaries that nixpkgs carries
  for bootstrapping, plus the matching official Windows standard library.
  nixpkgs' mingw-w64 GCC links it, with a static C runtime.
* Audio goes through WASAPI (`cpal`, the `wasapi` feature).
* CLAP and VST3 plugins are found in the specifications' Windows folders;
  editors open in Win32 windows, whose messages winit's loop dispatches.
* The interface and score fonts (DejaVu) ship in `fonts/` next to the
  executable.

The macOS app (Apple silicon, macOS 11+) is built without Nix, by the
release workflow's `macos` job on a macOS runner (macos-latest, Apple silicon): `cargo build --release
--features portable`, then `Corinzia.app` (`packaging/macos/Info.plist`,
DejaVu in `Contents/Resources/fonts`), ad-hoc signed, zipped. Audio is
CoreAudio, MIDI in CoreMIDI (midir), plugins come from
`~/Library/Audio/Plug-Ins` and `/Library/Audio/Plug-Ins` (`.clap` and
`.vst3` bundles, binary in `Contents/MacOS`), editors embed in an NSView.
Pull requests build it too, as a check.

`.github/workflows/release.yml` builds all three on GitHub and publishes them:
  * a push to `main` creates release `v<version>` (the workspace version)
    if it doesn't exist yet, so bumping the version makes a new release;
  * a pushed `v*` tag is published as well.

## 9. Verification

* **Unit and integration tests** cover every crate (`cargo test
  --workspace`, also run by `nix flake check`):
  * edits and parsers;
  * storage round trips;
  * engraving geometry, with previews in `target/tmp/engraving`;
  * PDF structure;
  * playback order and ornaments;
  * MIDI and MusicXML;
  * CLAP loading, both in-process and via dlopen, and state;
  * VST3 hosting against a test instrument (separate processor and
    controller): scanning, connection, events, transport, editor parameter
    edits reaching the processor, and, under X (`xvfb-run`), the editor and
    its run loop;
  * the run loop's timers and descriptors;
  * sample-accurate offline renders, transport, mixing and plan swaps;
  * the app's flows: typing, clicking, marquee, popovers, lyrics and chord
    streams, mixer undo, autosave, playback and the playhead.
* **Live audio:** `CORINZIA_PW=1 CORINZIA_PW_SESSION=1
  scripts/run_with_pipewire.sh cargo test -p corinzia-audio --test
  pipewire` plays through a private PipeWire daemon. WirePlumber links the
  stream to a null sink.
* **The real app:** `scripts/screenshot.sh out.png [--keys "…"]` runs it
  headless (Xvfb and Mesa lavapipe) on a 1920x1080 virtual display
  (`SHOT_SIZE` overrides it; the app's `--size WxH` sets the window) and
  saves a screenshot.
* **LilyPond** is the reference for engraving: the spacing test compares
  note positions with LilyPond's (from the dev shell, and in `nix flake check`).
* **MusicXML** is checked against LilyPond's `musicxml2ly` from the dev
  shell.
