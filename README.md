# Corinzia

[![Listed on Remade](https://remade.wiki/badges/listed-on-remade.svg)](https://remade.wiki/projects/corinzia/)

Corinzia is a music notation program with built-in playback. Its engraver
follows LilyPond's rules and algorithms, and its instruments and voices are
physical models, so a score plays back without sample libraries or setup.
It is also a DAW for CLAP and VST3 plugins and audio recordings. It runs on
macOS, Windows and Linux.

![A Festival Prelude for full orchestra](docs/screenshots/orchestra.png)

> **Beta.** Usable for real work, but the file format is still changing.
> Keep MusicXML exports of anything important.

## Playback

Each staff picks its sound from the instrument name. Strings are bowed
physical models, sections are made of individual players, and articulations,
dynamics, slurs and other markings in the score affect how notes are played.
Optional phrasing adds musical shaping and small timing variations.

Lyrics under a vocal part are sung by simulated voices, with verses
following repeats. Players sit in a simulated room (studio, hall or church)
recorded through a Decca tree and close mics; drum kits get their own Drum
Room with standard drum mics.

The **Demos** menu has short pieces for orchestra, choir, voice and piano,
string quartet, jazz combo, rock band and Byzantine chant.

Built-in instruments come from these projects:

* Strings: [Strings](https://github.com/kenotron-ms/strings-vst) by kenotron-ms
* Piano: [unsampled-piano](https://github.com/mgth/unsampled-piano) by Mathieu Grenet (GPL-3.0-or-later)
* Drums: [StruckKit](https://github.com/GitHuhl/StruckKit) by Eric Kampman (MIT)
* Voices: [CHIMERA](https://github.com/jamesondh/chimera-vocal-synth) by Jameson Hodge (MIT)

Built-in effects also include HDS's effect collection (compressors, EQs,
filters, delays, reverbs, amp and cabinet tones, pitch correction) from
[HDS](https://github.com/GitHuhl/HDS).

Wind and brass timbres were measured from the University of Iowa Musical
Instrument Samples.

## Notation

Slurs, beams, ties, accidentals, spacing, line breaks and page layout are
ported from LilyPond, and the page re-engraves as you type. Corinzia covers
the usual notation (multiple voices, lyrics, chord symbols and diagrams,
figured bass, Roman numerals, repeats, slashes, cues, ossias, parts) and
also Byzantine chant, which is played back in the intervals of its mode.
It ships with ten music fonts and matching text fonts. Scores can be viewed
as pages or as a continuous Panorama strip.

![A Beethoven string quartet engraved in Corinzia](docs/screenshots/quartet.png)

## Mixing

The Mix tab turns the score into a session: tracks, buses, sends,
automation, built-in effects, CLAP/VST3 plugins with expression maps, and
audio tracks with editing and time-stretching to the beat grid. Export to
WAV, WavPack or MP3, as a mix or stems, with LUFS and true-peak metering.

![The Mix tab](docs/screenshots/mix.png)

## Other features

* MIDI input with live chord and key detection, and a motif bank for
  accompaniment.
* A command language for every edit, also available to AI assistants over MCP.
* Import and export of MusicXML (including `.mxl`) and LilyPond `.ly`;
  export to PDF and MIDI.

## Download

Builds are on [Releases](https://github.com/githuhl/corinzia/releases).

* **macOS** (Apple silicon, 11+): unzip `Corinzia-…-macos-arm64.zip` and
  move `Corinzia.app` to Applications. It isn't notarized yet, so open it
  the first time with right-click → **Open**.
* **Linux** (most distributions from 2020 on, PipeWire): make
  `Corinzia-…-x86_64.AppImage` executable and run it, or install the
  Flatpak with `flatpak install --user Corinzia-*-x86_64.flatpak`.
* **Windows**: unzip `Corinzia-…-x86_64-windows.zip` and run `corinzia.exe`.

Corinzia is free software under the [GNU AGPL, version 3](LICENSE) or later.

## Learn more

* [User guide](docs/GUIDE.md)
* [Developing Corinzia](docs/DEVELOPING.md)
* [Report a bug](https://github.com/githuhl/corinzia/issues)

Screenshots show Corinzia's demo pieces and public-domain works from the
music21 corpus.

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
