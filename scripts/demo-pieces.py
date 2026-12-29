#!/usr/bin/env python3
"""Writes Corinzia's demo pieces (besides "A Festival Prelude") as MusicXML,
into assets/demo/: short pieces in different styles, to hear what the
built-in instruments and voices do.

    python3 scripts/demo-pieces.py

- old-hundredth.musicxml: "Old Hundredth" for SATB choir, two verses. The
  tune (Genevan Psalter, 1551) and William Kethe's words (1561) are in the
  public domain; the harmony is written for Corinzia.
- who-has-seen-the-wind.musicxml: "Who Has Seen the Wind?" for boy soprano
  and piano. Christina Rossetti's poem (1872) is in the public domain; the
  music is written for Corinzia.
- scherzino.musicxml: "Scherzino" for string quartet, written for Corinzia.
- cafe-at-dusk.musicxml: "Café at Dusk", a bossa nova for flute, piano,
  bass and drums, written for Corinzia.
- night-drive.musicxml: "Night Drive", a hard rock piece for electric guitar,
  electric bass and drum kit, written for Corinzia: the kit's toms, ride, crashes (some
  choked) and china.

The music written for Corinzia is dedicated to the public domain (CC0).

A bar is a list of events (pitch, sixteenths, marks...). Pitch: "D5",
"F#4+A4" (a chord), "r", or a drum name. Marks: "(" ")" slur, "." staccato,
">" accent, "-" tenuto, "~" tremolo, "^" fermata, a dynamic ("p", "ff"...),
"<" ">>" "|" crescendo / diminuendo / end of hairpin (before the note),
"T:text" words above the staff, "tie" "untie" a tie from / into the note,
"choke" a cymbal choke, "L:syl" a lyric syllable ("L:peo-" goes on to the next, "L:dwell_" holds an
extender), "H:Fmaj7" a chord symbol at the note.
"""
import os
from xml.sax.saxutils import escape

OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "assets", "demo")
TYPES = {1: ("16th", 0), 2: ("eighth", 0), 3: ("eighth", 1), 4: ("quarter", 0), 6: ("quarter", 1), 8: ("half", 0), 12: ("half", 1), 16: ("whole", 0)}
DYNAMICS = {"ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "sfz", "fp"}
CLEFS = {"treble": ("G", 2, 0), "treble8": ("G", 2, -1), "bass": ("F", 4, 0), "alto": ("C", 3, 0), "perc": ("percussion", 2, 0)}
# Drum sounds: (display step, octave, General MIDI key, notehead)
DRUMS = {"kick": ("F", 4, 36, None), "stick": ("C", 5, 37, "x"), "hat": ("G", 5, 42, "x")}
# The rest of the kit, at the drum set's staff positions (the catalog's).
ROCK_DRUMS = dict(DRUMS, snare=("C", 5, 38, None), floor=("A", 4, 41, None), lowtom=("D", 5, 45, None), hightom=("E", 5, 48, None),
                  ride=("F", 5, 51, "x"), openhat=("A", 5, 46, "circle-x"), crash=("B", 5, 49, "x"), china=("C", 6, 52, "x"))
KINDS = {"": "major", "maj7": "major-seventh", "m7": "minor-seventh", "7": "dominant", "m6": "minor-sixth", "6": "major-sixth", "m": "minor"}


def pitch_xml(p):
    step, rest = p[0], p[1:]
    alter = 1 if rest.startswith("#") else -1 if rest.startswith("b") else 0
    octave = int(rest.lstrip("#b"))
    return f"<pitch><step>{step}</step>{f'<alter>{alter}</alter>' if alter else ''}<octave>{octave}</octave></pitch>"


def direction(inner, placement="below", staff=1, extra=""):
    return f'<direction placement="{placement}"><direction-type>{inner}</direction-type><staff>{staff}</staff>{extra}</direction>'


def harmony(sym):
    root, rest = sym[0], sym[1:]
    alter = ""
    if rest[:1] in ("b", "#"):
        alter = f"<root-alter>{-1 if rest[0] == 'b' else 1}</root-alter>"
        rest = rest[1:]
    return f'<harmony><root><root-step>{root}</root-step>{alter}</root><kind text="{escape(rest)}">{KINDS[rest]}</kind></harmony>'


def events_xml(events, staff, voice, verse_of, drums=DRUMS):
    """A voice's events in a bar (its directions before each note)."""
    out, total = [], 0
    for ev in events:
        p, dur, marks = ev[0], ev[1], ev[2:]
        total += dur
        for m in marks:
            if m in DYNAMICS:
                out.append(direction(f"<dynamics><{m}/></dynamics>", "below", staff))
            elif m == "<":
                out.append(direction('<wedge type="crescendo"/>', "below", staff))
            elif m == ">>":
                out.append(direction('<wedge type="diminuendo"/>', "below", staff))
            elif m == "|":
                out.append(direction('<wedge type="stop"/>', "below", staff))
            elif m.startswith("T:"):
                out.append(direction(f"<words>{escape(m[2:])}</words>", "above", staff))
            elif m.startswith("H:"):
                out.append(harmony(m[2:]))
        typ, dots = TYPES[dur]
        notations = []
        if "choke" in marks:
            notations.append('<technical><stopped smufl="pictChokeCymbal"/></technical>')
        arts = [a for a, k in (("staccato", "."), ("accent", ">"), ("tenuto", "-")) if k in marks]
        if arts:
            notations.append("<articulations>" + "".join(f"<{a}/>" for a in arts) + "</articulations>")
        if "untie" in marks:
            notations.append('<tied type="stop"/>')
        if "tie" in marks:
            notations.append('<tied type="start"/>')
        if "(" in marks:
            notations.append('<slur type="start" number="1"/>')
        if ")" in marks:
            notations.append('<slur type="stop" number="1"/>')
        if "^" in marks:
            notations.append("<fermata/>")
        if "~" in marks:
            notations.append('<ornaments><tremolo type="single">3</tremolo></ornaments>')
        nxml = f"<notations>{''.join(notations)}</notations>" if notations else ""
        ties = ('<tie type="stop"/>' if "untie" in marks else "") + ('<tie type="start"/>' if "tie" in marks else "")
        lyrics = []
        for k, m in enumerate([m for m in marks if m.startswith("L:")]):
            syl = m[2:]
            extend = syl.endswith("_")
            syl = syl.rstrip("_")
            hyphen_after = syl.endswith("-")
            syl = syl.rstrip("-")
            before = verse_of.get(k, False)
            kind = ("middle" if before else "begin") if hyphen_after else ("end" if before else "single")
            verse_of[k] = hyphen_after
            lyrics.append(f'<lyric number="{k + 1}"><syllabic>{kind}</syllabic><text>{escape(syl)}</text>{"<extend/>" if extend else ""}</lyric>')
        tail = f"<duration>{dur}</duration>{ties}<voice>{voice}</voice><type>{typ}</type>" + "<dot/>" * dots
        if p == "r":
            whole = ' measure="yes"' if dur == 16 and len(events) == 1 else ""
            out.append(f"<note><rest{whole}/>{tail}<staff>{staff}</staff>{nxml}</note>")
            continue
        for i, q in enumerate(p.split("+")):
            chord = "<chord/>" if i else ""
            if q in drums:
                step, octave, key, head = drums[q]
                body = f"<unpitched><display-step>{step}</display-step><display-octave>{octave}</display-octave></unpitched>"
                inst = f'<instrument id="D{key}"/>'
                notehead = f"<notehead>{head}</notehead>" if head else ""
                stem = "<stem>down</stem>" if voice == 2 else "<stem>up</stem>"
                out.append(f"<note>{chord}{body}<duration>{dur}</duration>{inst}<voice>{voice}</voice><type>{typ}</type>{'<dot/>' * dots}{stem}{notehead}<staff>{staff}</staff>{nxml if i == 0 else ''}</note>")
            else:
                out.append(f"<note>{chord}{pitch_xml(q)}{tail}<staff>{staff}</staff>{nxml if i == 0 else ''}{''.join(lyrics) if i == 0 else ''}</note>")
    return out, total


def piece(path, title, composer, meter, fifths, tempi, parts, lyricist="", repeat=None, rehearsal=None, credit="", pickup=0, drum_set=DRUMS, octave_down=()):
    """`parts`: (name, abbr, staves, drums) with staves a list of (clef,
    voices) and a voice a list of bars. `tempi`: {bar: (bpm, words)}.
    `repeat`: (first bar, last bar) repeated once. `pickup`: the first
    bar's length (sixteenths) when it is an upbeat. `drum_set`: the drum
    sounds a drum part may use. `octave_down`: the parts that sound an
    octave below their written notes."""
    beats, beat_type = meter
    bar_len = beats * 16 // beat_type
    xml = ['<?xml version="1.0" encoding="UTF-8"?>', '<score-partwise version="3.1">',
           f"<work><work-title>{escape(title)}</work-title></work>",
           "<identification>" + f'<creator type="composer">{escape(composer)}</creator>' + (f'<creator type="lyricist">{escape(lyricist)}</creator>' if lyricist else "") + f"<rights>{escape(credit or 'Public domain (CC0)')}</rights></identification>",
           "<part-list>"]
    for i, (name, abbr, _, drums) in enumerate(parts):
        insts = ""
        if drums:
            insts = "".join(f'<score-instrument id="D{k}"><instrument-name>{n}</instrument-name></score-instrument>' for n, (_, _, k, _) in drum_set.items())
            insts += "".join(f'<midi-instrument id="D{k}"><midi-channel>10</midi-channel><midi-unpitched>{k + 1}</midi-unpitched></midi-instrument>' for _, (_, _, k, _) in drum_set.items())
        xml.append(f'<score-part id="P{i + 1}"><part-name>{escape(name)}</part-name><part-abbreviation>{escape(abbr)}</part-abbreviation>{insts}</score-part>')
    xml.append("</part-list>")
    n_bars = None
    for i, (name, _, staves, _) in enumerate(parts):
        counts = {len(v) for _, voices in staves for v in voices}
        assert len(counts) == 1, f"{name}: bars {counts}"
        n = counts.pop()
        n_bars = n_bars or n
        assert n == n_bars, f"{name}: {n} bars, not {n_bars}"
        xml.append(f'<part id="P{i + 1}">')
        verses = {}
        for b in range(n):
            out = []
            if repeat and b + 1 == repeat[0]:
                out.append('<barline location="left"><bar-style>heavy-light</bar-style><repeat direction="forward"/></barline>')
            if b == 0:
                clefs = "".join(f'<clef number="{s + 1}"><sign>{CLEFS[c][0]}</sign><line>{CLEFS[c][1]}</line>{f"<clef-octave-change>{CLEFS[c][2]}</clef-octave-change>" if CLEFS[c][2] else ""}</clef>' for s, (c, _) in enumerate(staves))
                key = "" if staves[0][0] == "perc" else f"<key><fifths>{fifths}</fifths></key>"
                xml_staves = f"<staves>{len(staves)}</staves>" if len(staves) > 1 else ""
                transpose = "<transpose><diatonic>0</diatonic><chromatic>0</chromatic><octave-change>-1</octave-change></transpose>" if name in octave_down else ""
                out.append(f"<attributes><divisions>4</divisions>{key}<time><beats>{beats}</beats><beat-type>{beat_type}</beat-type></time>{xml_staves}{clefs}{transpose}</attributes>")
            if i == 0 and rehearsal and b + 1 in rehearsal:
                out.append(direction(f"<rehearsal>{rehearsal[b + 1]}</rehearsal>", "above"))
            if i == 0 and b + 1 in tempi:
                bpm, words = tempi[b + 1]
                # The metronome mark only where the speed changes.
                earlier = [tempi[k][0] for k in tempi if isinstance(k, int) and k < b + 1]
                metronome = "" if earlier and earlier[-1] == bpm else f"<metronome><beat-unit>quarter</beat-unit><per-minute>{bpm}</per-minute></metronome>"
                inner = (f"<words>{escape(words)}</words>" if words else "") + metronome
                out.append(direction(inner, "above", 1, f'<sound tempo="{bpm}"/>'))
            first = True
            for s, (_, voices) in enumerate(staves):
                for v, bars in enumerate(voices):
                    if not first:
                        out.append(f"<backup><duration>{pickup if b == 0 and pickup else bar_len}</duration></backup>")
                    first = False
                    evs, total = events_xml(bars[b], s + 1, len(voices) and (s * 4 + v + 1), verses.setdefault((s, v), {}), drum_set)
                    want = pickup if b == 0 and pickup else bar_len
                    assert total == want, f"{name} bar {b + 1}: {total} sixteenths, not {want}"
                    out.extend(evs)
            if repeat and b + 1 == repeat[1]:
                out.append('<barline location="right"><bar-style>light-heavy</bar-style><repeat direction="backward"/></barline>')
            elif b + 1 == n:
                out.append('<barline location="right"><bar-style>light-heavy</bar-style></barline>')
            number = b if pickup else b + 1
            implicit = ' implicit="yes"' if pickup and b == 0 else ""
            xml.append(f'<measure number="{number}"{implicit}>{"".join(out)}</measure>')
        xml.append("</part>")
    xml.append("</score-partwise>")
    with open(os.path.join(OUT, path), "w") as f:
        f.write("\n".join(xml) + "\n")


def bars(n, bar):
    return [list(bar) for _ in range(n)]


def q(*notes, d=4):
    """Notes of one length: q("G4", "A4") is two quarters."""
    return [(n, d) for n in notes]


# ------------------------------------------------------------ Old Hundredth --
def old_hundredth():
    # 32 notes, four lines of eight, in quarters; each line's last note held
    # (a fermata), the last a half note. Soprano, alto, tenor, bass.
    S = "G4 G4 F#4 E4 D4 G4 A4 B4 B4 B4 B4 A4 G4 C5 B4 A4 G4 A4 B4 A4 G4 E4 F#4 G4 D4 B4 G4 A4 C5 B4 A4 G4".split()
    A = "D4 D4 D4 B3 B3 E4 F#4 D4 G4 G4 G4 F#4 E4 E4 G4 F#4 D4 D4 D4 D4 E4 C4 D4 D4 B3 D4 E4 F#4 E4 G4 F#4 D4".split()
    T = "B3 B3 A3 G3 G3 C4 D4 B3 D4 E4 D4 D4 B3 C4 D4 D4 B3 A3 G3 F#3 B3 G3 A3 B3 G3 G3 B3 D4 A3 D4 C4 B3".split()
    B = "G2 G2 D3 E3 B2 C3 D3 G2 G2 E3 D3 D3 E3 C3 D3 D3 G2 F#2 G2 D3 E3 C3 D3 G2 G2 B2 E3 D3 C3 D3 D3 G2".split()
    v1 = "All peo- ple that on earth do dwell, Sing to the Lord with cheer- ful voice; Him serve with fear, his praise forth tell; Come ye be- fore him and re- joice.".split()
    v2 = "The Lord, ye know, is God in- deed; With- out our aid he did us make; We are his folk, he doth us feed, And for his sheep he doth us take.".split()
    assert len(v1) == len(v2) == 32

    def line(pitches, lyrics):
        evs = []
        for k, p in enumerate(pitches):
            dur = 8 if k == 31 else 4
            marks = []
            if lyrics:
                marks += ["L:" + lyrics[0][k], "L:" + lyrics[1][k]]
            if k % 8 == 7:
                marks.append("^")
            if k == 0:
                marks.append("mf")
            if k == 24:
                marks.append("<")
            if k == 28:
                marks.append("|")
            evs.append((p, dur, *marks))
        # A pickup of one quarter, then bars of four.
        out = [[evs[0]]]
        rest = evs[1:]
        while rest:
            bar, n = [], 0
            while rest and n < 16:
                bar.append(rest.pop(0))
                n += bar[-1][1]
            out.append(bar)
        return out

    words = (v1, v2)
    parts = [
        ("Soprano", "S.", [("treble", [line(S, words)])], False),
        ("Alto", "A.", [("treble", [line(A, words)])], False),
        ("Tenor", "T.", [("treble8", [line(T, words)])], False),
        ("Bass", "B.", [("bass", [line(B, words)])], False),
    ]
    piece("old-hundredth.musicxml", "Old Hundredth", "Genevan Psalter, 1551; harmony by Corinzia", (4, 4), 1, {1: (84, "Moderato")}, parts, lyricist="William Kethe, 1561", repeat=(1, 9), credit="Public domain", pickup=4)


# ----------------------------------------------------- Who Has Seen the Wind --
def wind():
    # 3/4: a bar is 12 sixteenths. The voice, then the piano's two hands.
    D = lambda p, *m: [(p, 12) + m]  # a dotted half
    rest = [("r", 12)]
    lines1 = [
        [("B4", 8, "L:Who", "mp"), ("A4", 4, "L:has")], [("G4", 8, "L:seen"), ("A4", 4, "L:the")], D("B4", "L:wind?"),
        [("D5", 8, "L:Nei-"), ("C5", 4, "L:ther")], [("B4", 8, "L:I"), ("A4", 4, "L:nor")], D("A4", "L:you:"),
        [("D4", 4, "L:But"), ("G4", 4, "L:when"), ("A4", 4, "L:the")], [("B4", 8, "L:leaves", "<"), ("C5", 4, "L:hang")], [("D5", 4, "L:trem-", "|"), ("C5", 4, "L:bling,"), ("A4", 4, "L:The")],
        [("B4", 8, "L:wind", ">>"), ("A4", 4, "L:is")], [("G4", 8, "L:pass-"), ("A4", 4, "L:ing", "|")], D("G4", "L:through."),
    ]
    lines2 = [
        [("B4", 8, "L:Who", "mf"), ("A4", 4, "L:has")], [("G4", 8, "L:seen"), ("A4", 4, "L:the")], D("B4", "L:wind?"),
        [("E5", 8, "L:Nei-"), ("D5", 4, "L:ther")], [("C5", 8, "L:you"), ("B4", 4, "L:nor")], D("A4", "L:I:"),
        [("D4", 4, "L:But"), ("G4", 4, "L:when"), ("A4", 4, "L:the")], [("B4", 4, "L:trees", "<"), ("C5", 4, "L:bow"), ("D5", 4, "L:down")], [("E5", 4, "L:their", "|", "f"), ("D5", 4, "L:heads,"), ("B4", 4, "L:The", ">>")],
        [("B4", 8, "L:wind"), ("A4", 4, "L:is")], [("G4", 8, "L:pass-"), ("A4", 4, "L:ing", "|", "p")], [("G4", 12, "L:by.", "^")],
    ]
    voice = [rest, rest] + lines1 + lines2 + [rest, rest]
    # Harmony per bar: (left hand, right-hand chord)
    G, C, D7, Em, D, Am7 = ("G2", "B3+D4+G4"), ("C3", "C4+E4+G4"), ("D3", "C4+F#4+A4"), ("E2", "B3+E4+G4"), ("D3", "D4+F#4+A4"), ("A2", "C4+E4+G4")
    stanza = [G, C, G, D7, G, D, G, Em, D7, G, Am7, G]
    stanza2 = [G, C, G, D7, C, D, G, D, G, G, Am7, G]
    harm = [G, D7] + stanza + stanza2 + [C, G]
    rh, lh = [], []
    for k, (bass, chord) in enumerate(harm):
        dyn = ("p",) if k == 0 else ()
        last = k == len(harm) - 1
        rh.append([("r", 4), (chord, 4, *dyn), (chord, 4)] if not last else [(chord, 12, "^")])
        lh.append([(bass, 12, "^")] if last else [(bass, 12, *dyn)])
    parts = [
        ("Boy soprano", "B. S.", [("treble", [voice])], False),
        ("Piano", "Pno.", [("treble", [rh]), ("bass", [lh])], False),
    ]
    piece("who-has-seen-the-wind.musicxml", "Who Has Seen the Wind?", "Corinzia", (3, 4), 1, {1: (72, "Gently")}, parts, lyricist="Christina Rossetti, 1872")


# ---------------------------------------------------------------- Scherzino --
def scherzino():
    e = lambda *ps, m=(): [(p, 2, ".", *(m if i == 0 else ())) for i, p in enumerate(ps)]
    a1 = [
        e("E5", "A5", "C6", "B5", m=("f",)) + [("A5", 4, ".")],
        e("G#5", "B5", "E6", "D6") + [("C6", 4, ".")],
        e("B5", "A5", "G#5", "A5", "B5", "C6"),
        [("B5", 4, ">"), ("E5", 4, "."), ("r", 4)],
        e("E5", "A5", "C6", "B5") + [("A5", 4, ".")],
        e("D6", "F6", "E6", "D6") + [("C6", 4, ".")],
        e("B5", "D6", "C6", "B5", "A5", "G#5"),
        [("A5", 4, ">"), ("r", 4), ("r", 4)],
    ]
    chords = ["Am", "E", "E", "E", "Am", "Dm", "E", "Am"]
    v2c = {"Am": "C5+E5", "E": "G#4+B4", "Dm": "D5+F5"}
    vac = {"Am": "A4", "E": "E4", "Dm": "F4"}
    vcc = {"Am": "A2", "E": "E2", "Dm": "D3"}

    def pizz(table, low=False, first=None):
        out = []
        for k, c in enumerate(chords):
            m = first if k == 0 and first else ()
            out.append([(table[c], 4, *m), ("r", 4), ("r", 4)] if low else [("r", 4), (table[c], 4, *m), (table[c], 4)])
        return out

    # B: the cello sings in C major, the violins tremble, the viola holds.
    vc_b = [[("C3", 8, "(", "T:arco", "mp"), ("E3", 4)], [("G3", 8), ("F3", 4)], [("E3", 4), ("D3", 4), ("C3", 4)], [("D3", 12, ")")],
            [("E3", 8, "(", "<"), ("G3", 4)], [("C4", 8), ("B3", 4, "|")], [("A3", 4, ">>"), ("G3", 4), ("F3", 4)], [("E3", 12, ")", "|")]]
    trem = lambda ps, first=(): [[(p, 12, "~", *(first if k == 0 else ()))] for k, p in enumerate(ps)]
    v1_b = trem(["E5", "D5", "E5", "D5", "E5", "E5", "F5", "E5"], ("T:arco", "pp"))
    v2_b = trem(["C5", "B4", "C5", "B4", "C5", "C5", "C5", "B4"], ("T:arco", "pp"))
    va_b = [[(p, 12, *(("T:arco", "pp") if k == 0 else ()))] for k, p in enumerate(["G4", "G4", "G4", "G4", "G4", "A4", "A4", "E4"])]
    v1 = a1 + v1_b + a1[:7] + [[("A5", 4, ">"), ("A6", 4, ">", "ff"), ("r", 4)]]
    v2 = pizz(v2c, first=("T:pizz.", "mf")) + v2_b + pizz(v2c, first=("T:pizz.", "f"))[:7] + [[("r", 4), ("C5+E5", 4, ">", "ff"), ("r", 4)]]
    va = pizz(vac, first=("T:pizz.", "mf")) + va_b + pizz(vac, first=("T:pizz.", "f"))[:7] + [[("r", 4), ("A4", 4, ">", "ff"), ("r", 4)]]
    vc = pizz(vcc, low=True, first=("T:pizz.", "mf")) + vc_b + pizz(vcc, low=True, first=("T:pizz.", "f"))[:7] + [[("r", 4), ("A2", 4, ">", "ff"), ("r", 4)]]
    parts = [
        ("Violin I", "Vln. I", [("treble", [v1])], False),
        ("Violin II", "Vln. II", [("treble", [v2])], False),
        ("Viola", "Vla.", [("alto", [va])], False),
        ("Cello", "Vc.", [("bass", [vc])], False),
    ]
    piece("scherzino.musicxml", "Scherzino", "Corinzia", (3, 4), 0, {1: (152, "Allegro scherzando"), 9: (152, "Trio: dolce"), 17: (152, "Tempo I")}, parts, rehearsal={9: "A", 17: "B"})


# ------------------------------------------------------------- Café at Dusk --
def cafe():
    changes = ["Fmaj7", "Fmaj7", "Gm7", "C7", "Am7", "D7", "Gm7", "C7", "Fmaj7", "Bbmaj7", "Bbm6", "Am7", "Gm7", "C7", "F6", "F6"]
    melody = [
        [("A5", 6, "mf"), ("G5", 2), ("A5", 4), ("C6", 4)],
        [("E5", 12), ("r", 4)],
        [("Bb5", 6), ("A5", 2), ("G5", 4), ("F5", 4)],
        [("E5", 12), ("r", 4)],
        [("C6", 6), ("B5", 2), ("A5", 4), ("G5", 4)],
        [("F#5", 12), ("r", 4)],
        [("A5", 6), ("Bb5", 2), ("A5", 4), ("G5", 4)],
        [("E5", 4), ("F5", 4), ("G5", 8)],
        [("A5", 6, "<"), ("C6", 2), ("A5", 4), ("F5", 4)],
        [("D6", 12, "|", "f"), ("r", 4)],
        [("Db6", 6), ("C6", 2), ("Bb5", 4), ("G5", 4)],
        [("C6", 8), ("A5", 4), ("F#5", 4)],
        [("G5", 6, "mf"), ("A5", 2), ("Bb5", 4), ("D6", 4)],
        [("C6", 6), ("Bb5", 2), ("G5", 4), ("E5", 4)],
        [("F5", 16, "tie", ">>")],
        [("F5", 16, "untie", "^", "|", "p")],
    ]
    for bar, c in zip(melody, changes):
        bar[0] = bar[0] + ("H:" + c,)
    voicing = {"Fmaj7": ("F2", "A3+C4+E4"), "Gm7": ("G2", "Bb3+D4+F4"), "C7": ("C3", "Bb3+E4+G4"), "Am7": ("A2", "C4+E4+G4"), "D7": ("D3", "C4+F#4+A4"),
               "Bbmaj7": ("Bb2", "A3+D4+F4"), "Bbm6": ("Bb2", "Db4+G4"), "F6": ("F2", "A3+D4+F4")}
    rh, lh, bass, kit_up, kit_down = [], [], [], [], []
    BASS = {"Fmaj7": ("F2", "C3"), "F6": ("F2", "C3"), "Gm7": ("G2", "D3"), "C7": ("C3", "G2"), "Am7": ("A2", "E3"), "D7": ("D3", "A2"), "Bbmaj7": ("Bb2", "F3"), "Bbm6": ("Bb2", "F3")}
    for k, c in enumerate(changes):
        low, chord = voicing[c]
        dyn = ("mp",) if k == 0 else ()
        last = k == len(changes) - 1
        # Comping on the beat and its offbeats (1, 2&, 3&).
        rh.append([(chord, 16, "^")] if last else [(chord, 2, *dyn), ("r", 4), (chord, 2), ("r", 2), (chord, 2), ("r", 4)])
        lh.append([(low, 16, "^")] if last else [(low, 8, *dyn), (low, 8)])
        # The bass: root and fifth, the bossa's long-short.
        root_n, fifth_n = BASS[c]
        bass.append([(root_n, 16, "^")] if last else [(root_n, 6, *dyn), (fifth_n, 2), (fifth_n, 6), (root_n, 2)])
        # Drums: hi-hat eighths with the side stick's clave over them; the
        # kick under, long-short.
        stick = {0, 3, 6} if k % 2 == 0 else {2, 5}
        if last:
            kit_up.append([("hat+stick", 4, "^"), ("r", 12)])
            kit_down.append([("kick", 4), ("r", 12)])
        else:
            kit_up.append([("hat+stick" if i in stick else "hat", 2, *(dyn if i == 0 else ())) for i in range(8)])
            kit_down.append([("kick", 6), ("kick", 2), ("kick", 6), ("kick", 2)])
    parts = [
        ("Flute", "Fl.", [("treble", [melody])], False),
        ("Piano", "Pno.", [("treble", [rh]), ("bass", [lh])], False),
        ("Double bass", "Cb.", [("bass", [bass])], False),
        ("Drum set", "Dr.", [("perc", [kit_up, kit_down])], True),
    ]
    piece("cafe-at-dusk.musicxml", "Café at Dusk", "Corinzia", (4, 4), -1, {1: (126, "Bossa nova")}, parts)


# -------------------------------------------------------------- Night Drive --
def night_drive():
    """Hard rock in E minor at 138: an intro hit, a verse on the hi-hat, a
    chorus on the ride with crashes, a half-time china break, a tom fill
    and a choked ending. The bass doubles the kick, in eighths."""
    E = 2  # an eighth, in sixteenths
    hits = lambda *xs: [(x, E) for x in xs]

    def beat(top, crash_on_one=None, open_on=(), dyn=()):
        """A bar of rock beat: `top` (hat or ride) in eighths, the snare on
        2 and 4 with it, a crash on one if asked."""
        up = []
        for i in range(8):
            n = top if i not in open_on else "openhat"
            if i in (2, 6):
                n += "+snare"
            if i == 0 and crash_on_one:
                n = crash_on_one
            up.append((n, E, *(dyn if i == 0 else ())))
        return up

    rock_kick = [("kick", 4), ("kick", 2), ("kick", 2), ("r", 2), ("kick", 2), ("kick", 2), ("r", 2)]
    fill_toms = [("snare", 1), ("snare", 1), ("hightom", 1), ("hightom", 1), ("lowtom", 1), ("lowtom", 1), ("floor", 1), ("floor", 1)]

    up, down, bass = [], [], []
    roots = {"Em": "E2", "C": "C3", "D": "D3", "G": "G2", "A": "A2", "B": "B2"}
    # The bass: eighths on the root, a walk up to the next chord at the bar's end.
    def bass_bar(c, nxt=None, dyn=()):
        r = roots[c]
        bar = [(r, E, *dyn)] + [(r, E)] * 7
        if nxt:
            bar[7] = (roots[nxt], E)
        return bar

    # 1-2: the intro. A choked crash and kick on one, the band's hit; then
    # a tom fill into the verse.
    up.append([("crash", 4, "choke", "f"), ("r", 4), ("snare", 2, ">"), ("snare", 2, ">"), ("china", 4, ">")])
    down.append([("kick", 4), ("r", 8), ("kick", 4)])
    bass.append([("E2", 4, "f", "."), ("r", 8), ("E2", 4, ">")])
    up.append(fill_toms + fill_toms)
    down.append([("kick", 4), ("kick", 4), ("kick", 4), ("kick", 4)])
    bass.append([("E2", 4), ("G2", 4), ("A2", 4), ("B2", 4)])
    # 3-8: the verse, on the closed hi-hat; the sixth bar's last beat a fill.
    verse = ["Em", "Em", "C", "D", "Em", "D"]
    for k, c in enumerate(verse):
        dyn = ("mf",) if k == 0 else ()
        nxt = verse[k + 1] if k + 1 < len(verse) else "Em"
        top = beat("hat", "crash" if k == 0 else None, open_on=(7,) if k == 3 else (), dyn=dyn)
        if k == len(verse) - 1:
            top = top[:6] + [("snare", 1), ("snare", 1), ("hightom", 1), ("floor", 1)]
        up.append(top)
        down.append(rock_kick)
        bass.append(bass_bar(c, nxt if nxt != c else None, dyn))
    # 9-12: the chorus, on the ride, crashes at its phrases; its last bar
    # ends on a choked crash (a stop).
    chorus = ["C", "G", "D", "Em"]
    for k, c in enumerate(chorus):
        dyn = ("ff",) if k == 0 else ()
        top = beat("ride", "crash" if k in (0, 2) else None, dyn=dyn)
        if k == 3:
            top = top[:6] + [("crash", 4, "choke", ">")]
            down.append([("kick", 4), ("kick", 2), ("kick", 2), ("r", 2), ("kick", 2), ("kick", 4)])
            bass.append([(roots[c], E)] * 6 + [("E2", 4, ">", ".")])
        else:
            down.append(rock_kick)
            bass.append(bass_bar(c, chorus[k + 1] if chorus[k + 1] != c else None, dyn))
        up.append(top)
    # 13-14: half time, the china on every beat, the snare on three.
    for k in range(2):
        up.append([("china", 4, ">"), ("china", 4), ("china+snare", 4, ">"), ("china", 4)])
        down.append([("kick", 4), ("kick", 2), ("kick", 2), ("r", 4), ("kick", 4)])
        bass.append([("E2", 6), ("E2", 2), ("G2", 4), ("A2", 4)] if k == 0 else [("C3", 6), ("C3", 2), ("B2", 4), ("A#2", 4)])
    # 15: a fill around the toms, louder as it goes.
    up.append([("snare", 1, "<")] * 4 + [("hightom", 1)] * 4 + [("lowtom", 1)] * 4 + [("floor", 1)] * 3 + [("floor", 1, "|")])
    down.append([("kick", 4)] * 4)
    bass.append([("B2", 4), ("B2", 4), ("B2", 4), ("B2", 4)])
    # 16: the last hit, crash and china together, choked.
    up.append([("crash+china", 4, "choke", "fff", ">"), ("r", 12)])
    down.append([("kick", 4), ("r", 12)])
    bass.append([("E2", 4, ">", "."), ("r", 12)])
    # The guitar: open chords strummed in the verse (down, down-up, a
    # missed down, up, down-up: the hand keeps swinging in eighths) and
    # straight eighths in the chorus; power chords for the walks, the
    # half-time break and the hits. Written an octave above its sound.
    def up8(p):
        return p[:-1] + str(int(p[-1]) + 1)
    def chord(*ps):
        return "+".join(up8(p) for p in ps)
    open_ = {"Em": chord("E2", "B2", "E3", "G3", "B3", "E4"), "C": chord("C3", "E3", "G3", "C4", "E4"), "D": chord("D3", "A3", "D4", "F#4"),
             "G": chord("G2", "B2", "D3", "G3", "B3", "G4"), "B": chord("B2", "F#3", "B3", "D#4", "F#4")}
    power = {r: chord(r, f"{n}{o}", r[:-1] + str(int(r[-1]) + 1)) for r, n, o in
             (("E2", "B", 2), ("G2", "D", 3), ("A2", "E", 3), ("B2", "F#", 3), ("C3", "G", 3), ("A#2", "F", 3))}
    gtr = []
    gtr.append([(open_["Em"], 4, "f", "."), ("r", 8), (open_["Em"], 4, ">")])
    gtr.append([(power[r], 4) for r in ("E2", "G2", "A2", "B2")])
    for k, c in enumerate(verse):
        x = open_[c]
        gtr.append([(x, 4, *(("mf",) if k == 0 else ())), (x, 2), (x, 2), ("r", 2), (x, 2), (x, 2), (x, 2)])
    for k, c in enumerate(chorus):
        x = open_[c]
        if k == 3:
            gtr.append([(x, E)] * 6 + [(x, 4, ">", ".")])
        else:
            gtr.append([(x, E, *(("ff",) if k == 0 else ()))] + [(x, E)] * 7)
    gtr.append([(power["E2"], 6, ">"), (power["E2"], 2), (power["G2"], 4), (power["A2"], 4)])
    gtr.append([(power["C3"], 6, ">"), (power["C3"], 2), (power["B2"], 4), (power["A#2"], 4)])
    gtr.append([(open_["B"], 4, "<"), (open_["B"], 4), (open_["B"], 4), (open_["B"], 4, "|")])
    gtr.append([(open_["Em"], 4, "fff", ">", "."), ("r", 12)])
    parts = [
        ("Electric guitar", "E. Gtr.", [("treble8", [gtr])], False),
        ("Electric bass", "E. Bass", [("bass", [bass])], False),
        ("Drum set", "Dr.", [("perc", [up, down])], True),
    ]
    piece("night-drive.musicxml", "Night Drive", "Corinzia", (4, 4), 1, {1: (138, "Hard rock")}, parts, rehearsal={3: "A", 9: "B", 13: "C"},
          drum_set=ROCK_DRUMS, octave_down=("Electric guitar", "Electric bass"))


old_hundredth()
wind()
scherzino()
cafe()
night_drive()
