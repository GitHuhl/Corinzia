# Where the engraver's rules come from

Corinzia's engraver (`rust/corinzia-layout`) aims to follow GNU LilyPond's
own rules, ported from its source (GPL-3.0-or-later, see
`THIRD-PARTY-NOTICES.md`), while staying fast enough to re-engrave as you
type. This chart tracks, part by part, how much of it is LilyPond's and how
much is not yet.

The glyphs are always the chosen music font's own, unscaled (Bravura by
default): only the rules are LilyPond's, never its font's shapes or sizes.

## Status

- **Ported**: LilyPond's algorithm and its default values, from the source
  files named.
- **Ported, checked**: as above, and re-read line by line against the
  LilyPond 2.26.0 source.
- **Partly ported**: the algorithm is LilyPond's, but some values or
  conditions in it are still measured or simplified (listed).
- **Measured**: values fitted to LilyPond's output, not taken from its code.
  These are the next to port.
- **Not ported**: LilyPond has a rule for it; we have nothing like it yet.
- **Our own**: no LilyPond counterpart (or a deliberately different design,
  for speed or because LilyPond has no such feature).

The comparison tests (`tests/stress.rs`, `tests/corpus.rs`, `tests/lilypond.rs`
and the import crate's `against_lilypond`) engrave the same scores with
LilyPond. They only check a port; they are never where a number comes from.
To compare rules and not fonts, our side of every comparison is engraved
in Emmentaler, LilyPond's own music font, and LilyPond's text fonts are
pinned by the flake (TeX Gyre, `CORINZIA_LILYPOND_FONTCONFIG`). The
collision tests run in Bravura, as scores are engraved.

## Horizontal spacing (`layout/spacing.rs`)

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Duration space (shortest-duration-space 2.0, spacing-increment 1.2, linear below the shortest) | Ported | `spacing-options.cc` `get_duration_space`, SpacingSpanner in `define-grobs.scm` | |
| Note spring measured from the left head's right edge (`ideal − increment + head end`) | Ported, checked | `note-spacing.cc` `get_spacing` | The head's width is the chosen font's |
| Stem-direction corrections between notes (opposite stems, same direction ±0.25) | Ported, checked | `note-spacing.cc` `stem_dir_correction`, `different_directions_correction`, `same_direction_correction` | Same factors (0.5 per 7 half-spaces; 0.25 for steps over a second). Knee correction for one beam is not ported |
| Note to the following barline: spring to the barline's left edge, with stem correction halved | Ported, checked | `note-spacing.cc` (`space-to-barline`), `stem_dir_correction` | |
| Barline to the next note: `next-note` semi-fixed-space 0.9 from the barline's right edge; down-stem optical correction (0.4 per 7); fixed distance ≥ collision distance + 0.3; per-staff springs merged | Ported, checked | `staff-spacing.cc` `get_spacing`, `optical_correction`; `spring.cc` `merge_springs`; BarLine `space-alist`; StaffSpacing | The collision distance uses the drawn extents plus `extra-spacing-width` (barline 0.1, accidental 0.2, else 0.1) |
| Barline extents (thin, double, final, repeats with dots) | Ported, checked | `bar-line.cc` (the extent is the drawing's) | Drawn with the font's engraving defaults; in Emmentaler, LilyPond's own (`hair-thickness` 1.9, `thick-thickness` 6, `kern` 3 line thicknesses) |
| `full-measure-extra-space` (1.0 before a lone note filling over half its bar) | Ported | `spacing-spanner.cc` `fills_measure`, `breakable_column_spacing` | Not in a line's first bar (LilyPond: only after a mid-line breakable column) |
| Rods between columns: each column's outline (heads, stems, flags, dots, rests; accidentals and arpeggios conditionally) widened by `extra-spacing-width`, PaperColumn `padding` 0.1, reaching past neighbours to earlier columns | Ported, checked | `spacing-spanner.cc` `set_column_rods`, `separation-item.cc` `boxes`, `paper-column.cc` `minimum_distance` | Boxes per item, not LilyPond's exact outlines (skylines from the glyphs' shapes) |
| Note springs kept 0.3 over the notes' least distance | Ported, checked | `spring.cc` `merge_springs`, `note-spacing.cc` (`skyline-vertical-padding` 0.08) | |
| Rod from the last column to a barline | Ported, checked | `set_column_rods` with the barline's box | |
| Prefatory spacing: clef, key cancellation, key, time at the line start, at changes and as courtesies; each group as wide as its widest staff's | Ported, checked | `break-alignment-interface.cc` `calc_positioning_done`; `space-alist`, `right-edge` and `extra-spacing-width` of LeftEdge, Clef, KeyCancellation, KeySignature, TimeSignature, BarLine | `layout/prefatory.rs` |
| Spring from the prefatory items to the first note (`first-note`/`next-note`: clef minimum-fixed 5.0, key shrink 2.5, time semi-shrink 2.0, start repeat semi-shrink 1.3), from each staff's rightmost item | Ported, checked | `staff-spacing.cc` `get_spacing`; `spacing-interface.cc` `extremal_break_aligned_grob` | Shrink spaces do not stretch, as in LilyPond |
| Key signature glyphs: side by side, naturals kerned 0.3 (edges overlap) or 0.15 (corners touch) | Ported | `key-signature-interface.cc` `print` | |
| Key cancellation: naturals for each old alteration the new key lacks or alters the other way | Ported | `key-engraver.cc` | Formerly only when the key went to C or changed sign |
| Grace notes before a bar's first note: their own column, the spring into it scaled by 0.8 from the column's origin, its least distance kept | Ported | `spacing-spanner.cc` (`spring *= 0.8`); `spring.cc` `operator*=` | |
| Grace notes: springs between grace columns and on to the main note (GraceSpacing `shortest-duration-space` 1.6, `spacing-increment` 0.8, the group's shortest grace as the common shortest; measured from the left head's right edge, kept 0.3 over the least distance; stretching by half the increment); the note spring into the group scaled by 0.8, and a bare duration spring when no note of the graces' voice ends there | Ported | `spacing-basic.cc` `note_spacing` (grace part), `note-spacing.cc` `get_spacing`, `spacing-spanner.cc` `musical_column_spacing`, `grace-spacing::calc-shortest-duration` (`output-lib.scm`) | Graces still sit in their note's column (`grace_offsets`), not columns of their own: the group stretches as one spring. Stem-direction corrections between graces are not ported |
| Justification: one force for the line's springs, solved with the rods (blocking springs, compression to the rods) | Ported | `simple-spacer.cc` `Simple_spacer`, `spring.cc` `Spring` | `layout/spacer.rs` |
| Line breaking: for each number of lines the breaking of least demerits (force squared plus the squared change from the line before; the first line from a force of 0), then the number of lines whose forces' squares sum least | Ported | `constrained-breaking.cc` (`combine_demerits`, `get_line_forces`), `optimal-page-breaking.cc` `solve`, `page-breaking.cc` `finalize_spacing_result` | As on one ragged-bottom page: page forces are not weighed in. Matches LilyPond at all 30 widths of `tests/lilypond.rs` |

## Notes, stems, beams (`layout/notes.rs`, `beam.rs`, `layout/beams.rs`)

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Accidental placement (stacking, octave pairs, outline bands) | Ported | `accidental-placement.cc` | |
| Rest collisions | Ported | `rest-collision.cc` | |
| Dot columns | Ported | `dot-column.cc`, `dot-configuration.cc` | |
| Note collisions (voices sharing a staff) | Ported | `note-collision.cc` | |
| Beam quanting (quants, demerits, damping, collisions) | Ported | `beam-quanting.cc`, `stem.cc` `calc_stem_info` | |
| Default beam grouping | Partly ported | `scm/time-signature-settings.scm` (beatStructure, beamExceptions) | LilyPond's defaults are written out as rules, not read from its tables |
| Grace and cue sizes (0.707, 0.75) | Ported | font-size −3 and −2 (`define-grobs.scm`) | Sizes are relative to the chosen font |
| Ledger lines: per column and staff side, a quarter of the head's width past it each side (`length-fraction` 0.25); cut at the midpoint between neighbouring columns' heads, less half the `gap` (0.1) each when both reach past the first space beyond the staff; one height's lines merged | Ported | `ledger-line-spanner.cc` `print`; LedgerLineSpanner in `define-grobs.scm` | Shortening beside accidentals (`ledger_shortening_range`) is not ported; grace notes' ledgers are drawn on their own, not in their main note's spanner |
| Tablature | Our own | | |

## Curves (`slur.rs`, `layout/ties.rs`, `layout/spanners.rs`)

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Slur scoring (ends, slope, encompass, edges) and shape | Ported | `slur-scoring.cc`, `slur-configuration.cc`, `bezier-bow.cc`, `scm/layout-slur.scm` | |
| Tie formatting, directions and shape | Ported | `tie-formatting-problem.cc`, `tie-configuration.cc`, `tie.cc` | |
| Grace-note slurs: an acciaccatura or appoggiatura slurred to its main note | Ported | `ly/grace-init.ly` (`\acciaccatura`, `\appoggiatura` add a slur), scored as any slur | PR 107 |

## Marks around the staff

None of these marks is yet placed by LilyPond's general rule for objects
outside the staff (`axis-group-interface.cc` `avoid_outside_staff_collisions`:
each grob in `outside-staff-priority` order, moved out past the skyline of
those before it by `outside-staff-padding` 0.46, with
`outside-staff-horizontal-padding`). Each kind of mark is placed by its own
code, in a fixed order, against our box skylines, with its own paddings:
those are listed below as measured where they are not LilyPond's. Slurs and
ties do not join the skylines as LilyPond's do.

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Scripts (articulations, ornaments, fermatas): order and side position near the note | Partly ported | `scm/script.scm`, `side-position-interface.cc` | `script-priority` and `padding` are LilyPond's; scripts outside the staff (fermatas, trills) are not stacked by `outside-staff-priority` |
| Tuplet brackets and numbers | Ported | `tuplet-bracket.cc` | |
| Dynamics and hairpins (side position, hairpin ends at barlines) | Partly ported | `hairpin.cc`, `side-position-interface.cc` | Paddings `DYN_PAD`, `DYN_BAR_PAD`, `PIN_PAD` are measured |
| Skylines that stack marks | Our own | LilyPond also uses skylines (`skyline.cc`) | Our own simpler box skylines, for speed; boxes per item, not glyph outlines |
| Stacking order and padding outside the staff (`outside-staff-priority`, `outside-staff-padding`, `outside-staff-horizontal-padding`) | Not ported | `axis-group-interface.cc` `avoid_outside_staff_collisions`, `add_grobs_of_one_priority`; priorities in `define-grobs.scm` | Next to port |
| Breath marks and caesuras | Measured | `breathing-sign.cc`, BreathingSign `space-alist` | |
| Segno and coda at barlines | Measured | `scm/define-grobs.scm` SegnoMark, CodaMark | The font's own glyphs, centred on the barline |
| Glissando ends (0.5 from the head or its dots, to the next head or its accidental) | Ported, checked | Glissando `bound-details` in `define-grobs.scm` | The "gliss." words are our own |
| Text, tempo marks, rehearsal marks, endings, pedal, octave lines | Measured | `define-grobs.scm` paddings, `volta-bracket.cc`, `piano-pedal-engraver.cc` | |
| Lyrics (`WORD_GAP`, `HYPHEN_GAP`) | Measured | `lyric-hyphen.cc`, LyricText `extra-spacing-width` | LilyPond also drops hyphens between close syllables; not yet |
| Chord symbols | Our own | | |
| Fretboards, figured bass, Roman numerals, harp pedals | Our own | | |

## Staves, systems, pages (`layout/staff.rs`, `layout/pages.rs`)

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Barline drawing | Our own drawing, with the font's engraving defaults | `bar-line.cc` | |
| Clef changes (size, placement before the column) | Partly ported | font-size −2 for clef changes; `break-alignment-interface.cc` | Placement padding is measured |
| Key and time signatures aligned across staves | Ported | `break-alignment-interface.cc` | |
| Braces, brackets | Measured | `system-start-delimiter.cc`, `define-grobs.scm` | |
| Instrument names | Partly ported | `system-start-text::calc-x-offset` (`output-lib.scm`); `indent` (`paper-defaults-init.ly`) | On pages the first system is indented 15 mm and its names centred in it, as LilyPond does; later systems' short names are set flush right, a space from the delimiters (`short-indent` is not ported) |
| Bar numbers: horizontal place | Ported | BarNumber `self-alignment-X` (`break-alignment-list LEFT LEFT RIGHT`), `break-align-symbols` | Ending at the line's left edge at a system start; from the barline elsewhere |
| Vertical spacing between staves and systems | Partly ported | `ly/paper-defaults-init.ly`, `page-layout-problem.cc` | Defaults are LilyPond's; the solver is our own (no skyline-based flexible spacing yet) |
| Page breaking | Partly ported | `optimal-page-breaking.cc` | Same weighing of pages, simplified search |

## Changing this chart

Update the row when you port or change a rule, naming the LilyPond source
file and function. The source is the LilyPond release in the development shell
(currently 2.26.0).
