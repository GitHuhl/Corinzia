# Notation feature parity (publication readiness)

How far Corinzia is from producing a score and parts a publisher would
print, feature by feature, against two references:

* **The professional editors:** the commercial notation programs most
  publishers, copyists and composers' offices work in. They differ in
  detail but agree on what a publishable score needs; the column says
  what they generally offer.
* **MuseScore Studio 4:** the free, open-source editor, compared by name.

Engraving conventions follow *Behind Bars* (Gould) and the SMuFL
specification; what a score holds follows the MusicXML 4.0 elements. The
other programs' columns are from their published feature sets as
generally known, not tested here: check before relying on a detail.

Status (Corinzia): **yes** — has it; **partly** — some of it; **no** —
missing; **n/a** — not wanted, with the reason.

## Summary

Corinzia's engraving core (spacing, beams, slurs and ties, collisions,
vertical spacing, line and page breaking, after LilyPond) is at
publication quality for the notation it has, and its playback, mixing,
scripting and the play-along go beyond the others. What keeps it from
publishing is mostly finish: manual offsets for any element and saved house styles. (Hidden empty staves, courtesy signatures and
accidentals, common and cut time and the full set of clefs are now in.) The priority list is at the end.

## Score setup and instruments

| Feature | Professional editors | MuseScore 4 | Corinzia | Status | Notes |
|---|---|---|---|---|---|
| New score from instrument list / templates | yes | yes | New: templates or "Flute, 2 Violin, Cello" | yes | |
| Instrument catalogue (names, ranges, clefs, transposition, sounds) | yes | yes | `catalog` kinds | yes | Ranges are not checked against what is written (no out-of-range colouring) |
| Transposing instruments, concert-pitch view | yes | yes | Transposed toggle | yes | |
| Doublings and mid-staff instrument changes | yes | yes | Shift+I | yes | Name above the staff, clef and track follow |
| Player / instrument model (one player, several instruments) | yes | partly | `Player` with instruments | yes | |
| Staff types: grand staff, one-line, tablature, percussion | yes | yes | yes | yes | One-line staves for percussion are not offered (percussion uses five lines). Tablature: under the staff only (no tab-only staff), frets not typed on it; tunings, capo and strings per note through the `tuning`, `capo` and `string` commands (no dialog yet) |
| Ossia staves | yes | partly | Structure → Ossia above | yes | Small, over the bars written in it only, not played; a selected passage is copied in |
| Divisi (a staff splitting and joining) | yes (varies) | partly | `divisi <2..8> [one]`, `divisi off` | yes | A section divides from any beat to any beat into 2–8: each division on a staff of its own under the main one, shown only in the systems it is divided in, or all on the main staff as voices; "div." and "unis." written; moves with inserted and deleted bars; saved, and through LilyPond and MusicXML export and import ("div."/"unis." words read as divisi). Not yet: a menu entry |
| Brackets, braces, sub-brackets, barlines through groups | yes | yes | family brackets, braces | partly | No sub-brackets; barline grouping not chosen by hand |
| Staff names full/short, editable | yes | yes | yes | yes | |
| Range warnings | yes | yes | — | no | |

## Note input

| Feature | Professional editors | MuseScore 4 | Corinzia | Status | Notes |
|---|---|---|---|---|---|
| Keyboard step entry | yes | yes | N, A–G, 1–7 | yes | |
| Mouse entry with a shadow note | yes | yes | yes | yes | |
| On-screen keypad or palette for entry | yes | partly (palettes, toolbar) | F9 | yes | A floating keypad of our own layout: three pages and the voices in their colours |
| MIDI step entry, chords | yes | yes | yes | yes | |
| Real-time MIDI recording, quantised | yes (varies) | partly | — | no | The play-along listens, but does not record |
| Insert mode (pushing music along) | yes | yes | — | partly | Overwrite only; Ctrl+B inserts a bar |
| Voices (up to 4) | yes | yes | 4 | yes | Coloured on screen; notes moved between voices (a chord's head alone too), voices swapped, upper voices' rests left out |
| Tuplets, any ratio, nested | yes | yes | yes | yes | Any actual:normal over any span; input, playback, .ly and MusicXML both ways |
| Tuplet number display options (ratio, ratio with note, none, bracket on/off) | yes | yes | yes | no | Only the actual number is shown; .ly `TupletNumber.text` and fraction text not imported |
| Tuplets across barlines | yes | partly | yes | unverified | Untested; a note crossing a tuplet's end drops the tuplet |
| .ly `\tuplet 3/2 8 { … }` grouping span | — | — | yes | no | The span is skipped, so a long run imports as one tuplet |
| Grace notes (slashed, plain, groups) | yes | yes | yes | yes | |
| Cross-staff notes and beams | yes | yes | yes | yes | |
| Copy, paste, repeat, paste as cue | yes | partly | yes | yes | Paste-as-cue is a professional-editor feature MuseScore lacks |
| Select similar / filters | yes | partly | Ctrl+F words, Ctrl+Shift+A | yes | |
| Transpose (interval, key, diatonic) | yes | yes | interval and key | partly | No diatonic transposition |
| Explode / reduce | yes | partly (plugin) | yes | yes | |
| Popovers / typed commands | yes | partly | yes | yes | |

## Notation elements

| Feature | Professional editors | MuseScore 4 | Corinzia | Status | Notes |
|---|---|---|---|---|---|
| Clefs: treble, bass, alto, tenor, octave clefs, percussion, tab | yes | yes | treble, bass, alto, tenor, soprano, mezzo-soprano, baritone (C and F), sub-bass, French violin, octave clefs (8 and 15, up and down), percussion, tab | yes | One table drives the engraver, note input and MusicXML |
| Key signatures, changes, cancellations | yes | yes | yes | yes | Open/atonal (no key) and custom signatures missing |
| Time signatures: simple, compound, grouped (2+2+3), pickups | yes | yes | yes | yes | |
| Common / cut time symbols | yes | yes | "C", "C\|" in the time popover | yes | MusicXML `symbol="common"`/`"cut"` both ways |
| Hidden time signatures | yes | yes | right-click → Hide | yes | |
| Irregular / interchangeable / aggregate meters ("3/4 6/8") | yes | partly | — | no | |
| Barlines: double, final, repeats | yes | yes | yes | partly | No dashed, dotted, tick or short barlines |
| Repeats, voltas, D.C./D.S., coda, segno, Fine (played back) | yes | yes | yes | yes | |
| Measure repeats (one, two, four bars), simile | yes | yes | barline popover "%", "%2", "%4" | yes | The repeated bars keep a copy of the music, which plays; MusicXML `measure-repeat` |
| Slash / rhythm notation | yes | yes | barline popover "slashes" | yes | A slash a beat; MusicXML `slash` |
| Multi-bar rests (parts) | yes | yes | yes | yes | Not in the full score (optional elsewhere) |
| Articulations (staccato, accent, tenuto, marcato, staccatissimo, fermata) | yes | yes | yes | yes | Fermata variants (short, long) missing |
| Jazz articulations (scoop, fall, doit, plop, bend) | yes | yes | — | no | |
| Ornaments: trill, mordent, turn | yes | yes | yes | partly | Inverted turns and mordents, accidentals on ornaments missing |
| Trill lines (wavy extension) | yes | yes | "tr~" in the ornament popover | yes | Played as a trill throughout; MusicXML `wavy-line` both ways |
| Arpeggio (rolled chord) | yes | yes | yes | yes | Direction arrows missing |
| Tremolos: one-note | yes | yes | three strokes | yes | One to four strokes ("trem/" … "trem////"); one or two play as measured eighths or sixteenths, three or more unmeasured; on whole notes over or under the head |
| Tremolos: two-note (between notes) | yes | yes | "trem2" | yes | Written at their combined value, one to four strokes between the stems ("trem2/", "trem2//"); played as an alternation; MusicXML `tremolo` start/stop |
| Glissando, portamento lines | yes | yes | "gliss" | yes | A straight or wavy ("gliss~") line between the heads (no "gliss." text along it yet); the built-in instruments slide into the note by its beat; MusicXML `glissando`/`slide` |
| Slurs (nested, cross-voice, cross-staff), ties | yes | yes | yes | yes | LilyPond's shaping and placement |
| Laissez vibrer ties | yes | yes | — | yes | Ornament popover "lv"; they ring on in playback |
| Dynamics, hairpins, niente, sfz/fp family | yes | yes | yes | yes | |
| Dynamic text ("cresc." lines, "poco a poco") | yes | yes | — | yes | "cresc."/"dim." with dashed lines from the dynamics popover |
| Octave lines (8va, 8vb, 15ma) | yes | yes | yes | yes | |
| Pedal lines (Ped. *, bracket style, half pedal) | yes | yes | Ped. * | partly | No bracket-line style |
| Breath marks, caesuras | yes | yes | yes | yes | |
| Bowings, fingering, string numbers | yes | yes | bowings, fingering | partly | No string numbers or left-hand pizzicato |
| Harmonics (natural / artificial noteheads) | yes | yes | — | partly | Technique text only |
| Noteheads: x, circle-x, diamond, triangle | yes | yes | yes | yes | |
| Noteheads: slash, cue-size, coloured, shape notes | yes | yes | cue-size | partly | |
| Cue notes with source instrument | yes | partly | Ctrl+Shift+V | yes | |
| Tempo marks with metronome marks, tempo changes (rit., accel.) | yes | yes | yes | yes | rit./accel. with dashed lines; ramps play; marks can be hidden |
| Rehearsal marks | yes | yes | yes | yes | |
| Text: expression, technique, staff and system text | yes | yes | expression, technique | partly | No system text distinct from staff text |
| Chord symbols | yes | yes | yes | yes | |
| Lyrics: verses, hyphens, extenders, elisions | yes | yes | verses, hyphens, extenders | partly | No elisions |
| Figured bass | yes | yes | Structure → Figured bass… | yes | Stacked under the bass; # b n accidentals; MusicXML `figured-bass` |
| Roman numeral analysis | yes | yes | Structure → Roman numeral… | yes | Figures stacked after the numeral (V6/5, I64); MusicXML `numeral` |
| Fretboard diagrams | yes | yes | Structure → Chord diagram… | yes | Shapes from the chord name (open or barre) or typed frets; MusicXML `frame` |
| Harp pedal diagrams | yes | yes | Structure → Harp pedals… | yes | "D C# Bb \| E F G A"; MusicXML `harp-pedals` |
| Byzantine chant (Chrysanthine) | no | no | yes | yes | Beyond the others |

## Engraving

| Feature | Professional editors | MuseScore 4 | Corinzia | Status | Notes |
|---|---|---|---|---|---|
| Horizontal spacing (optical, by duration) | yes | yes | LilyPond's | yes | |
| Beams: slopes, quanting, kneed, cross-staff | yes | yes | LilyPond's quanting | yes | |
| Feathered beams | yes | yes | — | no | |
| Beam grouping by meter, by hand | yes | yes | yes | yes | |
| Accidental stacking, chord seconds | yes | yes | yes | yes | |
| Courtesy (cautionary) accidentals | yes | partly | after the barline; restated after a tie | partly | Not between octaves, not in parentheses, not by hand |
| Courtesy key and time signatures at system ends | yes | yes | yes | yes | After the last barline, the staff running on |
| Rest collisions between voices | yes | yes | yes | yes | |
| Articulation and script placement | yes | yes | LilyPond's | yes | |
| Tuplet brackets and numbers | yes | yes | yes | yes | |
| Vertical spacing, collision avoidance (skyline) | yes | yes | LilyPond's | yes | |
| Line breaking (optimal), page breaking (optimal) | yes | partly | LilyPond's breakers | yes | |
| Casting off (bars per system, systems per page) | yes | yes | bars per system | partly | No systems per page |
| Manual nudging of any element (drag, offsets saved) | yes | yes | — | no | Slur ends only |
| Magnetic layout / auto-placement of text and dynamics | yes | yes | yes | partly | Automatic only, no overrides |

## Layout and pages

| Feature | Professional editors | MuseScore 4 | Corinzia | Status | Notes |
|---|---|---|---|---|---|
| Page size, orientation, margins, staff size | yes | yes | yes | yes | |
| Separate layouts for score and parts | yes | yes | yes | yes | |
| Different staff sizes per staff (small staves) | yes | yes | Structure → Small staff | yes | Three quarters size, on the system's columns |
| System and page breaks by hand | yes | yes | yes | yes | |
| Hide empty staves (French score) | yes | yes | Layout → Hide empty staves | yes | From the second system; grand staves and cross-staff pairs hide together |
| Frames: title page, text, picture, blank pages | yes | yes | Structure → Page | yes | Text frames (retyped by double-click), PNG/JPEG pictures kept in the project, blank pages; a title page in Layout |
| Running headers and footers (title, page, part name) | yes | yes | Layout: header and footer | yes | {title}, {movement}, {composer}, {part}, {page}, {pages} |
| Bar numbers: every system, every n bars, every bar, boxed, under the staff | yes | yes | Layout: bar numbers | yes | Separately for the score and the parts |
| System dividers, system indents | yes | yes | — | no | |
| Page turns for parts (finding rests) | yes (varies) | no | — | no | |

## Parts

| Feature | Professional editors | MuseScore 4 | Corinzia | Status | Notes |
|---|---|---|---|---|---|
| Linked parts (edits in one appear in the other) | yes | yes | yes | yes | Parts are views of the score |
| Part-only and score-only items | yes | yes | "parts:" / "score:" text | partly | Text only |
| Part layout independent of the score | yes | yes | yes | yes | |
| Multi-bar rests, cues in parts | yes | yes | yes | yes | |
| Condensing (a 2, divisi staves in the score) | yes (varies) | no | Layout → Condense | partly | Pairs of one instrument; a divisi can be written on one staff, but condensing doesn't choose that itself |
| Export every part at once | yes | yes | Parts (PDF) | yes | |

## House style

| Feature | Professional editors | MuseScore 4 | Corinzia | Status | Notes |
|---|---|---|---|---|---|
| Music fonts (several SMuFL fonts) | yes | yes | Bravura, Leland, Emmentaler, Gootville, Finale Maestro, Petaluma, MuseJazz, Finale Broadway, Finale Jazz, Finale Ash | yes | Layout → Font and text, for the score and the parts; glyphs a font lacks come from Bravura (listed in MUSIC-FONTS.md) |
| Text styles (font, size, weight per kind of text) | yes | yes | text font, plus size, italic, bold for eight kinds | partly | Title, credits, tempo, expression, technique, lyrics, chord symbols, instrument names; one text typeface per score, chosen from eleven built-in families (Edwin, Academico, FreeSerif, FreeSans, Campania, the music fonts' text companions) or the system serif |
| Engraving options (thicknesses, gaps, distances) | yes | yes | from the font's metadata | partly | Not editable |
| Saved house styles shared between scores | yes | yes | — | no | |

## Files, export and print

| Feature | Professional editors | MuseScore 4 | Corinzia | Status | Notes |
|---|---|---|---|---|---|
| MusicXML import and export | yes | yes | 4.0 both ways | yes | |
| MIDI export | yes | yes | yes | yes | Programs, controllers, expression maps |
| MIDI import | yes | yes | — | no | |
| PDF | yes | yes | vector, from the engraver | yes | |
| SVG / PNG graphics | yes | yes | — | no | |
| Audio export (WAV, stems, loudness) | yes (varies) | yes | WAV, stems, LUFS/true peak | yes | |
| Print directly | yes | yes | — | partly | Through the PDF |
| Braille | partly | yes | — | no | |
| Accessibility (screen readers) | partly | yes | — | no | |
| Online sharing / cloud | partly | yes | — | n/a | Not a goal |
| Scripting, command line, AI-agent access | partly | partly (plugins, CLI convert) | full command language, MCP | yes | Beyond the others |

## Playback (for comparison)

| Feature | Professional editors | MuseScore 4 | Corinzia | Status | Notes |
|---|---|---|---|---|---|
| Interpretation of articulations, dynamics, repeats | yes | yes | yes | yes | |
| Expression maps / sound sets for sample libraries | yes | partly | yes | yes | |
| Mixer, buses, effects, automation | partly | partly | full DAW mixer | yes | Beyond the others |
| Built-in sounds | yes | yes (Muse Sounds) | physical strings, hybrid winds and brass | yes | |
| Humanised playback (phrasing, timing) | partly | partly | KTH rules, per-instrument feel | yes | |
| Sung lyrics in playback | partly (with add-ons) | no | CHIMERA physical voice model; women's, men's and children's voices | yes | Melismas held, verses by repeat pass, choirs as several singers |
| Live accompaniment from the score's material | no | no | play-along | yes | Beyond the others |

## The gaps, in order of what blocks publication

Done: hidden empty staves, courtesy key and time signatures at system
ends, courtesy accidentals after the barline (and restated after ties),
common and cut time, the missing clefs, trill lines, glissandi and
tremolos between two notes, laissez vibrer ties, dashed cresc./dim. and
rit./accel. lines, tremolo stroke counts and wavy glissandi, "gliss."
along its line, measure repeats and slash notation, a title page,
running headers and footers, bar-number options, and text, picture and
blank-page frames, music fonts (Leland, Petaluma), text styles, figured
bass, Roman numerals, fretboard and harp pedal diagrams. Next:

1. **Courtesy accidentals' finer points**: between octaves, in
   parentheses, by hand.
2. **Manual offsets** for any element, saved with the score.
3. **House style**: saved styles shared between scores.
4. **SVG/PNG export**; **MIDI import**.
