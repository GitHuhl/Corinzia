# Corinzia user guide

Everything Corinzia does, area by area. Press **F1** in the app for the
keyboard shortcuts.

## The recording session (Room tab)

Every project is an orchestral recording session, always wired to the
mixer. The players sit in a virtual room (the **Room** tab, Ctrl+4) and
are recorded two ways at once:

* **The tree:** three omni microphones over the podium, left, centre and
  right, on channels of their own in the mixer: **Tree L**, **Tree C**
  and **Tree R**. Each player reaches each microphone along its direct
  path and, mirrored in the walls, floor and ceiling (off one surface
  and off two), as early reflections, after its true travel time (sound at 20 °C, 343.4 m/s:
  2.9 ms a metre), quieter with distance, its highs softened by the air;
  then the room's reverberation, which decays over the room's
  reverberation time. A spaced tree places the players mostly by when
  each microphone hears them. A string section is not one point: its
  players sit at desks in rows facing the podium, and each desk's sound
  reaches the microphones from where it sits (its reflections and the
  reverberation from the section as a whole). A section's own effects
  shape its direct microphone only; the room hears it as it plays.
* **Direct microphones:** each instrument's own channel is its close
  microphone, with its fader and pan as before. They start 10 dB under
  the tree, as spot microphones are usually set (a project opened for
  the first time with its room has all its instruments brought down by
  10 dB, their balance kept). Muting or soloing a track works on its
  direct microphone only: as in a real session, the instrument is always
  heard in the tree and every other room microphone.

* **More microphones:** under **More microphones** in the Room tab, add
  sets beyond the tree, each microphone on a channel of its own: the
  **outriggers** (two omnis wide at the stage's edges), a **hall pair**
  (two cardioids far back, facing away from the stage: the room without
  a reverb plugin), other main arrays at the tree (**ORTF**, **XY**,
  **Blumlein**, **mid-side**, decoded to left and right, and a **spaced
  pair**), and **section spots** (a cardioid 1.5 m in front of each
  section, pointing at it). Each one's pattern (omni to figure-8), aim
  and height are set beside the plan; drag it on the plan to move it.
  A microphone hears each path by its pattern, from the direction the
  path arrives, and the reverberation by how much of a diffuse field the
  pattern takes (a cardioid a third of an omni's). So how wet or dry
  each channel is comes from where it stands and where it points.
  Removing a microphone's channel in the mixer removes the microphone.

To hear the direct microphones alone, mute or lower Tree L, C and R; to
hear the room alone, lower the instruments' faders.

The players are seated as an orchestra sits (strings in front, first
violins at the left, then seconds, violas and cellos, basses behind the
cellos; woodwinds in two rows behind them; horns, trumpets, trombones and
tuba behind those; timpani and percussion at the back; harp and keyboards
at the left; soloists by the podium; a choir behind everyone). A string
quartet sits first violin, second, viola, cello from the left. Drag a
player (or the tree) on the plan to place it by hand; **Seat everyone
again** goes back to the chart. The plan shows the stage at the top, as
seen from the hall; point at a player for its distance from the tree and
the time its sound takes.

The room's kind (studio, chamber hall, concert hall, church), size,
reverberation time and wall brightness, and the distance between the
tree's outer microphones, are set beside the plan. New projects get a
chamber hall, or a concert hall for more than eight instruments; projects
saved before the Room tab open with one. Stop fades the room out at once.

### The drum room (Drum Room tab)

When a drum kit is among the players, a **Drum Room** tab (Ctrl+5) sits
beside the Room tab. Choose a kind of room (dead booth, studio live room,
big wooden room, stone room) and the drum kits are recorded there instead
of in the main room, through their own microphones: kick, snare, hi-hat,
rack tom, floor tom, a spaced pair of overheads and a room pair out in
front. Each one is a channel in the mixer, the close ones starting low.
Drag the kit (its microphones come with it) or any microphone on the plan;
each microphone's pattern, aim and height are set beside it. **Heard**
switches the drum room off, putting the kits back in the main room. For
now the kit is one sound source at its middle, so the close microphones
differ by distance and direction, not yet by drum.

## Writing notes

Press **N** to write notes: A–G enter pitches, 1–9 pick durations
(5 = quarter), R enters a rest; clicking a staff in input mode places a note,
and a shadow of the note under the pointer shows where and at which pitch.
Outside note input the same keys edit the selection: 1–9 and `.` change
the selected notes' durations (longer music overwrites what follows;
shorter leaves rests), A–G change the pitch, `-` `=` `0` set flat, sharp or
natural, Alt+←/→ move notes by the rhythmic grid chosen in the status
bar (Alt+[ / Alt+] change it).

Durations run from 1 (a sixty-fourth) to 7 (a whole note); 8 is a
**breve** (a double whole note) and 9 a **longa** (two breves), drawn as
modern editions print them: the breve's head with its side bars, the
longa a square head with a stem on its right, each with its own rest. A
bar as long as a breve (4/2, 3/1) or a longa has its rest when empty.

**The grid.** On **Auto** (the default) everything follows the note's
own value: a click in note input places a sixteenth on any sixteenth, a
quarter on any beat; Alt+←/→ moves a selected sixteenth by a sixteenth
(a dotted note by its undotted value, a triplet's note by its length).
Choose a fixed grid (1/4, 1/8, 1/16, 1/32, 1/8T) to override that, say to
place a quarter on an eighth's offset or move a sixteenth by a
thirty-second. Shift+M "pickup 1/4" adds an upbeat bar.

**Chords.** Write the bottom note, then add the others in any of these
ways (each adds to the note just entered, or, outside note input, to the
selected note or chord):

* **Intervals:** Alt+2 to Alt+8 add a second to an octave above the
  chord's top note, in the key; Alt+Shift+2 to 8 add below its bottom
  note. A C major triad: **C**, **Alt+3**, **Alt+3** (C, E, G).
* **Several at once:** Alt+I (or Add to chord… in the Score panel) opens a
  popover that takes intervals from the chord's lowest note: "3 5" is a
  triad, "3 5 7" a seventh chord, "-8" an octave below. A bare number
  fits the key; a quality is exact: "m3", "M6", "P5", "A4", "d5". All
  the notes go in as one undo step.
* **LilyPond:** Alt+Shift+L (or Type LilyPond… in the Score panel) opens
  a popover that takes music as LilyPond: "c4 d8 e f2", "<c e g>2( a'4)",
  "r4 \tuplet 3/2 { g8 a b }", "<< { e'2 } \\ { c'2 } >>" (two voices).
  It is read relative to middle C (to the C below in bass clefs), as
  `\relative` reads it; write `\fixed c' { … }` for absolute pitches. The
  music goes in at the selection or caret like a paste, as one undo step,
  with its rests, ties, slurs, tuplets, graces, marks, dynamics and
  hairpins. In a transposed score the pitches are written ones.
* **Letters:** in note input, Shift+A–G adds that note above the one just
  entered. Q (or the ♬ button) turns chord mode on: a small + shows on
  the caret, and plain letters keep adding to the chord until Q is
  pressed again; → moves on to the next beat.
* **Mouse:** in note input, Shift+click on the staff adds the note there
  to the chord at that beat, above or below, instead of changing its
  pitch.
* **MIDI keyboard:** keys held together are entered as one chord.

**Voices.** A staff holds up to four voices, each with its own colour, shown
on screen (never in print) when the ◐ button (or Preferences) turns voice
colours on; they start off: 1 black, 2 red, 3 green, 4 blue. The caret,
the note shadow and the voice buttons in the Notes panel take the colour
of the voice you are writing into; V cycles it. Ctrl+Alt+1–4 moves the
selected notes (a passage, the notes picked, or one note: a single head
of a chord moves alone) into that voice, where they land at the same
time over rests or join a chord of the same rhythm; where that voice has
other notes they stay, and the status bar says so. Ctrl+Alt+S swaps
voices 1 and 2 over a passage. The Notes panel's rest button leaves out
the rests of voices 2–4 in a passage, so the voice is not written where
it is silent.

**Keypad.** F9 (or Keypad in the toolbar) opens a small keypad over the
score, to drag anywhere by its grip: three pages (note values, dots,
rests, tuplets, accidentals and ties; articulations, ornaments and
lines; dynamics and beams) and, under every page, the voices in their
colours with buttons that move the selection to each. It shows the
current note value, accidental and voice, and stays where it was left
the next time Corinzia starts.
Shift+C also takes "8va", "8vb", "15ma", "loco"; Shift+P "ped" (and "*")
puts a pedal under the selection. Shift+R also takes jumps: "segno", "coda", "to coda", "fine", "D.C. al
Fine", "D.S. al Coda" (played back too). Shift+F types fingering ("1", or "1 3 5" for a chord); "up bow" and "down
bow" go in Shift+O or Shift+P. `;` makes tuplets ("3", "5", "5:4", "7:8"): in note input the notes you
type go into them until `:`; with a note selected it starts one. `/` in
note input types grace notes (slashed; `?` plain) before the next note.
Popovers: Shift+K key ("Eb", "f#" minor), Shift+M time ("6/8"), Shift+T
tempo ("Allegro 132"; "rit." or "accel." over the selection draws the
words and a dashed line to where the slower or faster tempo arrives),
Shift+B barline (":|"; also "%" to write the selected bars as repeats
of the bar before, "%2" or "%4" of the two or four bars before, "slashes"
for rhythm slashes, "normal" for the notes again: repeated bars keep the
music they repeat, which plays), Shift+C clef, Shift+X /
Shift+P expression or technique text, Shift+O ornaments ("tr~" a trill
line over the selection, "gliss" a glissando to the next note, "gliss~"
a wavy one, "trem/", "trem//", "trem///" a tremolo of one, two or three
strokes, "trem2" a tremolo between two notes (with a passage selected,
its notes two by two; "trem2/" or "trem2//" for fewer strokes), "lv" let-ring ties that keep the notes sounding),
Shift+R endings,
Shift+A rehearsal mark; Ctrl+B inserts a bar. The time popover takes
"C" and "C|" (or "cut") for common and cut time, written as the symbols;
the clef popover takes treble, bass, alto and tenor, and also soprano,
mezzo-soprano, baritone (C or F), sub-bass, French violin and the octave
clefs ("treble 8vb", "treble 8va", "treble 15ma", "treble 15mb", "bass
8vb", "bass 8va", "bass 15mb"). The full key map is in
`rust/corinzia-app/src/keys.rs`.

**Parts:** the toolbar's picker shows one player's part, as written, with
runs of empty bars as multi-bar rests; it edits like the score. Export →
Parts (PDF) prints every part. `--part N` opens on player N's part.

**Movements:** "All movements in view" (Structure panel) shows them one
after another on the pages, as printed; a click on one edits it. The
Structure panel lists them (new, rename, delete);
Ctrl+PageUp/PageDown or the arrows in the status bar switch. PDF export
prints the whole work, each movement from a new page.

Not yet: bus routing and plugin delay compensation (tracks mix straight to
the output), automation playback and saving plugin settings.

## Features

* **Score tab:** Page and Panorama views, vector-sharp at any zoom. Note
  input from the keyboard, the mouse and the Notes panel; passages by
  marquee, Shift-click, a click in a bar's empty space or Ctrl+A (click a
  note, then Shift+click a note on another staff to take in every staff
  between them over those beats);
  copy/paste/repeat; articulations, ornaments, ties, hairpins and dynamics
  (Shift+D types any of pppp…ffff, sf, sfz, fp, rfz…, and hairpins as
  they look: "p<f" writes p, a crescendo and f over the selection, "f>p"
  the reverse, "<" or ">" a hairpin alone, "<>" a swell; with one note
  selected the closing dynamic goes on the next note); drag a dynamic or a
  lyric to another note to move it there (onto one that has one, they
  swap); slurs that nest,
  overlap and cross between voices and staves, placed and curved as
  LilyPond does it; click one and drag an end to another note (or
  Shift/Alt+←→), X flips it; tuplets of any ratio and grace notes; key,
  time (with pickups), clef, tempo, barlines, repeat endings, rehearsal
  marks and text through popovers and the Structure panel; popovers open
  beside what they act on. Double-click a title, tempo mark, text, chord
  symbol, dynamic or lyric to retype it; right-click a clef, key or
  barline to change it (a right-drag pans). A click selects a time
  signature; right-click it for its menu: change it, or hide it. A hidden
  signature still counts the bars (for unmetered music such as chant,
  written in bars of whatever meter fits) but is not engraved and takes
  no room; a faint sign above the staff, on screen only, marks it, and
  its menu shows it again. MusicXML keeps it hidden (`print-object="no"`).
  Tempo marks work the same way: click one, right-click it to change or
  hide it; a hidden one still sets the tempo. In the dynamics popover,
  "cresc." or "dim." over a selection writes the hairpin as words and a
  dashed line instead.
  Escape or a click on blank paper deselects. Every action is one undo
  step.
* **Byzantine chant** (Structure → Byzantine chants): chants in
  Chrysanthine notation, shown in the Score tab in place of the movement
  and engraved with the Neanes font: the mode signature, neumes with their
  time signs, gorgons and fthoras, martyriae, and Greek syllables with
  hyphens and melismas, on justified lines. Type neumes at the caret (0–5
  up, A E C down, Y P K…), `.` G D for time, F a fthora on the neume's note,
  M a martyria, Ctrl+L syllables as a stream, Shift+M the mode ("πλ. β΄");
  the Notes panel becomes a neume palette, and F1 lists the keys. The melody
  is worked out in the 72 moria of each genus, and a martyria that does not
  match it is named in the status bar. Export → PDF prints the chant shown;
  `--chant N` opens on chant N. Space sings the chant from the caret on
  the first player's instrument, every note at its pitch in moria (the
  nearest key, pitch-bent; the built-in instruments follow the usual ±2
  semitone bend), with the ison held an octave under the mode's base note (Shift+D
  turns it off); the neume being sung is highlighted. Chants are saved
  with the project.
* **Players** (toolbar): add instruments (quick-add buttons, or a list
  such as "Flute, 2 Violin" with any name), remove players with their
  music, and reorder them; Apply makes it one undo step. New players get
  staves of rests in every movement and a mixer track of their own. Retype
  a player's instrument to change it (the music stays); add doublings after
  a comma ("Flute, Piccolo"), each with its own mixer track.
* **Instrument changes:** Shift+I (or Structure → Instrument change) at a
  note or bar switches the player to a doubling from there on, adding it if
  needed. The name is written above the staff, the clef follows, playback
  moves to that instrument's track, and the transposed score changes key
  at the next barline.
* **Transpose** (Ctrl+Shift+T): by an interval ("up M2", "down P5",
  "-m3", "octave") or to a key ("to Eb", the nearer way), spelt by the
  interval. A selected passage moves alone; otherwise the whole score,
  with its key signatures and chord symbols.
* **Select only and Select similar:** Ctrl+F picks, in the selected
  passage or the whole movement, what a few words describe: "top",
  "bottom", "chords", "voice 2", "above C5", "below G3", "F#" or "Bb4",
  "staccato", "tied", "rests", "dynamics mf", "lyrics verse 2", "chord
  symbols", "text dolce". Ctrl+Shift+A picks what is like the selected
  element (notes on its staff, the same dynamic, verse or text). Delete,
  articulations, dynamics, accidentals, ↑/↓ and Transpose apply to each
  picked element, as one undo step.
* **Explode and reduce** (Structure panel): with a passage selected over
  several staves, Explode spreads one staff's chords over them, top note
  to the top staff (a staff short of a note doubles the lowest; extra notes
  stay on the bottom staff), and Reduce combines them into chords on an
  empty staff among them (else the top one), tying notes held across
  others' attacks.
* **Beams:** the time popover takes a grouping ("7/8 2+2+3", "3+2/8");
  5/8, 7/8 and 8/8 group as LilyPond does by default. The Notes panel's
  Beams buttons break a beam before the selected notes, join them to the
  beam before (across beat groups), leave them flagged, or go back to
  automatic.
* **Percussion:** Drum set, Snare drum, Bass drum and Cymbals use the
  percussion clef, a drum map (staff position → sound, MIDI key and
  notehead: x, circled x, diamond, triangle) and MIDI channel 10. The
  status bar names the drum under the selection; playback sounds the
  mapped key. Drum staves have no key signature or accidentals.
* **Cues and part-only markings:** Ctrl+Shift+V pastes the clipboard's
  first staff as a cue: small, silent notes in voice 2 under the source
  instrument's name. The Notes panel's ᶜ button makes notes cue-size (or
  back). A text typed as "parts: solo" or "score: tutti" shows only in the
  parts or only in the score.
* **Cross-staff notes:** Ctrl+Shift+↓/↑ (or ⤓/⤒ in the Notes panel) writes
  the selected notes on the player's staff below or above, in that staff's
  clef; a beam with notes on both staves runs between them.
* **Condensing** (Layout → Score → Condense): in the score, neighbouring
  players of one instrument ("Flute 1", "Flute 2") share a staff named
  "Flute 1.2", the first player stems up and the second down. A bar they play
  alike is written once under "a 2", and the second player's resting bars
  disappear. Parts are never condensed; clicks on a shared staff edit the
  first player.
* **Guitar tablature:** Electric guitar, "Guitar (tab)" and Bass guitar
  get a tab staff under their staff, with standard tuning (E A D G B E, or
  E A D G). Structure → Tablature turns it on or off for any staff. Each note
  goes on the highest string that can play it, and the string line breaks
  around the fret number.
* **MusicXML round trip:** a player's staves export as one part (`<staves>`,
  cross-staff notes by `<staff>`). Export and import also carry hand-set
  beams (`<beam>`, compared with Corinzia's own grouping), grouped meters
  ("2+2+3"), cue notes, system and page breaks, instrument changes (one
  `<score-instrument>` each), drum sets (unpitched notes, noteheads and
  their sounds), guitar tunings (a TAB staff from another program becomes
  the tuning), and the subtitle, lyricist, arranger and copyright.
* **Preferences** (⚙ in the toolbar, Ctrl+,): theme (dark, light, high
  contrast), audio output device, sample rate, buffer size, and extra plugin
  folders. They're saved in `~/.config/corinzia/preferences.json`
  (`%APPDATA%\Corinzia` on Windows, `~/Library/Application Support/Corinzia`
  on macOS). Changing the device, rate or buffer
  restarts the audio, and plugins keep their settings.
* **Safe plugin scanning:** each plugin bundle is opened by a child process
  (`corinzia --scan-plugin <bundle>`) with a 30-second limit, so a plugin
  that crashes or hangs is listed as skipped instead of taking Corinzia
  down. Results are cached in `plugins.json` beside the preferences and
  reused until a bundle changes. Rescan plugins starts afresh.
* **Effects, buses and the master** (Mix tab): each strip has an effect
  chain (CLAP or VST3 effects, or the built-in Corinzia Gain, Reverb, EQ
  (low and high cut, shelves, two bells), Limiter (look-ahead, never
  over its ceiling), Compressor (threshold, ratio, attack, release, a
  soft knee, makeup, a sidechain high-pass so the bass does not pump it,
  and a wet/dry mix for parallel compression) and Gate (a downward
  expander: threshold, ratio, range, attack, hold, release)), and effects
  can be bypassed or reordered. Tracks can also go to
  a bus instead of the master, and send to buses post-fader. Buses have
  their own effects, fader, pan and mute; the master strip has effects and
  a fader. A selected effect shows its editor button and a slider per
  parameter. Sends can be pre-fader (a monitor mix); buses can go into
  other buses (sections into a group), and solo works through them (a
  soloed bus keeps what feeds it heard, a soloed track the buses it
  reaches). Tracks have a colour and a folder; the arrange view shows a
  folder's tracks together and folds them away with a click on its header.
* **Presets and programs:** any plugin's sound (an instrument's or an
  effect's) can be saved as a named preset and loaded into any project.
  Presets live in `presets/<plugin>/` beside the preferences. VST3 plugins
  now keep their state too. A track's MIDI program (General MIDI names,
  optional bank) is sent to its instrument when playback starts, and is
  written into exported MIDI files. The built-in instruments take General
  MIDI programs (bank 1: string sections and choir; bank 128: drums), so a
  track's program can choose another of their sounds.
* **Cycle:** ⟲ in the toolbar (Alt+L) cycles the selected passage, or
  turns the cycle on and off; Shift+drag along the arrange view's ruler
  sets it. Playback goes round it, notes released at each turn.
* **Metronome and count-in:** Click in the toolbar (Alt+M) clicks every
  beat while playing (a dotted quarter in 6/8, 9/8, 12/8; the downbeat
  higher). Preferences → Count-in plays one or two bars of clicks, at the
  tempo where playback starts, before it does. Neither is in exports.
* **Where you are:** the toolbar shows the bar and beat, the time into
  the movement and the tempo: the playhead's while playing, the caret's
  otherwise. Ctrl+G (or `goto 25`, `goto B`) goes to a bar or a rehearsal
  mark, in the score and the arrange view.
* **Recent scores:** the Recent menu beside Open lists the last eight
  scores opened or saved.
* **The Mix tab's panes:** the arrange view's tracks have numbered
  headers (name, kind, mute and solo, a level meter along the foot), and
  each track's notes are items in its colour, with the notes inside; the
  ruler has the bars and their beats. The mouse and keys work as
  in the common DAW layout:
  - the wheel zooms along time around the pointer; Ctrl+wheel makes the
    tracks taller or shorter; Alt+wheel (or Shift+wheel, or a sideways
    swipe) scrolls along time; Ctrl+Alt+wheel, or the wheel over the track
    names on the left, scrolls up and down the tracks; in the mixer the wheel
    scrolls along the strips and never moves a fader or pan knob (unless
    Preferences says it should); a track's meter shows what leaves its
    channel (nothing while solo keeps it silent); bypassing an effect
    switches it out at once, playback going on;
  - + and − zoom along time, PageUp and PageDown the tracks' height,
    Ctrl+PageDown shows the whole movement;
  - Space plays and stops, Home or W goes to the start, End to the end,
    R turns the loop (the cycle) on or off;
  - Ctrl+T adds a track, as does a double-click below the last track or
    in the empty space after the mixer's strips; Ctrl+M hides or shows
    the mixer; Ctrl+Alt+Up and Down select the track above or below;
  - S splits the selected clip, Delete removes it.

  Dragging a track's bottom edge (in the headers) also sets the tracks'
  height; drag the headers' edge to widen them. Drag the bar between the
  arrange view and the mixer, or before the side panel, to resize them;
  the faders grow with the mixer. The sizes are remembered.
* **The mixer:** the master first, then a narrow strip per track and
  bus, top to bottom: the rack (the instrument, or an audio track's
  sound, then the effects, each with its on/off light, then an empty
  slot to add one), the output, the sends, a pan knob (drag up or down,
  double-click to centre), the fader beside its meter, the level, mute
  and solo, and the track's number and name on its colour (click it to
  select the strip). A strip's automation lane and dynamics controller
  are in the side panel when the strip is selected.
* **Audio tracks** (Mix tab): "+ Audio track", then "Add sound…" puts a
  clip at the caret. Or drag WAV, FLAC, MP3 or Ogg files in from your
  file manager (Wayland and X11 alike): dropped on an audio track in the
  arrange view, the first goes on that track at the beat under the
  pointer and any others each on a new track there; dropped anywhere
  else, each goes on a new track at the caret. While you drag, the
  arrange view highlights the lane and beat it will land on ("New audio
  track" over empty space), and anywhere else the window is outlined.
  Sound files are decoded once into a cache folder
  (`~/.cache/corinzia/audio`, `%LOCALAPPDATA%\Corinzia\audio` on
  Windows, or `~/Library/Caches/Corinzia/audio` on macOS) and played from disk, not held in memory, so long recordings
  and many takes need little RAM; a project opens faster the second
  time. Entries unused for a month are removed; the folder can be
  emptied at any time. Clips sit at fixed times (seconds after their movement's start: tempo
  changes do not move them). In the arrange view, drag a clip to move it
  (snapping to the beat; Shift for none), its edges to trim, its top
  corners to fade; Ctrl+drag copies, Delete removes. S (or "Split" by
  the strips) splits the selected clip at the playhead, or at the caret
  when stopped (click the ruler to put it there); Alt+click on a clip
  splits it right there, on the beat (Shift too: anywhere). The two
  halves play as the one did: the fade in stays on the first, the fade
  out on the second.
* **Clip fades, gain and silence:** each fade has a curve (Fades, beside
  the strips: linear, equal power, S-curve, fast or slow), drawn as it
  sounds. Where two clips on a track overlap they crossfade at equal
  power over the overlap. Drag a clip's gain line (the thin line across
  it, 0 dB three quarters up) up or down to change its gain (in half
  dB; Shift: finely). "Strip silence" cuts the selected clip where it is
  silent (under −50 dB for a quarter of a second or more): the quiet
  parts go, the rest stay where they were, with short fades at the cuts.
* **Stretch markers (fitting a recording to the beat):** double-click a
  clip to pin its sound at that point with a stretch marker (drawn as a
  gold line with a handle at the clip's foot), then drag the marker to
  where that sound should play: it lands on the grid (quarters, or
  eighths and sixteenths as you zoom in; Shift: anywhere), and the sound
  either side stretches or squeezes to follow, so the clip gets longer
  or shorter. Alt+click a marker to remove it. "Stretch to the beat"
  (beside the strips, a clip selected) does it for the whole clip: it
  finds the recording's beats and puts each on the score's beat, so a
  loop at 100 a minute plays at the score's 120. "Clear" removes the
  markers. Stretched sound keeps its pitch, or choose "Varispeed" to
  have it change like tape. This is the other way round from "Follow
  this clip" below, which moves the score's tempo to the recording.
* **Tempo from a recording** (Mix tab, a clip selected): "Follow this
  clip" finds the clip's beats and sets the movement's tempo so that the
  score's beats fall on them: the bars, the built-in orchestra and the
  clips' places in the score then line up with the recording. Set the
  score's tempo roughly first (it tells Corinzia how fast the beat is,
  so it counts beats, not half beats); the beat is the meter's (a dotted
  crotchet in 6/8), or choose one. "Every beat" puts each beat where it
  was played; "Each bar" puts the downbeats there and spaces the beats
  between them evenly. The tempo changes this makes play but are not
  engraved; tempo marks in the stretch stay, with the tempo they now
  have. The phrasing rules' slowing and fermata holds leave that stretch
  alone (the recording has its own). One undo step; "Forget" returns to
  the tempo marks. Not yet in movements with repeats. A selected clip has
  its gain, mute and name beside the strips, and can be cued in the
  score: its name with ▸ on a chosen player's staff where it starts
  (through the tempo), optionally with a line to where it ends. Audio tracks have effects,
  sends, an output and a fader like any track. Files are decoded and
  resampled to the engine's rate once and kept in memory.
* **Audio tracks in the score:** each audio track with clips in the
  movement has a staff of its own under the players', named after the
  track: one line, with no clef, key or time signature and no rests.
  Each clip shows its file's name in bold in a box where it starts, with
  a heavy line along the staff to where it ends. A muted clip is left
  out. Players' parts don't show these staves (use a cue for that).
* **Automation** (Mix tab): a strip's "Automation lane" (in the side panel
  when the strip is selected) shows a curve on
  the track's lane in the arrange view: its gain, its pan, or any parameter
  of its instrument or effects. Click to add a point, drag to move it,
  right-click to delete it, Shift+click to make it hold until the next
  point (a step); values otherwise run in straight lines between points.
  Besides gain, pan and plugin parameters, a lane can drive a send's
  level, any MIDI controller (CC0–127) or pitch bend; buses and the master
  have lanes too (under "Buses", from their strips' "Automation lane").
  Automation follows repeats and is picked up when playback starts
  mid-piece. A track's "Dynamics" can also send the performed dynamics and
  hairpins as CC1 or CC11 for sample libraries, during playback and in
  exported MIDI files (the built-in instruments follow CC1, CC7 and CC11).
* **Playing techniques (expression maps):** a track's "Playing techniques"
  table (Mix tab, select the strip) maps techniques to a keyswitch, a program
  change, a controller value or a MIDI channel. The techniques are technique
  texts (pizz., arco, con sord., sul pont., trem., …; the last one lasts) and
  articulations (staccato, accent, legato, …; for that note). "ord." is the
  normal sound. Switches are sent just before the notes that need them and
  only when the sound changes, during playback and in exported MIDI files.
* **MIDI keyboard input** (Preferences → MIDI keyboard): in note input,
  each key played is entered at the caret with the current duration,
  spelled in the key signature. Keys held together make a chord, and on a
  drum set a key picks the drum mapped to it. Keys also sound on the
  caret's instrument. On Linux the raw MIDI ports (`/dev/snd/midiC*D*`)
  are read directly, with no library needed; Windows uses WinMM and macOS CoreMIDI.
* **Analysis and diagrams** (Structure): a chord symbol with its guitar
  diagram (the shape from the name, open or barre, or typed after it:
  "Cadd9 x32030"); figured bass under the lowest staff ("6 4", "7 #",
  "4/2", top down); Roman numerals under them ("I", "V7", "ii6/5",
  "viio7", "I64"); a harp pedal diagram ("D C# Bb | E F G A", or
  "^-v|v--^"). Each goes where the caret or the selected note is; double-
  click to retype, empty removes. Transposing leaves numerals and figures
  as they are.
* **Small staves and ossias** (Structure → Staves): Small staff draws
  the selected staff at three quarters size, on the same columns as the
  others. Ossia above adds a small staff over the selected one, drawn only
  over the bars you write in it and not played (with a passage selected,
  that passage is copied in to start from); Remove ossia takes it away.
  Commands: `staff small`, `ossia add`, `ossia remove`.
* **Frames** (Structure → Page): a text frame (lines split by "|";
  double-click it to retype, empty removes it), a picture (PNG or JPEG,
  kept inside the project, 40 mm tall unless the page is narrower) or a
  blank page goes before the selected bar, which starts a new system;
  select one and press Delete to remove it. Commands: `frame text
  "Act II | Scene 1"`, `frame picture logo.png 30`, `frame blank`.
* **Text boxes** (the **T Text box** button in the top bar, Page view): a
  note for the reader anywhere on a page (an editor's note, a source,
  a performance remark). It is shown and printed, and exported with the
  page, but never played nor read into the music. A new box lands on the
  page in view with its card open: type the text (it wraps at the box's
  width), set its size with A− and A+, and press Done or Enter. On the
  page, drag a box to move it and its right-hand handle to widen it (each
  drag is one undo step); double-click it or press Enter to retype it;
  select it and press Delete to remove it. A box left empty is removed.
  Text boxes belong to their movement's pages; Panorama view leaves them
  out.
* **Layout** (Structure → Page → Layout…): page size (A4, Letter, A3, B4,
  Legal, Tabloid, A5 or custom) and orientation, staff size, margins, note
  spacing, staff and system distances, bars per system and page numbers,
  bar numbers (none, each system, every 5 or 10 bars, every bar; boxed;
  under the staff), a running header (from page 2) and a footer (every
  page) with {title}, {movement}, {composer}, {part}, {page} and {pages}
  filled in, and a title page of its own; under "Font and text", the
  music font (Bravura, Leland, Emmentaler, Gootville, Finale Maestro, Petaluma, MuseJazz, Finale Broadway, Finale Jazz or Finale Ash; what each lacks, drawn from Bravura, is listed in MUSIC-FONTS.md), the text font (Edwin by default; Academico, FreeSerif, FreeSans, Campania for Roman numerals, Finale Maestro Text, Petaluma Script and MuseJazz Text to go with their music fonts, Finale Broadway, Jazz and Ash Text, or the system's serif; all are built in, so a PDF looks the same on any computer) and each kind of text's size,
  italic and bold (title, credits, tempo, expression, technique, lyrics,
  chord symbols, instrument names),
  for the full score and, separately, for the parts; and the page texts:
  subtitle, lyricist, arranger and copyright. The view and PDF export
  follow them. Enter puts a system break before the selected bar,
  Ctrl+Enter a page break (again removes it); shown a part, the break is
  that part's alone. Later systems name staves by their short names, set
  in Players as "Violin I / Vln. I". "Hide empty staves" (the score only)
  leaves out, from the second system on, the staves with nothing to play
  there (a grand staff goes only when both its staves are empty). A key
  or time change at the start of a system is shown at the end of the one
  before too, after its last barline. A note altered in the bar before
  gets its accidental again the first time it comes back (a courtesy
  accidental), and a note tied over a barline keeps its accidental for
  itself: a later one in the bar restates it.
* **Lyrics and chord symbols:** Ctrl+L types lyrics syllable by syllable
  (Space moves to the next note, `-` hyphenates, `_` draws an extender;
  Ctrl+Shift+L for verse 2). Ctrl+K types chord symbols ("F#m7b5/E" is
  engraved as F♯m7♭5/E). Staves move apart where they need the room.
* **Singing:** voices (soprano, alto, tenor, baritone, bass, voice, choir,
  boy soprano, boys' and children's choir) sing their lyrics, with
  CHIMERA, a physical model of the human voice. Words are read whole
  ("glo-ry" as "glory") and split again as the notes have them; a note
  without a syllable (under an extender, or after one) holds the vowel
  before it (a melisma); a rest is a breath. In a repeat, the second time
  through sings verse 2. Sopranos and altos sing with a woman's voice,
  tenors, baritones and basses a man's, and a boy soprano, a boys' choir
  or a children's choir (or any voice named "boy" or "child") a child's;
  a choir's lines go by their staff's clef (bass clef and the tenor's
  octave treble: men). A choir is three singers on each line, a voice
  with a section size set that many (up to four); the notes of a chord are
  separate lines. Lyrics are sung in English unless the staff's
  **Lyrics language** (Score panel, or `language Finnish` in a script) is
  Turkish, Finnish or Spanish: then their letters are read by that language's
  rules. Russian, Japanese kana, Korean, Mandarin pinyin with tone
  numbers and Chinese characters are recognised in any of them. The voices are rendered in the background, phrases side
  by side on every core, as soon as a score is opened (the status bar says
  so, then "The singers are ready"; the score can be read, edited and
  played meanwhile, without them). They are kept, so playback has no
  delay, and editing one phrase renders only that one again. To give
  a vocal track the old choir sound instead, choose a sound (program) for
  it in the Mix tab.
* **Playback:** Space plays from the selection or caret with a playhead in
  the score; repeats, endings, ties, ornaments, dynamics and hairpins are
  performed. With a passage selected, only its staves play, from its start
  on until you stop (with the cycle on, the passage loops); turn this off
  in Preferences ("Play only the selected passage's staves") to play
  everything from the passage on. In a player's part, only that player
  plays ("Play only the part shown"). A single selected note plays
  everything from there. Tracks without a plugin play through **Corinzia Ensemble**,
  the built-in instruments (also installed as
  `lib/clap/Corinzia Ensemble.clap` for other hosts). Entered notes are
  auditioned. If the computer cannot render a block in time (a click or a
  gap), the status bar says so, with the peak load; a larger buffer in the
  preferences gives it more time. `get status` reports the count too.
* **The demo:** `corinzia` without a file opens *A Festival Prelude*, an
  original piece for full orchestra (made by `scripts/festival-prelude.py`)
  that shows the built-in instruments: long string lines, woodwind solos
  over pizzicato, fast staccato strings with brass fanfares, and a brass
  chorale. Its master has a little gain off, a hall and a limiter.
* **Demo pieces:** the Demos menu (toolbar) opens a short piece in each
  style, as a new score: *A Festival Prelude* (orchestra), *Old Hundredth*
  (SATB choir, three singers a part, two verses under a repeat), *Who Has
  Seen the Wind?* (boy soprano and piano), *Scherzino* (string quartet),
  *Café at Dusk* (bossa nova for flute, piano, bass and drums, in the
  MuseJazz fonts), the first movement of Beethoven's String Quartet Op. 18
  No. 1, a Byzantine chant, and *Night Drive* (hard rock for electric
  bass and drum kit, with ride, crashes, china and choked cymbals). `corinzia --demo N` opens demo N
  (from 1). The pieces are written by `scripts/demo-pieces.py` into
  `assets/demo/`.
* **Built-in instruments:** every staff plays a sound chosen by its
  instrument's name: strings (sections in an orchestral score, soloists in
  chamber music), woodwinds, brass, voices and choir, piano, harpsichord,
  organ, harp, guitar, tuned percussion, timpani and drums: 47 sounds.
  Strings, woodwinds and brass combine each instrument's spectrum (how its
  harmonics sit at each dynamic and register), a physical model of the
  bow, reed or lips and the tube or string they drive, and filtered noise
  for bow and breath. They are balanced as an orchestra is: with every
  fader at 0 dB a trumpet's ff is far louder than a flute's, a solo violin
  sits under a section, and there is headroom for a full tutti. They play
  what the score asks: hairpins through held notes, slurred notes joined
  (legato, no new attack), accents, and the techniques pizz., trem., con
  sord., sul pont., sul tasto, col legno, harmonics and flutter-tonguing.
  Fermatas are held. Articulations change how each note speaks: staccato
  lasts about a fifth of a second and staccatissimo a tenth, whatever the
  tempo; quick unslurred notes (under a fifth of a second) are played off
  the string or lightly tongued; accents and marcato start brighter and
  louder and settle to the dynamic, as an *sfz* or *fp* does; tenuto
  starts gently; unslurred string notes alternate down-bows and up-bows
  (or follow the bowing marks); a wide slurred leap on a string slides;
  a tremolo of three or more strokes is one bowed note, not repeated
  notes; one or two strokes play as the eighths or sixteenths they
  stand for.
* **Phrasing:** the toolbar's Phrasing button (or `phrasing on|off`) plays
  the score as players shape it, after the KTH rules for music
  performance: each phrase swells and relaxes, the last bar slows like a
  runner stopping, the beat before a fermata broadens, downbeats and
  melodic peaks are leant on, higher notes of a line are a little louder,
  short notes lighter, a wide unslurred leap gets a small break, and the
  top of a chord sings over the rest. No player is exactly on the beat:
  each drifts a little ahead and behind as real players do, by
  instrument (strings the loosest, a drum kit's hi-hat the steadiest, its
  snare a touch laid back, a pianist's melody a little ahead of the
  chord), the same every time it plays. Off, the score plays as written. New
  scores start with it on; the choice is saved with the project, and
  applies to exported MIDI and audio too.
* **Shared instruments:** a track can play through another track's plugin
  instance (Mix tab, the track's panel: "Share an instrument"), each on a
  MIDI channel of its own: one multi-timbral sampler for a section rather
  than one copy per track. The first such track's strip carries the
  instance's sound; the others' faders and pans become MIDI volume (CC7)
  and pan (CC10) on their channels.
* **Meters:** every strip (tracks, buses, the master) has a stereo peak
  meter beside its fader, on the fader's scale; a light on top latches
  when it goes over 0 dB (click it to put it out).
* **Mix tab** (Ctrl+2): the arrange view, mixer strips (faders with a dB
  scale, pan, mute, solo; double-click resets, Shift drags finely) and a
  browser of the CLAP and VST3 instruments found in `CLAP_PATH`, `~/.clap`,
  `/usr/lib/clap`, `VST3_PATH`, `~/.vst3`, `/usr/lib/vst3` and your Nix
  profiles. Click a strip's instrument to open the plugin's own editor in a
  window and change its sound; click again (or close the window) to close
  it. Click the track name to select the strip without opening anything.
  Plugin settings are not saved with the project yet.
* **The motif bank:** the Score tab's side panel has a third page,
  Motifs (F4; F2 and F3 are Notes and Structure). Select the
  notes of a motif on one staff (a melody, a bass line, a call and its
  response) and press "Add the selection as a motif" (Ctrl+M). A card
  shows the notes and what can be read off them (range and voice type,
  register, contour, intervals, rhythm, scale degrees, whether it ends
  open or closed) and asks what it is: a name, its roles (melody,
  countermelody, bass, inner voice, pad, accompaniment, arpeggio, ostinato,
  riff, hook, call, response, fill, groove, pedal point, intro, cadence,
  transition: any that apply), tags in your own words and a note. Each
  motif is drawn as a small piano roll; ▶ plays it on its instrument, Show
  selects its passage in the score, Edit reopens its card (and can delete
  it). The bank is saved with the project; adding, editing and deleting
  are undoable. From scripts: `motif add "Opening call" as melody,call
  tags lyrical` (the selection), `motif delete 2`, `get motifs`.
* **Explore tab** (Ctrl+3): play along. Choose a MIDI keyboard in
  Preferences, add up to three parts (each a motif from the bank on an
  instrument, an octave up or down, and as a bass if it should take an
  inversion's bass note), set the tempo (it starts from the score's) and
  press "Play along": the first chord you play starts them. Every note of
  each part is fitted to the chord you are playing: an arpeggio follows
  the chord, a run moves in the chord's scale, a bass line moves to the
  new root, all in the motif's register. The panel shows the chord heard,
  its Roman numeral and the key (from the score's, until your playing
  moves it), and the keys held. Below it, the motif bank grouped by role.
  From scripts: `along part 2 on Cellos`, `along on`, `hear 50 62 66 69`
  (keys as if played), `get heard`.
* **Files:** New (a template or an instrument list, e.g. "Flute, 2 Violin,
  Cello", with title, key, time and pickup, tempo and length),
  Open, Save and autosave to a single SQLite `.project` file. Import (or
  Open) reads MusicXML (`.musicxml`, `.xml`, compressed `.mxl`) and
  LilyPond (`.ly`: the music people type, with variables, staves, voices,
  `\relative`, tuplets, graces, repeats, lyrics and chord names). Where the
  desktop has no file-dialog portal, Corinzia's own file browser opens
  instead (`CORINZIA_FILE_DIALOG=builtin` always uses it). Export writes
  a vector PDF straight from the engraver, MIDI, MusicXML 4.0, LilyPond
  (`.ly`), and
  audio: the movement as it plays, mixed to a 24-bit WAV, a WavPack file
  (the same 24-bit samples, losslessly compressed: about half the size) or
  an MP3 (320 kbps, lossy: the smallest, for sharing). It is rendered
  offline by its own plugin instances, with the reverb tail; Escape stops
  it; `--export out.wav` (or `.wv`, `.mp3`) works headless too. When it is written, the status
  bar gives its integrated loudness (LUFS) and true peak (dBTP), measured
  as EBU R128 does. "Audio stems" writes each track on its own (through
  its effects, the buses and the master) beside the name chosen: "Take -
  Violin I.wav", "Take - Viola.wav" and so on; tracks muted in the mix
  are left out.
  `corinzia score.project --export score.pdf` works headless.

## Scripting and AI agents

Every edit can be made from the command line, without opening a window.
Commands run in order, each answering with one line of JSON
(`{"ok":true,"result":…}` or `{"ok":false,"error":…}`); the program exits
with status 1 if one fails.

```bash
corinzia score.project --do "select bar 3-4 staff 1" --do "transpose \"up M2\"" --do save
```

```bash
corinzia score.project --do "get notes bar 1-2 staff 1"
```

* `--do "<command>"` runs one command (repeat it for more);
  `--script file.txt` runs a file of them, one per line (`#` starts a
  comment); `--stdin` reads commands from standard input until it ends.
  `--export out.pdf` afterwards exports the result.
* `get project`, `get notes [bar A-B] [staff S]`, `get selection`,
  `get chant` and `get status` answer with JSON.
* `act <action>` runs any keyboard or menu action as JSON (`act "Undo"`,
  `act {"Duration":2}`), and `popover <kind> <text>` types into any
  popover (`popover Tempo "Allegro 132"`), so everything the interface
  can do, a script can do. `help` lists the readable commands (`note`,
  `key`, `select bar`, `save`, `neume`…).

**The mixer** has commands of its own, naming strips by their track or bus
name (or `master`, or a track's number), plugins by name and effects by
their place in the chain:

```bash
corinzia score.project --do "bus add Strings" --do "output cello strings" --do "send flute strings -12 pre" --do "effect add strings Corinzia Reverb" --do "param strings 1 Mix 0.4" --do "automate flute gain at 5:3 -6" --do save
```

`gain`, `pan`, `mute`, `solo`, `plugin`, `effect add|remove|bypass|move`,
`param`, `bus add|remove`, `output`, `send`, `program`, `color`, `folder`,
`automate` (gain, pan, bend, cc, send or an effect parameter, at a bar and
beat) and `audio track|add`; `get mixer`, `get plugins` and
`get params <strip> <effect>` answer with JSON, and `mix <message>` runs
any Mix tab message as JSON.

**MCP:** `corinzia --mcp score.project` is a Model Context Protocol
server on standard input and output, for AI assistants. Its tool,
`corinzia`, runs one command and answers with its JSON. With Claude Code:

```bash
claude mcp add corinzia -- corinzia --mcp /path/to/score.project
```

## Project files

The `.project` format keeps growing, and each file records its format
version. A newer Corinzia opens files from earlier versions (format 2
onwards): it reads them through an upgraded copy, so opening a file never
changes it, and saving writes the current format. A file from a newer
Corinzia than the one opening it is refused, never misread or
overwritten. MusicXML exports are a good extra copy of anything precious.
