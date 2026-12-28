# Corinzia

### Write it like a score. Hear it like a recording.

[![Listed on Remade](https://remade.wiki/badges/listed-on-remade.svg)](https://remade.wiki/projects/corinzia/)

Corinzia is a music notation program with its own orchestra and choir
inside. Write your music on pages engraved to **LilyPond quality**, the
standard the finest open-source engraving is measured by, press Space, and
hear it played back like a finished mockup: phrased, balanced and alive,
with singers who sing the words you typed. There is nothing to download,
set up or route. When you want more, it is also a full DAW for your own
CLAP and VST3 instruments, effects and recordings.

Corinzia runs on **macOS, Windows and Linux**.

It also writes **Byzantine chant** alongside Western music, and sings it
back in the true intervals of each mode.

![A Festival Prelude for full orchestra, the piece Corinzia opens with](docs/screenshots/orchestra.png)

> **Beta.** Corinzia is ready for real work and still moving fast. Projects
> from earlier versions keep opening, but keep MusicXML exports of anything
> important while the file format settles.

## An orchestra that plays what you write

Corinzia's playback engine was built for one job: making a score sound like
real players the moment you write it. There are no sample libraries to
install, no gigabytes to download and no articulations to wire up. Every
staff finds its sound from the instrument's name, and the whole orchestra
plays in real time on an ordinary four-core computer.

* **Strings that are really bowed (Strings engine integration).** Built on
  the [Strings](https://github.com/kenotron-ms/strings-vst) physical model
  by kenotron-ms, ported into Corinzia's own engine. Every violin, viola, cello and double
  bass is a physical model of the real instrument: four strings, a bow that
  grips the string and lets it slip, and a body that resonates, with the
  open strings ringing along. Attacks catch, a slur carries on the moving
  string, pizzicato plucks it and col legno taps it with the wood, a
  tremolo strokes it back and forth, and sul ponticello, sul tasto and con
  sordino change how it is played.
* **Sections, not single instruments.** A section is as many players as you
  say: fourteen first violins are fourteen players, each with their own
  instrument, tuning, vibrato speed and entry, so the section sounds as
  large as it is. Chamber music gets soloists.
* **A piano that is really a piano.** The piano is the physical piano
  engine of [unsampled-piano](https://github.com/mgth/unsampled-piano) by
  Mathieu Grenet: hammers striking stiff strings, dampers, and a shared
  soundboard, so chords bloom and the open strings ring in sympathy under
  the pedal. The pedal marks in your score press its sustain pedal. Many
  thanks to its author for releasing it as free software (GPL-3.0-or-later).
* **A drum kit that is really a kit.** The drums are
  [StruckKit](https://github.com/GitHuhl/StruckKit) by Eric Kampman (MIT):
  heads, shells, snare wires, cymbals and the air between the hi-hat's
  cymbals are all simulated, and one drum's hit sets the others ringing.
  In the Drum Room each drum is heard from where it stands in the kit.
* **Winds and brass, measured.** Each woodwind and brass sound is shaped by
  measurements of real players (how bright a trumpet gets as it swells to
  fortissimo, why a clarinet sounds hollow in its low register), with a
  physical model of the reed or lips for every attack and slurred join,
  and the breath noise of a real player.
* **Balanced like a real orchestra.** With every fader at 0 dB, the brass can
  drown the flutes at fortissimo, a solo violin sits under the section, and
  a pianissimo clarinet fades to almost nothing.
* **Played the way it's written.** Staccato is short whatever the tempo,
  accents bite and settle, an *sfz* or *fp* strikes and falls away, and
  down-bows and up-bows alternate. Hairpins swell through held notes, slurs
  join without a new attack, glissandi slide, trills and tremolos are
  played, fermatas are held, and pizz., con sordino, col legno and
  flutter-tonguing change the sound.
* **Phrased like a musician.** Turn on Phrasing and Corinzia shapes each
  phrase, leans on downbeats and melodic peaks, and slows the final bar, as
  players do. No player sits exactly on the beat: each drifts a little
  ahead and behind, in the way of their instrument. Turn it off to hear
  exactly what's on the page.

Open Corinzia and it greets you with *A Festival Prelude*, a short original
piece for full orchestra: long string lines, woodwind solos over
pizzicato, racing strings under brass fanfares, and a brass chorale to
finish. Press Space.

### Demo pieces to hear right away

The **Demos** menu in the toolbar opens a short piece in each style, ready
to play:

* *A Festival Prelude*, for full orchestra;
* *Old Hundredth*, the 16th-century psalm tune for SATB choir, two verses
  sung under a repeat;
* *Who Has Seen the Wind?*, Christina Rossetti's poem for boy soprano and
  piano;
* *Scherzino*, for string quartet: staccato, pizzicato and a tremolo trio;
* *Café at Dusk*, a bossa nova for flute, piano, bass and drums, in a jazz
  font;
* the first movement of Beethoven's String Quartet Op. 18 No. 1;
* a Byzantine chant in the first mode;
* *Night Drive*, hard rock for electric bass and drum kit: toms, ride,
  crashes, a china and choked cymbals.

Each opens as a new score: change anything, hear it, save it as your own.

## Singers who sing your words (CHIMERA engine integration)

Type lyrics under a vocal part and Corinzia sings them. Each singer is a
simulated human voice, with lungs, vocal folds, throat, tongue and lips,
shaping the consonants and vowels of the actual words: no "aah" pad, no
phoneme spelling.

* **Words, not syllables.** Corinzia reads each word whole ("glo-ry" is
  sung as *glory*), then shares it out over the notes as you wrote it.
  Extenders hold the vowel through a melisma, rests are breaths, and the
  second time through a repeat sings verse 2.
* **The right voice for the part.** Sopranos and altos sing with a
  woman's voice, tenors, baritones and basses with a man's, and a boy
  soprano or a boys' or children's choir with a child's.
* **Choirs that sound like choirs.** A choir is several singers on each
  line, each a little apart in pitch and timing; on a shared staff, each
  voice and each note of a chord is its own line.
* **In balance with the orchestra.** Voices sit with the instruments at
  every dynamic, in playback and in the exported audio.

![Old Hundredth for SATB choir, two verses under a repeat](docs/screenshots/choir.png)

## LilyPond-quality engraving

Corinzia's pages are engraved to the standard of LilyPond, the program
engravers and publishers hold up as the benchmark for beautiful music
typesetting. Its engraver is built on LilyPond's rules and, more and more,
on LilyPond's own algorithms: the same decisions, made the same way, every
time you type a note.

* **Slurs, beams and ties by LilyPond's own methods.** Every possible slur
  and beam is shaped by LilyPond's laws and scored by its rules, and the
  best one wins; ties split up and down through a chord as LilyPond sets
  them.
* **Everything in its place.** Accidentals stack in LilyPond's order,
  rests step aside for another voice, articulations sit at LilyPond's
  distances, tuplet brackets slope with the notes, and dynamics and
  hairpins sit as close to the staff as LilyPond puts them.
* **Spacing with LilyPond's proportions.** Notes take room by their length,
  lines are broken and justified the way LilyPond breaks them, and pages
  are filled with LilyPond's own system spacing.
* **Live, as you write.** Corinzia re-engraves the page the instant you
  change a note, and PDFs come straight from the same engraver, so what you
  see is exactly what prints.

![A Beethoven string quartet engraved in Corinzia](docs/screenshots/quartet.png)

### Everything a score needs

* **Lines and ornaments:** trills with their wavy lines, glissandi
  (straight or wavy, with "gliss." along them where it fits), tremolos of
  one to four strokes on a note or between two, let-ring ties, and
  cresc., dim., rit. and accel. written out in words with dashes.
* **Shorthand:** one-, two- and four-bar repeats, and slash notation for
  rhythm sections.
* **Harmony:** chord symbols written as you'd say them ("F#m7b5/E"),
  guitar chord diagrams, figured bass, Roman numeral analysis and harp
  pedal diagrams.
* **Songs:** lyrics in several verses, with hyphens and extenders.
* **Staves:** small staves for cues and solos, ossias, empty staves hidden
  in full scores, courtesy key and time signatures and courtesy
  accidentals, every clef, and common and cut time.

![Handel's "Lascia ch'io pianga": voice and piano, with two verses of lyrics](docs/screenshots/aria.png)

![A lead sheet with chord symbols and two verses](docs/screenshots/leadsheet.png)

### Your house style

* **Ten music fonts:** Bravura, Leland, Petaluma (handwritten), Gootville,
  MuseJazz, LilyPond's Emmentaler, and MakeMusic's Finale Maestro, Finale
  Broadway, Finale Jazz and Finale Ash, all built in. Change the font and
  the whole score follows.
* **Text fonts to match:** Edwin, Academico, FreeSerif, FreeSans, Campania
  for Roman numerals, and the text companions of the music fonts, also
  built in, so a PDF looks the same on every computer. Set each kind of
  text's size and style: title, tempo, expression, lyrics, chord symbols
  and more.
* **Pages your way:** bar numbers on every system, every five or ten bars,
  or every bar, boxed if you like; running headers and footers with the
  title, part and page filled in; a title page; and text frames, pictures
  and blank pages between the systems.

![Café at Dusk, a bossa nova in the MuseJazz font, with chord symbols](docs/screenshots/jazz.png)

## Every way you need to see it

Flip between printed pages and one endless Panorama strip for writing,
scrolled in any direction and zoomed with Ctrl+wheel or a pinch on a
touchscreen. Each player gets
their own part, laid out on its own pages with multi-bar rests, ready to
hand out.

![The quartet in Panorama view](docs/screenshots/quartet-panorama.png)

![The first violin's part](docs/screenshots/quartet-part.png)

## Recorded in a real room

Every score is a recording session. In the Room tab your players sit in a
virtual studio, chamber hall, concert hall or church, seated the way an
orchestra sits, and they're recorded the way orchestras are: a tree of
three microphones over the podium, plus a close microphone on every
instrument. Each microphone is its own channel in the mixer. Sound travels
at its real speed, bounces off the room's walls and floor, and fills the
room for as long as that room rings. Drag any player to a new seat and hear
the difference.

When a drum kit is among the players, a **Drum Room** tab appears: the kit
is recorded in a room of its own (a dead booth, a studio live room, a big
wooden room or a stone room) through the usual drum microphones (kick,
snare, hi-hat, toms, a pair of overheads and a room pair), each on its own
channel, so how wet or dry the drums sound comes from where the
microphones stand.

![The Room tab: an orchestra seated in a concert hall, with its three-mic tree](docs/screenshots/room.png)

## A real mixing desk behind the score

Switch to the Mix tab and your score becomes a session. Each player is a
track with Corinzia's own instrument or a plugin of yours, with effects,
sends, buses and automation. Drop in recordings, and export the whole thing
as a finished WAV, WavPack or MP3 file.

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
* **Recordings on your beat grid.** Pin any moment of a clip with a stretch
  marker and drag it onto the beat; the sound either side stretches to
  follow, keeping its pitch (or changing like tape, if you prefer). Or let
  "Stretch to the beat" find the recording's beats and put every one on the
  score's.
* **Or the score follows the recording.** Point Corinzia at a recorded
  performance and the score's tempo bends to match it, beat by beat, so
  the orchestra plays along with the take.
![A loop stretched onto the score's beat, its stretch markers on the grid](docs/screenshots/stretch.png)

* **Finished files:** export the mix as WAV, as WavPack (lossless, about
  half the size) or as MP3 (to share), or one stem per track, with the
  loudness (LUFS) and true peak measured as broadcast standards do.

## It plays along with you

Play chords on a MIDI keyboard and Corinzia hears them as you go, naming
the chord, its place in the key, and the key itself. Keep melodies, bass
lines and riffs from your scores in the motif bank, then choose some for
an accompaniment and Corinzia plays them in tempo, every note fitted to the
chord under your hands.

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
keyboard; or keep the floating keypad open for durations, accidentals,
articulations and voices a click away. Up to four voices share a staff,
each in its own colour so you always know which one you are writing, and
notes and whole passages move between them. Start a new score from an
ensemble in seconds, and find every shortcut a keystroke away (F1).

![The floating keypad, with notes coloured by voice](docs/screenshots/keypad.png)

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
and from other notation programs. Open and save LilyPond `.ly` files too,
or type LilyPond straight into the score. Export PDF (score and parts),
MIDI, and audio as WAV, WavPack or MP3.

## Download

Corinzia is available for macOS, Windows and Linux. Every build is on
[Releases](https://github.com/githuhl/corinzia/releases).

**macOS:** download `Corinzia-…-macos-arm64.zip` (Apple silicon, macOS 11
or later), unzip it and move `Corinzia.app` to Applications. The app is not
notarized yet, so the first time right-click it and choose **Open**. Sound
goes through CoreAudio and MIDI keyboards through CoreMIDI, and it finds
your CLAP and VST3 plugins in `~/Library/Audio/Plug-Ins` and
`/Library/Audio/Plug-Ins`.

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

Or install the Flatpak bundle, `Corinzia-…-x86_64.flatpak`, which pulls in
the freedesktop runtime from Flathub:

```bash
flatpak install --user Corinzia-*-x86_64.flatpak
flatpak run io.github.githuhl.corinzia
```

**Windows:** download `Corinzia-…-x86_64-windows.zip`, unzip it and run
`corinzia.exe`. Sound goes through WASAPI, and it finds your CLAP and VST3
plugins in their usual folders.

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

*Screenshots show Corinzia's demo pieces (original music, and public-domain
tunes and poems) and public-domain works (Beethoven, Handel, Stephen
Foster) from the music21 corpus. The built-in instruments'
tone colours were measured from the University of Iowa Musical Instrument
Samples.*

## Fonts, licences and trademarks

The music and text fonts built into Corinzia are free fonts, each shipped
unmodified with its licence beside it in [`assets/fonts`](assets/fonts):
Bravura, Petaluma and Academico (Steinberg), Leland and Edwin (MuseScore),
Gootville, MuseJazz, Emmentaler (GNU LilyPond), GNU FreeFont's FreeSerif and
FreeSans, Campania, and MakeMusic's Finale Maestro, Finale Broadway, Finale
Jazz and Finale Ash with their text fonts. The MakeMusic fonts are used
under the SIL Open Font License 1.1, as MakeMusic released them on its
[Fonts and Licensing Information](https://makemusic.zendesk.com/hc/en-us/articles/1500013053461-MakeMusic-Fonts-and-Licensing-Information)
page; their licence and Reserved Font Names are in
[`assets/fonts/finale/OFL.txt`](assets/fonts/finale/OFL.txt) and
[`assets/fonts/text/finale/OFL.txt`](assets/fonts/text/finale/OFL.txt).
Other code and libraries Corinzia builds on are listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Corinzia is an independent project. It is not affiliated with, sponsored
or endorsed by any of the companies or projects named here, and names them
only to say what it works with or includes. Finale and MakeMusic are
trademarks of MakeMusic, Inc. MuseScore is a trademark of MuseScore BVBA.
VST is a trademark of Steinberg Media Technologies GmbH, registered in
Europe and other countries. Linux is the registered trademark of Linus
Torvalds in the U.S. and other countries. Windows is a trademark of the
Microsoft group of companies. macOS is a trademark of Apple Inc.,
registered in the U.S. and other countries and regions. Ubuntu is a registered trademark of
Canonical Ltd. Debian is a registered trademark of Software in the Public
Interest, Inc. Fedora is a trademark of Red Hat, Inc. All other product
names, font names (including Reserved Font Names under the SIL Open Font
License), logos and trademarks, including those of CLAP, WavPack, MP3,
PipeWire, AppImage and the University of Iowa, belong to their respective
owners.
