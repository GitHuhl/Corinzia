Text fonts for the engraving (Layout → Font and text → Text font), each
with its licence beside it:

- `edwin/`: Edwin (regular, italic, bold, bold italic), by MuseScore; SIL OFL
  1.1. The default.
- `academico/`: Academico (regular, bold), by Steinberg; SIL OFL 1.1.
- `petalumascript/`: Petaluma Script, by Steinberg; SIL OFL 1.1 (handwritten,
  to go with Petaluma).
- `musejazztext/`: MuseJazz Text, by Abraham Lee; SIL OFL 1.1 (to go with
  MuseJazz).
- `finale/`: MakeMusic's Finale Maestro Text (four styles), Finale Broadway
  Text, Finale Jazz Text and Finale Ash Text; SIL OFL 1.1 with the Reserved
  Font Names in OFL.txt, released on MakeMusic's "Fonts and Licensing
  Information" page (https://makemusic.zendesk.com/hc/en-us/articles/1500013053461-MakeMusic-Fonts-and-Licensing-Information). (The files' own name tables still carry an older
  EULA notice, as the music fonts' do; MakeMusic's OFL release covers them.)

- `freefont/`: GNU FreeFont's FreeSerif (four styles) and FreeSans, as
  MuseScore ships them; GNU GPL v3 or later with the font embedding exception
  (LICENSE.txt, full GPL in COPYING), so documents made with them, PDFs
  included, are not covered by the GPL.
- `campania/`: Campania, by Marc Sabatella, for Roman numeral analysis, as
  MuseScore ships it; SIL OFL 1.1 with the Reserved Font Name "Campania".

The first five are as packaged on npm (`@vexflow-fonts/…`), the last two as
in MuseScore's source (`fonts/`); all unmodified, under their own names.

MuseScore also ships "Text" companions of the music fonts (Bravura Text,
Leland Text, Petaluma Text, Gootville Text, MScore Text). They hold music
symbols only, no letters, so they can't set titles or lyrics and aren't
offered here; the music font itself already draws those symbols. Styles a family lacks are drawn from its regular face (slanted for
italic, heavier for bold).
