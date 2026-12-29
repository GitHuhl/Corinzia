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
| Line breaking: for each number of lines the breaking of least demerits (force squared plus the squared change from the line before; the first line from a force of 0); the ideal count as `best_solution` picks it | Ported | `constrained-breaking.cc` (`combine_demerits`, `get_line_forces`, `best_solution`, `line_details`) | Matches LilyPond at all 30 widths of `tests/lilypond.rs` (one tall ragged-bottom page). Which count is used is the page breaker's choice, below |
| A score's only line left at its natural width when it would stretch (`ragged-right` unset) | Ported | `constrained-breaking.cc` `get_line_configuration` (the one-line special case) | |
| Hairpins hold their ends `minimum-length` 2.0 apart in the spacing | Ported | `spanner.cc` `set_spacing_rods`, Hairpin in `define-grobs.scm` | Other spanners' minimum lengths (DynamicTextSpanner, DurationLine) not yet |
| Span bars through the words of a bracketed group, the words spaced clear of them by the column padding | Ported | `span-bar.cc`, `span-bar-stub-engraver.cc` (SpanBarStub in the horizontal skylines), PaperColumn `padding` | As LilyPond's StaffGroup, which our LilyPond export writes |

## Notes, stems, beams (`layout/notes.rs`, `beam.rs`, `layout/beams.rs`)

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Accidental placement (stacking, octave pairs, outline bands) | Ported | `accidental-placement.cc` | |
| Rest collisions | Ported | `rest-collision.cc` | |
| Dot columns | Ported | `dot-column.cc`, `dot-configuration.cc` | |
| Note collisions (voices sharing a staff) | Ported | `note-collision.cc` | |
| Beam quanting (quants, demerits, damping, collisions), forced stems shortening the beam | Ported | `beam-quanting.cc`, `stem.cc` `calc_stem_info`, `beam.cc` `calc_stem_shorten` (`beamed-stem-shorten`) | |
| Default beam grouping | Partly ported | `scm/time-signature-settings.scm` (beatStructure, beamExceptions) | LilyPond's defaults are written out as rules, not read from its tables |
| Grace and cue sizes (0.707, 0.75) | Ported | font-size −3 and −2 (`define-grobs.scm`) | Sizes are relative to the chosen font |
| Ledger lines: per column and staff side, a quarter of the head's width past it each side (`length-fraction` 0.25); cut at the midpoint between neighbouring columns' heads, less half the `gap` (0.1) each when both reach past the first space beyond the staff; one height's lines merged | Ported | `ledger-line-spanner.cc` `print`; LedgerLineSpanner in `define-grobs.scm` | Shortening beside accidentals (`ledger_shortening_range`) is not ported; grace notes' ledgers are drawn on their own, not in their main note's spanner |
| Tablature | Our own | | |

## Curves (`slur.rs`, `layout/ties.rs`, `layout/spanners.rs`)

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Slur scoring (ends, slope, encompass, edges) and shape | Ported | `slur-scoring.cc`, `slur-configuration.cc`, `bezier-bow.cc`, `scm/layout-slur.scm` | Ties ending under a slur are among its encompassed objects (`Slur::auxiliary_acknowledge_extra_object`: a tie is made at its second note). Each extra object is widened by the slur's thickness, half of it up and down (`get_extra_encompass_infos`); a tie is never scored at an end's height (it is a spanner) and an end within `slur-tie-extrema-min-distance` 0.2 of a tie's end costs `slur-tie-extrema-min-distance-penalty` 2 (`score_extra_encompass`). Not yet: the accidentals' `xp` positions; other slurs are avoided by fixed boxes round their ends and middle |
| Tie formatting, directions and shape | Ported | `tie-formatting-problem.cc` (`set_chord_outline`, `get_attachment`, `generate_configuration`, `score_aptitude`), `tie-configuration.cc`, `tie.cc` | Each end follows the chord's outline at the tie's height: head boxes a space tall, dots (left), the stem widened by a twentieth of a space, the flag (left), accidentals (right), and beyond the outer heads a box reaching the head's centre (the source's `linear_combination (-dir / 2)` is integer division: 0); padded by `skyline-padding` 0.05, less `note-head-gap` 0.2, narrowed for flat ties, `stem-gap` 0.35 from a stem at its height; `horizontal-distance-penalty-factor` 10 in the scoring. A tie into or out of a system has, at the break, the break column's edge on the staff in place of a chord (`set_minimum_height` of its `staff_extent`): the right edge of the line's clef, key and time, or the left edge of the end barline; no head there, so no distance penalty. The pieces of a held note share ids, so each piece's outline is its own (by the tie's start) and its head is the one drawn at that piece |
| Grace-note slurs: an acciaccatura or appoggiatura slurred to its main note | Ported | `ly/grace-init.ly` (`\acciaccatura`, `\appoggiatura` add a slur), scored as any slur | PR 107 |

## Marks around the staff

Marks outside the staff are stacked by LilyPond's rule
(`layout/outside.rs`) where the chart says so; the others (fermatas and other scripts, fingering, chord names, lyrics) are still placed
by their own code (scripts against LilyPond's skylines by `aligned_side`; fingering, chord names and lyrics against boxes), before the stacked ones.

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Scripts (articulations, ornaments, fermatas): order and side position near the note | Partly ported | `scm/script.scm`, `side-position-interface.cc` `aligned_side`, `script-column.cc` `order_grobs` | `script-priority` and `padding` are LilyPond's. Fermatas (`outside-staff-priority` 75, `script.scm`) and the scripts after them in `script-priority` order (each the previous priority + 0.1, `script-column.cc` `order_grobs`) are stacked outside the staff with the other marks, so a fermata sits over a trill's line. Ornaments and bowings above the note (trill, turn, mordent, up- and down-bow) are side-positioned against the skylines of what is already in the staff (`padding` clear, `horizon-padding` 0.1, `staff-padding` 0.25, the staff's extent including half its line thickness; the note's own stem on that side counts at its full height across the script, `add-stem-support`). Close articulations (staccato, tenuto, staccatissimo, accent, marcato) by the same `aligned_side`: support the note's head outlines and their accidentals, the ties starting or ending there, its stem when pointing their way, and the scripts before them (`script-engraver.cc`); skyline distance plus `padding`; then `quantize-position` (within the staff widened by one position, or between head and staff: rounded outwards, half a space more off a line) or, unquantized, the staff's extent in the support and `staff-padding` 0.25. `toward-stem-shift` for dots on the stem side. A cymbal choke (SMuFL `pictChokeCymbal`, drawn from Bravura where a font lacks it) has no LilyPond script: it is placed as an unquantized close articulation after the others (priority 100, `padding` 0.2). `avoid-slur` (`slur.cc` `outside_slur_callback`): accents, fermatas, mordents and bowings (around) and trills (outside) move to the slur's extreme over their width plus `slur-padding` 0.2 when it meets them; staccato, tenuto, staccatissimo, marcato and the turn (inside) are encompassed by the slur. Ornaments are placed before the slurs (after fingering), then those going around or outside move off the slur once it is drawn |
| Tuplet brackets and numbers | Ported | `tuplet-bracket.cc` | |
| Dynamics and hairpins (side position, hairpin ends at barlines) | Partly ported | `hairpin.cc`, `side-position-interface.cc`; DynamicLineSpanner and Hairpin in `define-grobs.scm` | DynamicLineSpanner `padding` 0.6 and `staff-padding` 0.1, Hairpin `bound-padding` 1.0 and `height` 0.6666 are LilyPond's, then stacked as below; `DYN_BAR_PAD` (a dynamic's room from barlines) and `DYN_CENTRE` are measured, and the bound padding next to a note (a third of 1.0) is ours |
| Dynamics: horizontal place, centred on the note's main heads by their letters' advances (DynamicText `self-alignment-X` and `parent-alignment-X` CENTER), each letter at its origin | Ported | DynamicText in `define-grobs.scm`; `self-alignment-interface.cc` | Advances come from the music font's own metrics. For Emmentaler they come from LilyPond's `emmentaler-20` (`glyphAdvanceWidths` in its metadata), because MuseScore's build of the font sets advances at the ink's right edge. No kerning between letters (LilyPond sets them as text through Pango) |
| Skylines that stack marks | Our own | LilyPond also uses skylines (`skyline.cc`) | Our own simpler box skylines, for speed; boxes per item, not glyph outlines |
| Stacking outside the staff: side position from the staff (`staff-padding`, `padding`), then by `outside-staff-priority` and from the left, moved the least way out to be `outside-staff-padding` (0.46) clear of the staff's contents (the staff lines with their thickness) and the marks before, widened by `outside-staff-horizontal-padding`; `left-to-right-polite` | Partly ported | `axis-group-interface.cc` `skyline_spacing`, `add_grobs_of_one_priority`, `avoid_outside_staff_collisions`; `side-position-interface.cc`; priorities and paddings in `define-grobs.scm` | Used by fermatas (75), dynamics with their hairpins (DynamicLineSpanner 250), text, tempo (and rit.), rehearsal, segno, coda, jumps, bar numbers above, voltas, ottavas, trills, pedals, cue lines. Not yet: other scripts; side position is from the staff only (LilyPond's note support is covered by the stacking's 0.46); skylines as LilyPond's (see Skylines below) |
| Skylines: each object's skylines built from its stencil's outline. Glyph and text outlines are cut into straight segments: a cubic curve into chord/0.2 pieces (at least 2), a quadratic one replaced by its chord. Sloped lines are widened by their thickness, beams use their polygon's edges, and slurs and ties use their curves cut by control-polygon length / 0.2 (`QUANTIZATION_UNIT`). Each side is the envelope of those segments, and distances use horizontal padding (`Skyline::padded`). These drive outside-staff stacking, lyric lines and staff-to-staff spacing | Ported | `stencil-integral.cc` (`add_draw_bezier_segments`, `add_glyph_string_segments`, `add_named_glyph_segments`), `freetype.cc` (`ly_FT_add_outline_to_skyline`), `lazy-skyline-pair.hh`, `skyline.cc` (`src/contour.rs`, `src/shape.rs`) | Glyph and character skylines are cached and moved into place, and a staff's are merged once, when asked. Straight lines (stems, barlines, staff and ledger lines) are boxes, as LilyPond's are. Slur thickness is not added. Fingering, chord names and dynamics' own clearance still measure boxes, and so do system-to-system distances on pages |
| Breath marks and caesuras | Measured | `breathing-sign.cc`, BreathingSign `space-alist` | |
| Segno and coda at barlines | Partly ported | `scm/define-grobs.scm` SegnoMark, CodaMark | The font's own glyphs, centred on the barline |
| Glissando ends (0.5 from the head or its dots, to the next head or its accidental) | Ported, checked | Glissando `bound-details` in `define-grobs.scm` | The "gliss." words are our own |
| Text, tempo marks, rehearsal marks, endings, pedal, octave lines: vertical place | Ported | TextScript, MetronomeMark, RehearsalMark, VoltaBracketSpanner, SustainPedalLineSpanner, OttavaBracket, TrillSpanner, TextSpanner in `define-grobs.scm`; stacked as above | Their drawing (box sizes, dash lengths, hooks, text sizes) and horizontal place are still measured, except tempo marks (below) |
| Score marks (tempo, rehearsal, segno and coda, jumps, voltas) over chord names: on the topmost line, above the ChordNames line, clearing it as a whole; consecutive voltas in one VoltaBracketSpanner at one height | Ported | `engraver-init.ly` (the Score's marks and ChordNames as lines of their own), `volta-engraver.cc` (one VoltaBracketSpanner for consecutive brackets) | Bar numbers stay on the staff, as LilyPond's do |
| Lyrics: horizontal spacing (LyricSpace `minimum-distance` 0.45 between words, LyricHyphen 0.1 inside one) and hyphens (dashes of `length` 0.66 every `dash-period` 10 at `height` 0.42, shortened to `minimum-length` 0.3 in narrow gaps, left out where none fits, none without a next syllable) | Ported | `lyric-hyphen.cc` `print`, `set_spacing_rods`; LyricSpace, LyricHyphen in `define-grobs.scm` | Extenders are still measured |
| Lyrics: vertical place, each verse a line of its own: baseline `basic-distance` 5.5 below the staff's centre or `padding` 0.5 clear of the staff's skyline (nonstaff-relatedstaff-spacing), each next verse `minimum-distance` 2.8 lower and `padding` 0.2 clear (nonstaff-nonstaff-spacing), skylines per glyph with `skyline-horizontal-padding` 0.1 | Partly ported | Lyrics context in `engraver-init.ly`; `page-layout-problem.cc` | Not yet a loose line of the page's spacing problem: no `stretchability`, and the lyrics still count as part of their staff for staff-to-staff spacing (not `nonstaff-unrelatedstaff-spacing`) |
| Lyrics: horizontal place (centred on the note's main heads, `aligned-on-x-parent`; flush left with the heads before a melisma, `lyricMelismaAlignment` LEFT) | Ported | `self-alignment-interface.cc` `aligned_on_parent`; `lyric-engraver.cc`; LyricText in `define-grobs.scm`, `engraver-init.ly` | Split notes' `left-align-at-split-notes` not ported (no completion heads) |
| Tempo marks: horizontal place (left edge over the time signature at that moment, else over the musical column) and markup (`metronome-markup`: bold words, " (", the note `\smaller` by `note-by-number` with a stem 3 long and 0.13 thick, bottom on the baseline, " = ", count, ")") | Ported | `metronome-engraver.cc` `stop_translation_timestep`, `acknowledge_break_aligned`; `self-alignment-interface::self-aligned-on-breakable` (`output-lib.scm`); `translation-functions.scm`; `define-markup-commands.scm` `note-by-number` | Only quarter-note marks; dotted and other beat units not yet. Text scripts' horizontal place (on the note's head, no self-alignment) already matched |
| Text sizes: `text-font-size` 11 pt over a 20 pt staff (2.2 spaces per em), scaled by each grob's `font-size` (lyrics 1, chord names 1.5, rehearsal marks 2, bar numbers and volta labels −2) | Ported | `paper-defaults-init.ly`, `font-interface`; `define-grobs.scm` | Widths now match LilyPond's (TeX Gyre pinned); offsets fitted to the old sizes (lyric baselines, rehearsal box) still stand. Rehearsal marks are boxed, where LilyPond's default (`format-mark-letters`) is not |
| Chord symbols | Our own | | |
| Fretboards, figured bass, Roman numerals, harp pedals | Our own | | |

## Staves, systems, pages (`layout/staff.rs`, `layout/pages.rs`)

| Part | Status | LilyPond source | Notes |
|---|---|---|---|
| Barline drawing | Our own drawing, with the font's engraving defaults | `bar-line.cc` | |
| Clef changes (size, placement before the column) | Partly ported | font-size −2 for clef changes; `break-alignment-interface.cc` | Placement padding is measured |
| Key and time signatures aligned across staves | Ported | `break-alignment-interface.cc` | |
| Time signatures only where the meter changes (a restated meter is no change, so a hidden one stays hidden through its restatements); gaps in a staff's first voice written as rests, split on the beats (and as `r`/`R` in the .ly export, not `s`) | Ported | `time-signature-engraver.cc` (prints on a changed `timeSignatureFraction`); `rest.cc` | |
| Braces: gap to the system's barline (SystemStartBrace `padding` 0.3 from SystemStartBar, 1.6 line thicknesses) | Ported | `define-grobs.scm`, `side-position-interface.cc` | The brace's shape is our own drawing, not the font's brace glyph (LilyPond picks an Emmentaler brace by height) |
| Brackets | Measured | `system-start-delimiter.cc`, `define-grobs.scm` | |
| Instrument names | Partly ported | `system-start-text::calc-x-offset` (`output-lib.scm`); `indent` (`paper-defaults-init.ly`) | On pages the first system is indented 15 mm and its names centred in it, as LilyPond does (Panorama uses the same indent, so its names sit as on page 1); later systems' short names are set flush right, a space from the delimiters (`short-indent` is not ported) |
| Bar numbers: horizontal place | Ported | BarNumber `self-alignment-X` (`break-alignment-list LEFT LEFT RIGHT`), `break-align-symbols` | Ending at the line's left edge at a system start; from the barline elsewhere |
| Skylines for vertical spacing (buildings, merging, horizontal padding, distance) | Ported | `skyline.cc` (`internal_build_skyline`, `internal_merge_skyline`, `padded`, `internal_distance`) | `contour.rs`; built from item boxes, not glyph outlines (LilyPond's are from each stencil's shape) |
| Staff-to-staff spacing in a system | Ported | `align-interface.cc` (`get_minimum_translations`), VerticalAxisGroup `default-staff-staff-spacing`, StaffGrouper `staff-staff-spacing` / `staffgroup-staff-spacing` (`define-grobs.scm`) | Least distance: skyline distance + padding, at least `minimum-distance`. Braces, brackets, grand-staff names and cross-staff stems and beams are left out of the staves' skylines, as LilyPond leaves `cross-staff` grobs and System-level grobs out. Lyrics are part of their staff for this (their own baselines follow `nonstaff-*-spacing`, see Lyrics above) |
| Flexible vertical spacing on a page (systems and staves stretched together) | Ported | `page-layout-problem.cc` (`append_system`, `solve_rod_spring_problem`), `spring.cc`, `simple-spacer.cc`; `top-system-spacing`, `system-system-spacing`, `markup-system-spacing`, `score-markup-spacing`, `markup-markup-spacing`, `last-bottom-spacing` (`paper-defaults-init.ly`) | One spring per system gap and per staff gap, solved with the same Simple_spacer as lines; System `skyline-horizontal-padding` 1. A stretched or squeezed system is engraved again with its staves where the page puts them (LilyPond moves the staves). The title block is a flat skyline. Not yet: overfull pages squeezed evenly (`compressing over-full page`), `ragged-last-bottom` stretching to the previous page's force |
| Page breaking: lines and pages chosen together (each number of systems from the ideal down, then up; per count the five best divisions among chunks; the page spacing of each by `Page_spacer`; demerits the lines' forces squared plus ten times the pages', the last page ragged) | Ported | `optimal-page-breaking.cc` `solve`; `page-breaking.cc` (`set_current_breakpoints`, `line_divisions_rec`, `min_page_count`, `space_systems_on_best_pages`, `finalize_spacing_result`, `compress_lines`, `calc_line_heights`, `min_whitespace_at_top_of_page`/`bottom`); `page-spacing.cc` (`Page_spacing`, `Page_spacer::solve`, `calc_subproblem`) | Chunks split at forced page breaks; a line never spans a forced line break. The title block is a markup line kept with the first system (in LilyPond the page may break after it). A system's height is its engraved ink, not LilyPond's pure estimate, so candidate systems are engraved (cached per bar range): about 1.3 to 2.5 times the old page layout time. Not ported: `systems-per-page`, `min/max-systems-per-page`, `page-count`, page turns, footnotes, orphan penalties, `Line_shape`'s separate begin-of-line extent. `tests/lilypond.rs` `page_breaks_against_lilypond`: same systems per page at 16 of 16 (two pieces, eight line widths and page heights) |

## Not yet matched: the full list

Every engraving source file in LilyPond 2.26.0's `lily/` was checked
against this chart on 2026-12-29. These rules are not LilyPond's yet in
Corinzia. Each one is ported in turn, roughly by how much it shows on the
page, and its row moves to the tables above when it matches.

| Rule | Status | LilyPond source | What differs now |
|---|---|---|---|
| Stem length of unbeamed notes (by flag count, `stem-shorten`, reaching the middle line) | Ported | `stem.cc` `internal_calc_stem_end_position`, Stem `details` (`lengths`, `stem-shorten`) in `define-grobs.scm` | Not yet: lengthening for tremolos; longa stems stay 3.5 |
| Beamlets (a lone note's partial beam): length | Ported | `beam.cc` (`calc_beam_segments`, `beamlet-default-length` 1.1, `beamlet-max-length-proportion` 0.75) | Not yet: the beamlet's direction from the beaming pattern (ours: right on the first note, left otherwise) |
| Stem tremolo strokes (shape, slope, width, placement on the stem, stacking) and the stem lengthened for them | Ported | `stem-tremolo.cc` (`raw_stencil`, `calc_slope`, `calc_width`, `calc_shape`, `y_offset`), `stem.cc` (tremolo `minlen`), StemTremolo in `define-grobs.scm` | Drawn as LilyPond draws them, not a font glyph; Scherzino and Beethoven tremolos within 0.01. Not yet: a beamed stem's tremolo takes the beam's slope (ours 0.25) |
| Arpeggio (extent over the chord, placement left of the heads and accidentals) | Our own | `arpeggio.cc`, `side-position-interface.cc` | Our own extent and gap |
| Multi-measure rests: church rests (maxima, longa, breve, whole by the bar's length) up to `expand-limit` 10 bars, spread by `max-symbol-separation`; beyond, the H-bar over 0.7 of the bar (thick-thickness 6.6, hair-thickness 2.0 serifs) | Partly ported | `multi-measure-rest.cc` (`symbol_stencil`, `church_rest`, `big_rest`, `calc_measure_duration_log`), MultiMeasureRest in `define-grobs.scm` | Not yet: the bar's room is our measure's, not `bar_width` between break-aligned columns; spacing rods (`calculate_spacing_rods`); number placement ours |
| Fingering above the note: `padding` 0.5 over the heads (and the stem when beamed, `add-stem-support` only-if-beamed), at least `staff-padding` 0.5 over the staff, a chord's stacked 0.5 apart, centred on the heads | Ported | Fingering in `define-grobs.scm`, `side-position-interface.cc`, `script-column.cc` | Stress fingering dy 0.46 → 0.07. Not yet: fingering below or beside the note (`fingeringOrientations`), `FingeringColumn` for sideways ones, avoid-slur |
| Octave, volta and pedal brackets (edge heights, line thickness, shortening at line ends, `minimum-length`) | Partly ported | `ottava-bracket.cc`, `volta-bracket.cc`, `piano-pedal-bracket.cc`, `horizontal-bracket.cc`, `line-interface.cc` (dashes) | Ottava brackets ported (`shorten-pair`, `edge-height` 0.8, dashes, `minimum-length`, sign centred on the line); stress ottava dx 0.50 → 0.00. Volta brackets: ends flush with the barlines (`ly:volta-bracket::calc-shorten-pair`), from the prefatory matter at a line's start, number 1 in and its top 0.5 under the line (`volta-number-offset`); stress volta dx 3.08 → 0.12. "To Coda" as LilyPond's markup sets it: the coda sign at full size after `word-space` 0.6 (TextMark dy 2.40 → 0.98); jump texts are still about 0.7 narrower than LilyPond's (italic text widths). Pedal brackets still ours |
| Laissez vibrer ties: the open end 1.5 past the chord's outline (heads, dots, stem, flag), the start at the outline at the tie's height, less `note-head-gap` | Ported | `tie-formatting-problem.cc` `from_semi_ties`, `get_attachment`; LaissezVibrerTie in `define-grobs.scm` | LilyPond's c''4 l.v. 1.75 long, ours 1.69. Not yet: `Semi_tie_column` configuration scoring for chords (directions as ordinary ties) |
| Lyric extenders (start after the word, end at the last note's head) | Partly ported | `lyric-extender.cc`, LyricExtender in `define-grobs.scm` | End and thickness checked against LilyPond only by eye |
| Loose columns (clefs and grace notes between notes spaced by their neighbours) | Not ported | `spacing-loose-columns.cc`, `spacing-determine-loose-columns.cc` | Every column gets its own springs |
| Chord symbols (naming, superscripts, placement) | Our own | `chord-name.cc`, `scm/chord-name.scm`, `scm/chord-generic-names.scm` | Naming and layout ours |
| Removing empty staves | Our own | `hara-kiri-group-spanner.cc`, `remove-empty-staves` | Our own rule for which staves are empty |
| Clef octave marks (the 8 or 15 on a clef) | Our own | `clef-modifier.cc`, ClefModifier in `define-grobs.scm` | Drawn from the font's combined glyphs |
| Parenthesized and cautionary accidentals | Not ported | `accidental.cc` (`print`, parentheses), `enclosing-bracket.cc` | Not drawn |
| Tuplet numbers on kneed beams and without brackets | Partly ported | `tuplet-number.cc` | The number follows the bracket rule |
| Barline drawing, clef changes, brackets, instrument names, breath marks, segno and coda, grace slurs, scripts, dynamics | Partly ported or measured | See the tables above | See the notes there |
| Title block heights | Our own | `scm/titling-init.ly` `bookTitleMarkup`, `scm/define-markup-commands.scm` | Title, composer and the like are set by our own sizes |
| Not supported in Corinzia at all: percent repeats, clusters, balloons, ambitus, grid lines, figured bass (as LilyPond draws it), ancient notation and ligatures, footnotes | Not ported | `percent-repeat-interface.cc`, `cluster.cc`, `balloon.cc`, `ambitus` engraver, `grid-line-interface.cc`, `figured-bass-continuation.cc`, `*-ligature.cc` | The notation itself is missing |

## Changing this chart

Update the row when you port or change a rule, naming the LilyPond source
file and function. The source is the LilyPond release in the development shell
(currently 2.26.0).
