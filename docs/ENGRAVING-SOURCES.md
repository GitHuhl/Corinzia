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
| Line breaking: for each number of lines the breaking of least demerits (force squared plus the squared change from the line before; the first line from a force of 0); the ideal count as `best_solution` picks it | Ported | `constrained-breaking.cc` (`combine_demerits`, `get_line_forces`, `best_solution`, `line_details`) | Matches LilyPond at all 30 widths of `tests/lilypond.rs` (one tall ragged-bottom page). Which count is used is the page breaker's choice, below |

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
| Ledger lines (`LEDGER_GAP`) | Measured | `ledger-line-spanner.cc` | |
| Tablature | Our own | | |

## Curves (`slur.rs`, `layout/ties.rs`, `layout/spanners.rs`)

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Slur scoring (ends, slope, encompass, edges) and shape | Ported | `slur-scoring.cc`, `slur-configuration.cc`, `bezier-bow.cc`, `scm/layout-slur.scm` | |
| Tie formatting, directions and shape | Ported | `tie-formatting-problem.cc`, `tie-configuration.cc`, `tie.cc` | |

## Marks around the staff

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Scripts (articulations, ornaments, fermatas): order and side position | Ported | `scm/script.scm`, `side-position-interface.cc` | |
| Tuplet brackets and numbers | Ported | `tuplet-bracket.cc` | |
| Dynamics and hairpins (side position, hairpin ends at barlines) | Partly ported | `hairpin.cc`, `side-position-interface.cc` | Paddings `DYN_PAD`, `DYN_BAR_PAD`, `PIN_PAD` are measured |
| Skylines that stack marks | Our own | LilyPond also uses skylines (`skyline.cc`) | Our own simpler box skylines, for speed |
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
| Skylines for vertical spacing (buildings, merging, horizontal padding, distance) | Ported | `skyline.cc` (`internal_build_skyline`, `internal_merge_skyline`, `padded`, `internal_distance`) | `contour.rs`; built from item boxes, not glyph outlines (LilyPond's are from each stencil's shape) |
| Staff-to-staff spacing in a system | Ported | `align-interface.cc` (`get_minimum_translations`), VerticalAxisGroup `default-staff-staff-spacing`, StaffGrouper `staff-staff-spacing` / `staffgroup-staff-spacing` (`define-grobs.scm`) | Least distance: skyline distance + padding, at least `minimum-distance`. Braces, brackets, grand-staff names and cross-staff stems and beams are left out of the staves' skylines, as LilyPond leaves `cross-staff` grobs and System-level grobs out. Lyrics are part of their staff, not loose lines of their own (no `nonstaff-*-spacing` yet) |
| Flexible vertical spacing on a page (systems and staves stretched together) | Ported | `page-layout-problem.cc` (`append_system`, `solve_rod_spring_problem`), `spring.cc`, `simple-spacer.cc`; `top-system-spacing`, `system-system-spacing`, `markup-system-spacing`, `score-markup-spacing`, `markup-markup-spacing`, `last-bottom-spacing` (`paper-defaults-init.ly`) | One spring per system gap and per staff gap, solved with the same Simple_spacer as lines; System `skyline-horizontal-padding` 1. A stretched or squeezed system is engraved again with its staves where the page puts them (LilyPond moves the staves). The title block is a flat skyline. Not yet: overfull pages squeezed evenly (`compressing over-full page`), `ragged-last-bottom` stretching to the previous page's force |
| Page breaking: lines and pages chosen together (each number of systems from the ideal down, then up; per count the five best divisions among chunks; the page spacing of each by `Page_spacer`; demerits the lines' forces squared plus ten times the pages', the last page ragged) | Ported | `optimal-page-breaking.cc` `solve`; `page-breaking.cc` (`set_current_breakpoints`, `line_divisions_rec`, `min_page_count`, `space_systems_on_best_pages`, `finalize_spacing_result`, `compress_lines`, `calc_line_heights`, `min_whitespace_at_top_of_page`/`bottom`); `page-spacing.cc` (`Page_spacing`, `Page_spacer::solve`, `calc_subproblem`) | Chunks split at forced page breaks; a line never spans a forced line break. The title block is a markup line kept with the first system (in LilyPond the page may break after it). A system's height is its engraved ink, not LilyPond's pure estimate, so candidate systems are engraved (cached per bar range): about 1.3 to 2.5 times the old page layout time. Not ported: `systems-per-page`, `min/max-systems-per-page`, `page-count`, page turns, footnotes, orphan penalties, `Line_shape`'s separate begin-of-line extent. `tests/lilypond.rs` `page_breaks_against_lilypond`: same systems per page at 16 of 16 (two pieces, eight line widths and page heights) |

## Changing this chart

Update the row when you port or change a rule, naming the LilyPond source
file and function. The source is the LilyPond release in the development shell
(currently 2.26.0).
