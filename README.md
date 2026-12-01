# Corinzia

### Write it like a score. Hear it like a recording.

[![Listed on Remade](https://remade.wiki/badges/listed-on-remade.svg)](https://remade.wiki/projects/corinzia/)

Corinzia is a music notation program with its own orchestra inside. Write
your music on pages engraved to **LilyPond quality**, the standard the
finest open-source engraving is measured by, press Space, and hear it played
back with the expression of a finished mockup: phrased, balanced and
alive, with nothing to download, set up or route. When you want more, it is
also a full DAW for your own CLAP and VST3 instruments and effects.

It also writes **Byzantine chant** alongside Western music, and sings it
back in the true intervals of each mode.

![A Festival Prelude for full orchestra, the piece Corinzia opens with](docs/screenshots/orchestra.png)

> **Alpha.** Corinzia is under active development and moving fast. It's great
> for trying out and for real sketches, but keep MusicXML exports of
> anything important while the file format settles.

## An orchestra that plays what you write

Corinzia's playback engine was built for one job: making a score sound like
an orchestra the moment you write it. There are no sample libraries to
install, no gigabytes to download and no articulations to wire up. Every
staff finds its sound from the instrument's name, and the whole orchestra
plays in real time on an ordinary four-core computer.

* **Real instruments, measured.** Each string, woodwind and brass sound is
  shaped by measurements of real players: how bright a trumpet gets as it
  swells to fortissimo, why a clarinet sounds hollow in its low register,
  the resonances of a violin's body that make its vibrato shimmer.
* **Synthesis that breathes.** A blend of efficient techniques does the
  playing: the measured tone colours, a physical model of the bow, reed or
  lips for each attack and every slurred join, and the breath and bow noise
  of a real player. Notes speak, connect and fade the way instruments do.
* **Strings that are really bowed.** Every violin, viola, cello and double
  bass is a physical model of the real instrument: four strings, a bow that
  grips the string and lets it slip, and a body that resonates, with the
  open strings ringing along. Attacks catch, a slur carries on the moving
  string, pizzicato plucks it and col legno taps it with the wood, a
  tremolo strokes it back and forth, and sul ponticello, sul tasto and con
  sordino change how it is played.
* **Sections, not single instruments.** A section is as many players as you
  say: fourteen first violins are fourteen players, each with their own
  instrument, tuning, vibrato speed and entry, each finger sliding into a
  slur in its own time, so the section sounds as large as it is. Set the
  number in the Players card; chamber music gets soloists.
* **Singers sing the words.** Type lyrics under a vocal part and it sings
  them: each voice is a simulated human voice (lungs, vocal folds, throat,
  tongue and lips) shaping the consonants and vowels of the words, held
  through melismas. Sopranos and altos get a woman's voice, tenors and
  basses a man's, and a boy soprano or a boys' or children's choir a
  child's; a choir is several singers on each line.
* **Balanced like a real orchestra.** With every fader at 0 dB, the brass can
  drown the flutes at fortissimo, a solo violin sits under the section, and
  a pianissimo clarinet fades to almost nothing.
* **Played the way it's written.** Staccato is short whatever the tempo,
  quick passages go off the string, accents and marcato bite and then
  settle, an *sfz* or *fp* strikes and falls away, and down-bows and
  up-bows alternate. Hairpins swell through held notes, slurs join without
  a new attack (with a slide on a wide leap), fermatas are held, and
  pizz., tremolo, con sordino, sul ponticello, col legno and
  flutter-tonguing change the sound.
* **Phrased like a musician.** Turn on Phrasing and Corinzia shapes each
  phrase, leans on downbeats and melodic peaks, and slows the final bar, as
  players do. No player sits exactly on the beat: each one drifts a little
  ahead and behind, in the way of their instrument, from a string
  section's breadth to a drummer's tight hi-hat and laid-back snare. Turn
  it off to hear exactly what's on the page.
* **A bank of your motifs.** Select a melody, a bass line, a call or its
  answer, and keep it in the motif bank, named and tagged with what it
  is, drawn and ready to hear.
* **It plays along with you.** Play chords on a MIDI keyboard and
  Corinzia hears them as you go, naming the chord, its place in the key,
  and the key itself. Choose motifs from your bank for a bass line or an
  accompaniment and it plays them in tempo, every note fitted to the
  chord under your hands.

Open Corinzia and it greets you with *A Festival Prelude*, a short original
piece for full orchestra: long string lines, woodwind solos over
pizzicato, racing strings under brass fanfares, and a brass chorale to
finish. Press Space.

## LilyPond-quality engraving

Corinzia's pages are engraved to the standard of LilyPond, the program
engravers and publishers hold up as the benchmark for beautiful music
typesetting. Its engraver is built on LilyPond's rules and, more and more,
on LilyPond's own algorithms: the same decisions, made the same way, every
time you type a note.

* **Slurs and beams placed by LilyPond's own methods.** Every possible
  slur and beam is shaped by LilyPond's laws and scored by its rules: how
  close a slur hugs the notes and what it clears; how a beam slopes with
  the music, how long its stems are, and that it never leaves a sliver of
  white against a staff line. The best one wins, exactly as in LilyPond.
* **Ties, accidentals and rests as LilyPond sets them.** Ties take
  LilyPond's shape and split up and down through a chord; a chord's
  accidentals stack in LilyPond's order, octaves aligned; rests step aside
  for another voice just as far as LilyPond moves them.
* **Every mark where LilyPond puts it.** Staccatos, accents, fermatas and
  trills sit at LilyPond's distances and in its order; tuplet brackets
  slope with the notes; dotted chords get a dot for every note, each in its
  own space.
* **Spacing with LilyPond's proportions.** Notes take room by their length
  as LilyPond spaces them, dynamics and hairpins sit as close to the staff
  as LilyPond puts them, lines are broken and justified the way LilyPond
  breaks them, and pages are filled with LilyPond's own system spacing.
* **Live, as you write.** Unlike a compile-and-wait engraver, Corinzia
  re-engraves the page the instant you change a note, and PDFs come straight
  from the same engraver, so what you see is exactly what prints.

Lyrics and chord symbols find their room, and every page is crisp at any
zoom.

![A Beethoven string quartet engraved in Corinzia](docs/screenshots/quartet.png)

![Handel's "Lascia ch'io pianga": voice and piano, with two verses of lyrics](docs/screenshots/aria.png)

Songs and lead sheets get the same care: lyrics in several verses,
hyphens and extenders, and chord symbols written as you'd say them
("F#m7b5/E").

![A lead sheet with chord symbols and two verses](docs/screenshots/leadsheet.png)

## Every way you need to see it

Flip between printed pages and one endless Panorama strip for writing. Each
player gets their own part, laid out on its own pages with multi-bar rests,
ready to hand out.

![The quartet in Panorama view](docs/screenshots/quartet-panorama.png)

![The first violin's part](docs/screenshots/quartet-part.png)

## A real mixing desk behind the score

Switch to the Mix tab and your score becomes a session. Each player is a
track with Corinzia's own instrument or a plugin of yours, with effects,
sends, buses and automation.
Drop in audio files, shape how notes are played in the piano roll, and
export the whole thing as a finished WAV.

![The Mix tab: the arrange view and the mixer](docs/screenshots/mix.png)

* **Your plugins:** any CLAP or VST3 instrument or effect, each with its own
  editor and saved sound.
* **Mix like a DAW:** faders, pan, mute, solo, buses, pre- and post-fader
  sends, level meters, and the built-in EQ, compressor, gate, reverb and
  limiter.
* **Automation:** fader, pan, any plugin parameter, MIDI controllers and
  pitch bend.
* **Expression maps:** pizz., arco, con sord. and staccato switch your
  sample library's articulations automatically.
* **Audio tracks:** drag sounds in from your file manager, then trim,
  split, crossfade and move them, with fade curves, gain lines and strip
  silence. Each audio track gets its own staff in the score, showing each
  clip by its file's name.
* **The score follows your recording.** Point Corinzia at a recorded
  performance and the score's tempo bends to match it, beat by beat, so
  the orchestra plays along with the take.
* **Finished files:** export the mix or one stem per track, with the
  loudness (LUFS) and true peak measured as broadcast standards do.

## Byzantine chant, sung in tune

Corinzia writes Chrysanthine notation with the same care it gives a
symphony. Neumes, time signs, gorgons, fthoras and martyriae are engraved
in proper Byzantine type, with Greek syllables underneath. Press Space and
the chant is sung back in the true intervals of its mode, diatonic, soft or
hard chromatic, with the ison held underneath. Corinzia even checks your
martyriae against the melody.

![A chant in the first mode, with the neume palette](docs/screenshots/byzantine.png)

## Fast to write in

Type notes from the keyboard, click them in, or play them on a MIDI
keyboard. Start a new score from an ensemble in seconds, and find every
shortcut a keystroke away (F1).

![Starting a new score](docs/screenshots/new-score.png)

![The keyboard shortcuts](docs/screenshots/help.png)

![Preferences: theme, audio and MIDI](docs/screenshots/preferences.png)

## Works with your AI assistant

Every edit Corinzia can make, it can make from a command, too: "select
bars 3 to 4 on the violin, transpose up a tone, save". Script repetitive
jobs, or connect Corinzia to an AI assistant through MCP and ask it to
read, edit and export your scores for you.

## Plays well with others

Open and save MusicXML, including compressed `.mxl`, to move scores to
and from other notation programs. Export PDF (score and parts), MIDI and
WAV.

## Download

**Linux:** download `Corinzia-…-x86_64.AppImage` from
[Releases](https://github.com/githuhl/corinzia/releases), make it executable
and run it:

```bash
chmod +x Corinzia-*-x86_64.AppImage
```

```bash
./Corinzia-*-x86_64.AppImage
```

It runs on most 64-bit distributions from 2020 on (Ubuntu 20.04, Debian 11,
Fedora 32 and later), with PipeWire for sound. It finds the CLAP and VST3
plugins you already have installed.

**Windows:** download `Corinzia-…-x86_64-windows.zip`, unzip it and run
`corinzia.exe`. It finds your CLAP and VST3 plugins in their usual folders.

Corinzia is free and open source, under the
[GNU Affero General Public License, version 3](LICENSE) or later.

The singing voices are made with
[CHIMERA](https://github.com/jamesondh/chimera-vocal-synth), a voice
synthesizer by Jameson Hodge, under the MIT License.

## Learn more

* [User guide](docs/GUIDE.md): every feature, and how to use it
* [Developing Corinzia](docs/DEVELOPING.md): building from source and how
  it's made

Found a bug or missing something? Please
[open an issue](https://github.com/githuhl/corinzia/issues).

*Screenshots show A Festival Prelude and public-domain works (Beethoven,
Handel, Stephen Foster) from the music21 corpus. The built-in instruments'
tone colours were measured from the University of Iowa Musical Instrument
Samples.*
