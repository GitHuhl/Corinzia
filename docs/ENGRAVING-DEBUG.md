# The engraving debugger

`examples/engrave_debug` engraves one score with both engines, Corinzia's and
LilyPond's, and reports where the two differ, using each engine's own
numbers.

```text
nix build .#lilypond-trace        # once: LilyPond with Corinzia's trace
cd rust
cargo run --release -p corinzia-layout --example engrave_debug -- <score> [options]
```

`<score>` is a `.ly` or MusicXML file, or `sample:<name>` for one of the test
scores (`sample:list` lists them).

Options:

- `--line-width <spaces>` sets the line width in staff spaces, on one tall
  page, so you see line breaking without page filling.
- `--page-height <spaces>` breaks pages of that height (staff spaces,
  margins included) instead of one tall page, and adds the page-breaking
  section. Neither side draws headers or footers there.
- `--movement <n>` picks the movement of a multi-movement file.
- `--out <dir>` sets where the output goes (default
  `target/engrave-debug/<name>`).
- `--all` lists every column, not only the ones that differ.
- `--no-names` leaves out instrument names on both sides.

Our side is always engraved in Emmentaler, LilyPond's own font, so that the
debugger compares rules and not fonts.

## What it writes

The output folder gets `report.txt`, `objects.txt`, `ours.png`,
`lilypond.png`, `ours.trace`, `lilypond.trace`, `lilypond.ly` and
`lilypond.log`.

`report.txt` has three sections, four with `--page-height`:

1. **Line breaking.** Each line's force as both engines solve it
   (positive: stretched), for LilyPond's breaking and for ours. Then the
   best breaking for each number of systems, scored the way LilyPond's
   page breaker scores them (the sum of the forces squared).
   With `--page-height`, **Page breaking** follows: the systems on each
   page on both sides, LilyPond's best score for each number of systems
   (from its `-ddebug-page-breaking-scoring`), and every configuration our
   page breaker tried (`PAGES`: systems, demerits, systems per chunk, and
   systems and force for each page; `PICK`: the one chosen). Demerits are
   the lines' forces squared plus ten times the pages' (`page-spacing-weight`),
   the last page left out (`ragged-last-bottom`). A page's count includes
   the title block on our side's `PAGES` and `PICK`, not in "Systems per
   page".
2. **Columns.** For each column of the natural (unjustified) line, its
   spring to the next column, LilyPond's beside ours: ideal length, least
   length, and how much it stretches and compresses.
   - A bar column is a barline together with what follows it.
   - `start` is the same column when it opens a line.
   - LilyPond gives grace notes columns of their own; ours sit in their
     note's column. A LilyPond column followed by grace columns is marked
     `+grace`, and its ideal length is the sum of the springs through the
     graces to the note.
3. **Objects.** LilyPond engraves the score again, broken into the same
   systems as ours, and every object is paired with ours. You get the mean
   differences per class, the pairs that are more than half a space apart,
   and the objects that only one side draws. `objects.txt` has every pair, each with both sides' top and bottom
   from the staff's centre (up positive), to tell which side is nearer the staff.

The traces carry the raw data that the report is built from: columns,
springs, rods, line forces, breakings, and the grace springs (`GRACE`
lines).

## The vertical spacing debugger

`examples/page_debug` lays a score out on pages with both engines, LilyPond
held to our systems and our page breaks, so that only the vertical spacing
differs:

```text
cargo run --release -p corinzia-layout --example page_debug -- <score> [--page-height <spaces>] [--movement <n>] [--out <dir>] [--no-names]
```

`--page-height` sets a shorter (or taller) page than A4, to spread a short
piece over several pages. The output folder (default
`target/page-debug/<name>`) gets `report.txt`, `ours-page<n>.png`, LilyPond's
pages (`lilypond*.png`), both traces, `lilypond.ly` and `lilypond.log`.

`report.txt` has two sections:

1. **Staves.** Each staff's middle line, down from the paper's top edge, on
   both sides, and its distance from the staff above (within a system) or
   from the last staff of the system above.
2. **Page springs.** Each page's springs from its top to its foot, as both
   engines solved them: the space above each system, then the springs
   between its staves, then the foot's. For each: ideal, least, stretch and
   compress flexibility, and the solved length; and each page's force. Ours
   are the `VPAGE`/`VSPRING` trace lines, LilyPond's `LYVPAGE`/`LYVSPRING`
   (from `Page_layout_problem::find_system_offsets`).
