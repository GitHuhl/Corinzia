//! LilyPond export: a movement's notation as a `.ly` file.
//!
//! Everything the score holds is written as LilyPond writes it: staves
//! (grand staves, brackets, small staves), clefs, keys and meters and their
//! changes, voices with chords, ties, graces, tuplets, tremolos, cross-staff
//! notes, articulations, ornaments, fingering, dynamics and hairpins,
//! slurs, lyrics, chord symbols, texts, octave lines, pedals, trills,
//! barlines, repeats and endings, rehearsal and tempo marks, navigation
//! and breaks.
//!
//! The file also serves as the reference for the engraver: with
//! [`Options::report`] each object carries the id Corinzia's engraver gives
//! the same object, and LilyPond prints every object it draws as it lays the
//! pages out (see [`REPORT`]), so the two engravings can be compared object
//! by object.

use crate::doc::*;
use corinzia_score::frac::Frac;
use corinzia_score::values::{decompose, decompose_rest, NoteValue};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Ids on every object and the report of what LilyPond draws.
    pub report: bool,
    /// The page: width, height and margins (left and right, top and bottom)
    /// in staff spaces, and the staff space in millimetres. None: LilyPond's
    /// A4 with an 18-point staff.
    pub page: Option<Page>,
    /// Systems start exactly at these times (and nowhere else).
    pub systems: Option<Vec<Frac>>,
    /// With `systems`: pages start exactly at these of them (and nowhere
    /// else).
    pub pages: Option<Vec<Frac>>,
    /// The staff size in points without a `page` (LilyPond's default is 20;
    /// 18 when None).
    pub staff_pt: Option<f32>,
    /// More `\paper` settings ("indent = 0 ragged-right = ##t").
    pub paper: String,
}

#[derive(Clone, Copy, Debug)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    pub margin_x: f32,
    pub margin_y: f32,
    pub space_mm: f32,
}

/// Scheme that prints every object LilyPond draws as each system is output:
///
/// ```text
/// STAFF <system> <y0> <y1>
/// SYSPOS <system> <page number> <its offset on the page: y up from the printable top>
/// GROB <system> <class> <when num> <when den> <grace> <column x> <x0> <x1> <y0> <y1> <head id> <object id> <text>
/// REF <x> <y>
/// ```
///
/// (REF: the grob's reference point, its origin), in staff spaces relative
/// to the system (y up); `when` in whole notes; the
/// ids those of the export (0 for none). Spanners also give the notes they
/// run between, and slurs and ties their control points:
///
/// ```text
/// SPAN <system> <class> <left head id> <left object id> <right head id> <right object id> <x0> <x1> <y0> <y1>
/// CURVE <system> <class> <left head id> <left object id> <x> <y> <x> <y> <x> <y> <x> <y>
/// ```
pub const REPORT: &str = r#"#(define cz-system 0)
#(define (cz-text grob)
   (let ((t (ly:grob-property grob 'text #f)))
     (cond ((string? t) t) ((markup? t) (markup->string t)) (else ""))))
#(define (cz-column g)
   (cond ((ly:spanner? g) (let ((b (ly:spanner-bound g LEFT))) (if (ly:grob? b) (cz-column b) #f)))
         ((ly:item? g) (ly:item-get-column g))
         (else #f)))
#(define (cz-ids g depth)
   (let* ((own (ly:assoc-get 'cz-id (ly:grob-property g 'details '()) 0))
          (ev (event-cause g))
          (pid (if (ly:stream-event? ev) (ly:event-property ev 'cz-pid 0) 0))
          (eid (if (ly:stream-event? ev) (ly:event-property ev 'cz-ev 0) 0)))
     (cond ((> own 0) (cons 0 own))
           ((or (> pid 0) (> eid 0)) (cons pid eid))
           ((> depth 2) (cons 0 0))
           (else
            (let loop ((next (list (and (ly:spanner? g) (ly:spanner-bound g LEFT))
                                   (and (ly:spanner? g) (ly:grob-original g))
                                   (ly:grob-object g 'stem #f)
                                   (let ((a (ly:grob-object g 'stems #f))) (and (ly:grob-array? a) (> (ly:grob-array-length a) 0) (ly:grob-array-ref a 0)))
                                   (let ((a (ly:grob-object g 'note-heads #f))) (and (ly:grob-array? a) (> (ly:grob-array-length a) 0) (ly:grob-array-ref a 0)))
                                   (let ((a (ly:grob-object g 'elements #f))) (and (ly:grob-array? a) (> (ly:grob-array-length a) 0) (ly:grob-array-ref a 0)))
                                   (ly:grob-parent g X))))
              (if (null? next) (cons 0 0)
                  (let ((r (if (ly:grob? (car next)) (cz-ids (car next) (1+ depth)) (cons 0 0))))
                    (if (or (> (car r) 0) (> (cdr r) 0)) r (loop (cdr next))))))))))
#(define (cz-report sys)
   (set! cz-system (1+ cz-system))
   (let ((all (ly:grob-array->list (ly:grob-object sys 'all-elements))))
     (for-each
      (lambda (st)
        (let ((ye (ly:grob-extent st sys Y)))
          (format #t "STAFF ~a ~,3f ~,3f\n" cz-system (car ye) (cdr ye))))
      (filter (lambda (g) (eq? (grob::name g) 'StaffSymbol)) all))
     (let* ((groups (filter (lambda (g) (eq? (grob::name g) 'VerticalAxisGroup)) all))
            (off (if (pair? groups) (ly:grob-property (car groups) 'system-Y-offset 0) 0)))
       (format #t "SYSPOS ~a ~a ~,3f\n" cz-system (ly:grob-property sys 'page-number 0) off))
     (for-each
      (lambda (g)
        (let ((st (ly:grob-property g 'stencil #f)))
          (if (and (ly:stencil? st) (not (ly:stencil-empty? st)))
              (let ((xe (ly:grob-extent g sys X)) (ye (ly:grob-extent g sys Y)) (col (cz-column g)))
                (if (and (number? (car xe)) (< (car xe) (cdr xe)) (< (car ye) (cdr ye)))
                    (let* ((wh (if col (ly:grob-property col 'when #f) #f))
                           (m (if (ly:moment? wh) (ly:moment-main wh) 0))
                           (gr (if (ly:moment? wh) (ly:moment-grace wh) 0))
                           (cx (if col (ly:grob-relative-coordinate col sys X) 0))
                           (ids (cz-ids g 0)))
                      (format #t "GROB ~a ~a ~a ~a ~a ~,3f ~,3f ~,3f ~,3f ~,3f ~a ~a ~a\n" cz-system (grob::name g)
                              (numerator m) (denominator m) (if (< gr 0) 1 0) cx
                              (car xe) (cdr xe) (car ye) (cdr ye) (car ids) (cdr ids)
                              (string-map (lambda (c) (if (char-whitespace? c) #\_ c)) (cz-text g)))
                      (format #t "REF ~,3f ~,3f\n" (ly:grob-relative-coordinate g sys X) (ly:grob-relative-coordinate g sys Y))
                      (if (ly:spanner? g)
                          (let ((l (cz-ids (ly:spanner-bound g LEFT) 0)) (r (cz-ids (ly:spanner-bound g RIGHT) 0)))
                            (format #t "SPAN ~a ~a ~a ~a ~a ~a ~,3f ~,3f ~,3f ~,3f\n" cz-system (grob::name g)
                                    (car l) (cdr l) (car r) (cdr r) (car xe) (cdr xe) (car ye) (cdr ye))))
                      (if (memq (grob::name g) '(Slur Tie PhrasingSlur))
                          (let ((l (cz-ids (ly:spanner-bound g LEFT) 0))
                                (ox (ly:grob-relative-coordinate g sys X)) (oy (ly:grob-relative-coordinate g sys Y)))
                            (format #t "CURVE ~a ~a ~a ~a" cz-system (grob::name g) (car l) (cdr l))
                            (for-each (lambda (p) (format #t " ~,4f ~,4f" (+ ox (car p)) (+ oy (cdr p))))
                                      (ly:grob-property g 'control-points))
                            (newline)))))))))
      all)))
\layout { \context { \Score
  \override System.stencil = #(grob-transformer 'stencil (lambda (g orig) (cz-report g) orig)) } }
"#;

/// The music function that carries a note's ids (head, event) to LilyPond's
/// objects.
const CZ: &str = "cz = #(define-music-function (pid eid m) (integer? integer? ly:music?)\n  (set! (ly:music-property m 'cz-pid) pid) (set! (ly:music-property m 'cz-ev) eid) m)\n";

/// LilyPond's pitch name (absolute: c' is middle C).
/// A note's pitch as written on its staff. LilyPond's percussion clef puts
/// middle C on the middle line (`clefPosition` 0, `middleCPosition` 0),
/// where we draw percussion staves as treble ones (B on the middle line):
/// six steps lower keeps each note on its line.
fn staff_pitch(p: &Part, step: u8, alter: i8, octave: i8) -> String {
    if p.clef == "percussion" {
        let n = step as i32 + 7 * octave as i32 - 6;
        pitch(n.rem_euclid(7) as u8, alter, n.div_euclid(7) as i8)
    } else {
        pitch(step, alter, octave)
    }
}

pub fn pitch(step: u8, alter: i8, octave: i8) -> String {
    let mut s = String::from(["c", "d", "e", "f", "g", "a", "b"][step.min(6) as usize]);
    for _ in 0..alter.max(0) {
        s.push_str("is");
    }
    for _ in 0..(-alter).max(0) {
        s.push_str("es");
    }
    let marks = octave as i32 - 3;
    for _ in 0..marks.max(0) {
        s.push('\'');
    }
    for _ in 0..(-marks).max(0) {
        s.push(',');
    }
    s
}

/// A duration as LilyPond writes it ("4.", "\breve", "4*2/3" for a
/// triplet value outside a tuplet).
fn value(v: NoteValue) -> String {
    let mut d = match v.base {
        -1 => "\\longa".to_string(),
        0 => "\\breve".to_string(),
        b => b.to_string(),
    };
    for _ in 0..v.dots {
        d.push('.');
    }
    if v.triplet {
        d.push_str("*2/3");
    }
    d
}

/// Any length as a whole note scaled: "1", "1*3/8".
fn length(f: Frac) -> String {
    if f == Frac::int(1) {
        "1".into()
    } else {
        format!("1*{}/{}", f.num, f.den)
    }
}

/// A string for LilyPond (quoted, escaped).
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

const MAJOR: [&str; 15] = ["ces", "ges", "des", "aes", "ees", "bes", "f", "c", "g", "d", "a", "e", "b", "fis", "cis"];
const MINOR: [&str; 15] = ["aes", "ees", "bes", "f", "c", "g", "d", "a", "e", "b", "fis", "cis", "gis", "dis", "ais"];

fn key(fifths: i32, minor: bool) -> String {
    let i = (fifths.clamp(-7, 7) + 7) as usize;
    if minor {
        format!("\\key {} \\minor", MINOR[i])
    } else {
        format!("\\key {} \\major", MAJOR[i])
    }
}

/// Dynamics LilyPond knows by name; others are made.
fn dynamic(d: &str) -> String {
    const KNOWN: [&str; 24] = ["ppppp", "pppp", "ppp", "pp", "p", "mp", "mf", "f", "ff", "fff", "ffff", "fffff", "fp", "sf", "sff", "sp", "spp", "sfz", "rfz", "sfp", "fz", "rf", "n", "sfpp"];
    if KNOWN.contains(&d) {
        format!("\\{d}")
    } else {
        format!("#(make-dynamic-script {})", quote(d))
    }
}

/// A chord symbol in chord mode ("a:7/cis"), if LilyPond can spell it.
pub fn chord_mode(text: &str) -> Option<String> {
    let mut cs = text.chars().peekable();
    let root = cs.next()?;
    if !('A'..='G').contains(&root) {
        return None;
    }
    let accidental = |cs: &mut std::iter::Peekable<std::str::Chars>| match cs.peek() {
        Some('♯' | '#') => {
            cs.next();
            "is"
        }
        Some('♭' | 'b') => {
            cs.next();
            "es"
        }
        _ => "",
    };
    let name = |r: char, acc: &str| format!("{}{acc}", r.to_ascii_lowercase());
    let root = name(root, accidental(&mut cs));
    let rest: String = cs.collect();
    let (quality, bass) = match rest.split_once('/') {
        Some((q, b)) => (q.to_string(), Some(b.to_string())),
        None => (rest, None),
    };
    let q = quality.replace('♭', "b").replace('♯', "#");
    let modifier = match q.as_str() {
        "" => "",
        "m" | "min" | "-" => ":m",
        "7" => ":7",
        "maj7" | "M7" | "Δ" | "Δ7" | "ma7" => ":maj7",
        "m7" | "min7" | "-7" => ":m7",
        "dim" | "o" | "°" => ":dim",
        "dim7" | "o7" | "°7" => ":dim7",
        "m7b5" | "ø" | "ø7" | "-7b5" => ":m7.5-",
        "aug" | "+" => ":aug",
        "sus4" | "sus" => ":sus4",
        "sus2" => ":sus2",
        "7sus4" => ":7.4.5",
        "6" => ":6",
        "m6" => ":m6",
        "9" => ":9",
        "maj9" => ":maj9",
        "m9" => ":m9",
        "11" => ":11",
        "13" => ":13",
        "7b9" => ":7.9-",
        "7#9" => ":7.9+",
        "7#11" => ":7.11+",
        "7b5" => ":7.5-",
        "add9" => ":5.9",
        _ => return None,
    };
    let bass = match bass {
        None => String::new(),
        Some(b) => {
            let mut bc = b.chars().peekable();
            let r = bc.next()?;
            if !('A'..='G').contains(&r) {
                return None;
            }
            let acc = accidental(&mut bc);
            if bc.next().is_some() {
                return None;
            }
            format!("/{}", name(r, acc))
        }
    };
    Some(format!("{root}{modifier}{bass}"))
}

/// Commands at points in time, written into a voice of spacer rests.
#[derive(Default)]
struct Timeline(BTreeMap<Frac, Vec<String>>);

impl Timeline {
    fn at(&mut self, t: Frac, cmd: impl Into<String>) {
        self.0.entry(t).or_default().push(cmd.into());
    }
    /// The commands in order, spacers between, to `end`. Commands starting
    /// `<>` are post-events (texts, pedals): they go on the spacer that
    /// starts with them, which LilyPond engraves them on.
    fn music(&self, end: Frac) -> String {
        let mut out = String::new();
        let mut now = Frac::ZERO;
        let mut posts = String::new();
        let spacer = |out: &mut String, len: Frac, posts: &mut String| {
            let _ = write!(out, "s{}{} ", length(len), posts);
            posts.clear();
        };
        for (t, cmds) in &self.0 {
            if *t > now {
                spacer(&mut out, *t - now, &mut posts);
                now = *t;
            }
            for c in cmds {
                if let Some(p) = c.strip_prefix("<>") {
                    posts.push_str(p);
                } else {
                    out.push_str(c);
                    out.push(' ');
                }
            }
        }
        if end > now {
            spacer(&mut out, end - now, &mut posts);
        } else if !posts.is_empty() {
            let _ = write!(out, "<>{posts} ");
        }
        out
    }
}

struct Writer<'a> {
    s: &'a Score,
    o: &'a Options,
}

impl Writer<'_> {
    /// `\tweak` giving a post-event its id (when reporting).
    fn tag(&self, id: u64) -> String {
        if self.o.report && id != 0 {
            format!("-\\tweak details.cz-id #{id} ")
        } else {
            String::new()
        }
    }
    /// The same, for a mark or a lyric (no direction dash).
    fn tweak(&self, id: u64) -> String {
        if self.o.report && id != 0 {
            format!("\\tweak details.cz-id #{id} ")
        } else {
            String::new()
        }
    }
    /// The ids of a note head (and its event) for LilyPond's objects.
    fn ids(&self, head: u64, event: u64) -> String {
        if self.o.report {
            format!("\\cz {head} {event} ")
        } else {
            String::new()
        }
    }

    /// Unpitched (a percussion staff): no key signature.
    fn unpitched(p: &Part) -> bool {
        p.unpitched()
    }

    /// Keys, meters, barlines and breaks: in every staff (`part`'s keys), and
    /// with `marks` the score's marks, tempi, endings and navigation too.
    fn structure(&self, part: &Part, marks: bool) -> String {
        let s = self.s;
        let mut tl = Timeline::default();
        // Barlines first at a time: they end the bar before.
        for b in &s.barlines {
            let code = match b.kind {
                BarKind::Double => "||",
                BarKind::Final => "|.",
                BarKind::RepeatStart => ".|:",
                BarKind::RepeatEnd => ":|.",
                BarKind::RepeatBoth => ":|.|:",
            };
            tl.at(b.at, format!("\\bar \"{code}\""));
        }
        // The piece ends with a final barline unless it says otherwise,
        // as Corinzia engraves it (LilyPond's own default is a plain one).
        if s.length > Frac::ZERO && !s.barlines.iter().any(|b| b.at == s.length) {
            tl.at(s.length, "\\bar \"|.\"".to_string());
        }
        if marks {
            for n in &s.navigation {
                if !n.kind.at_bar_start() {
                    let text = if n.kind == Nav::ToCoda { "\\markup { \"To Coda\" \\musicglyph \"scripts.coda\" }".to_string() } else { format!("\\markup {}", quote(n.kind.text())) };
                    tl.at(n.at, format!("{}\\textEndMark {text}", self.once_id("Score.TextMark", n.id)));
                }
            }
            // Endings: each closes, then the next opens.
            let mut volta: BTreeMap<Frac, (bool, Option<String>)> = BTreeMap::new();
            for e in &s.endings {
                let nums: Vec<String> = e.numbers.iter().map(|n| format!("{n}.")).collect();
                volta.entry(e.from).or_default().1 = Some(nums.join(", "));
                volta.entry(e.to).or_default().0 = true;
            }
            for (t, (close, open)) in volta {
                let mut cmds = String::new();
                if close {
                    cmds.push_str("(volta #f) ");
                }
                if let Some(o) = open {
                    let _ = write!(cmds, "(volta {}) ", quote(&o));
                }
                tl.at(t, format!("\\set Score.repeatCommands = #'({})", cmds.trim_end()));
            }
        }
        for (at, page) in &s.breaks {
            if self.o.systems.is_none() {
                tl.at(*at, if *page { "\\pageBreak" } else { "\\break" });
            }
        }
        // Where notes have graces, the barline, break, key and meter go
        // before them: a grace spacer after the commands there.
        let mut graces: BTreeMap<Frac, Frac> = BTreeMap::new();
        for p in &s.parts {
            for v in &p.voices {
                for e in v.events.iter().filter(|e| !e.graces.is_empty()) {
                    let len = e.graces.iter().fold(Frac::ZERO, |a, g| a + Frac::new(1, g.base.max(1) as i64));
                    let l = graces.entry(e.start).or_insert(Frac::ZERO);
                    *l = (*l).max(len);
                }
            }
        }
        if let Some(sys) = &self.o.systems {
            let pages = self.o.pages.as_deref().unwrap_or(&[]);
            for at in sys.iter().filter(|t| **t > Frac::ZERO) {
                tl.at(*at, if pages.contains(at) { "\\pageBreak" } else { "\\break" });
            }
        }
        // Keys: the score's, shifted for the staff.
        if !Self::unpitched(part) {
            let mut times: Vec<Frac> = s.keys.iter().map(|k| k.at).chain(part.key_shifts.iter().map(|k| k.0)).collect();
            times.sort();
            times.dedup();
            for t in times {
                let Some(k) = s.keys.iter().rev().find(|k| k.at <= t) else { continue };
                tl.at(t, key(k.fifths + part.key_shift_at(t), k.minor));
            }
        }
        // Meters: a pickup is written with the next meter's signature.
        let mut after_pickup = false;
        for (i, m) in s.meter.iter().enumerate() {
            // A restatement of the meter in force is no change: not written
            // (a hidden one would otherwise show again from there).
            let prev = i.checked_sub(1).and_then(|j| s.meter.get(j));
            if !m.pickup && prev.is_some_and(|p| (p.num, p.den, p.common, p.beams) == (m.num, m.den, m.common, m.beams)) {
                after_pickup = false;
                continue;
            }
            let shown = if m.pickup { s.meter.get(i + 1).copied().unwrap_or(*m) } else { *m };
            let style = if shown.common { "\\defaultTimeSignature" } else { "\\numericTimeSignature" };
            let groups: Vec<String> = shown.beams.iter().take_while(|b| **b > 0).map(|b| b.to_string()).collect();
            let sig = if groups.is_empty() { format!("{}/{}", shown.num, shown.den) } else { format!("{} {}/{}", groups.join(","), shown.num, shown.den) };
            let hide = if shown.hidden { "\\once \\omit Staff.TimeSignature " } else { "" };
            let id = corinzia_score::score::ids::meter(if m.pickup { i + 1 } else { i });
            let time = format!("{style} {hide}{}\\time {sig}", self.once_id("Staff.TimeSignature", id));
            if m.pickup {
                tl.at(m.at, format!("{time} \\partial {}", length(Frac::new(m.num, m.den))));
            } else if !after_pickup {
                tl.at(m.at, time);
            }
            after_pickup = m.pickup;
        }
        if marks {
            for at in &s.marks {
                tl.at(*at, "\\mark \\default");
            }
            for n in s.navigation.iter().filter(|n| n.kind.at_bar_start()) {
                let mark = if n.kind == Nav::Segno { "\\segnoMark \\default" } else { "\\codaMark \\default" };
                let grob = if n.kind == Nav::Segno { "Score.SegnoMark" } else { "Score.CodaMark" };
                tl.at(n.at, format!("{}{mark}", self.once_id(grob, n.id)));
            }
            for t in &s.tempo {
                let hide = if t.hidden { "\\once \\omit Score.MetronomeMark " } else { "" };
                let bpm = t.bpm.round() as i64;
                let text = if t.text.is_empty() { String::new() } else { format!("{} ", quote(&t.text)) };
                tl.at(t.at, format!("{hide}{}\\tempo {text}4 = {bpm}", self.once_id("Score.MetronomeMark", t.id)));
            }
        }
        for (t, len) in graces {
            tl.0.entry(t).or_default().push(format!("\\grace {{ s{} }}", length(len)));
        }
        tl.music(s.length)
    }

    /// What belongs to a staff but not to its notes: the clef and its
    /// changes, texts, octave lines, pedals, trill lines, instrument changes.
    fn attachments(&self, p: &Part) -> String {
        let mut tl = Timeline::default();
        tl.at(Frac::ZERO, format!("\\clef {}", quote(&p.clef)));
        for c in &p.clefs {
            tl.at(c.at, format!("\\clef {}", quote(&c.clef)));
        }
        for t in &p.texts {
            if p.audio {
                continue;
            }
            let m = if t.technique { format!("{}^\\markup {}", self.tag(t.id), quote(&t.text)) } else { format!("{}_\\markup \\italic {}", self.tag(t.id), quote(&t.text)) };
            tl.at(t.at, format!("<>{m}"));
        }
        for (k, (at, name)) in p.instruments.iter().enumerate() {
            if k > 0 {
                tl.at(*at, format!("<>^\\markup {}", quote(name)));
            }
        }
        for l in &p.lines {
            match l.kind {
                LineKind::Octave(k) => {
                    tl.at(l.from, format!("{}\\ottava #{k}", self.once_id("Staff.OttavaBracket", l.id)));
                    tl.at(l.to, "\\ottava #0");
                }
                LineKind::Pedal => {
                    tl.at(l.from, format!("<>{}\\sustainOn", self.tag(l.id)));
                    tl.at(l.to, "<>\\sustainOff");
                }
                LineKind::Trill => {
                    tl.at(l.from, format!("<>{}\\startTrillSpan", self.tag(l.id)));
                    tl.at(l.to, "<>\\stopTrillSpan");
                }
                // Bar repeats and slashes are written out (LilyPond shows
                // the music); cues belong to audio staves.
                LineKind::BarRepeat(_) | LineKind::Slash | LineKind::Cue => {}
            }
        }
        // A pedal released and pressed at once: release first.
        for cmds in tl.0.values_mut() {
            cmds.sort_by_key(|c| !(c.contains("sustainOff") || c.contains("stopTrillSpan") || c.contains("#0")));
        }
        tl.music(self.s.length)
    }

    /// `\once \override <grob>.details.cz-id` (when reporting).
    fn once_id(&self, grob: &str, id: u64) -> String {
        if self.o.report && id != 0 {
            format!("\\once \\override {grob}.details.cz-id = #{id} ")
        } else {
            String::new()
        }
    }

    /// One voice's music.
    fn voice(&self, pi: usize, v: &Voice, staff_names: &[String]) -> String {
        let s = self.s;
        let p = &s.parts[pi];
        let mut out = String::new();
        let mut open: Vec<Tuplet> = Vec::new();
        let mut now = Frac::ZERO;
        let ratio = |open: &[Tuplet]| open.iter().fold(Frac::int(1), |r, t| r * Frac::new(t.actual, t.normal));
        // Slurs within this voice, numbered.
        let here: Vec<u64> = v.events.iter().map(|e| e.id).collect();
        let slurs: Vec<(usize, &Slur)> = s.slurs.iter().enumerate().filter(|(_, x)| here.contains(&x.from) && here.contains(&x.to)).collect();
        let mut tremolo_left = 0;
        let events = &v.events;
        let (beams_off, beams_after) = hand_beams(s, v);
        let bar_list = bars(s);
        let whole: Vec<(Frac, Frac)> = bar_list.iter().filter(|b| b.3 == Frac::ZERO).map(|b| (b.0, b.1)).collect();
        for (k, e) in events.iter().enumerate() {
            if beams_off.contains(&k) {
                out.push_str("\\autoBeamOff ");
            }
            // Close tuplets that ended, fill the gap, open new tuplets.
            while open.last().is_some_and(|t| e.start >= t.start + t.length) {
                let t = open.pop().unwrap();
                let end = t.start + t.length;
                if end > now {
                    let _ = write!(out, "s{} ", length((end - now) * ratio(&open) * Frac::new(t.actual, t.normal)));
                    now = end;
                }
                out.push_str("} ");
            }
            if e.start > now {
                if open.is_empty() {
                    out.push_str(&gap(v, &bar_list, now, e.start));
                } else {
                    let _ = write!(out, "s{} ", length((e.start - now) * ratio(&open)));
                }
            }
            for t in v.tuplets.iter().filter(|t| t.start == e.start) {
                let _ = write!(out, "\\tuplet {}/{} {{ ", t.actual, t.normal);
                open.push(*t);
            }
            let r = ratio(&open);
            // Cross-staff: to the other staff and back.
            let cross = p.cross.iter().find(|c| c.0 == e.id).and_then(|c| staff_names.get((pi as i64 + c.1 as i64).max(0) as usize));
            if let Some(name) = cross {
                let _ = write!(out, "\\change Staff = {} ", quote(name));
            }
            // A tremolo between this note and the next.
            if tremolo_left == 0 && e.spans & span::TREM_PAIR != 0 && k + 1 < events.len() {
                let total = e.dur + events[k + 1].dur;
                let shown = decompose(total * r);
                let flags = shown.first().map_or(0, |v| (v.base.max(4) as f64).log2() as u8 - 2);
                let unit = span::tremolo_unit(span::strokes(e.spans), flags);
                let count = (e.dur / unit).num.max(1);
                let _ = write!(out, "\\repeat tremolo {count} {{ ");
                out.push_str(&self.event(p, e, &slurs, Some(unit)));
                out.push_str(&self.event(p, &events[k + 1], &slurs, Some(unit)));
                out.push_str("} ");
                for j in [k, k + 1] {
                    if let Some(b) = beams_after.get(&j) {
                        out.push_str(b);
                    }
                }
                tremolo_left = 1;
                now = e.start + e.dur;
                if cross.is_some() {
                    let _ = write!(out, "\\change Staff = {} ", quote(&staff_names[pi]));
                }
                continue;
            }
            if tremolo_left > 0 {
                tremolo_left -= 1;
                now = e.start + e.dur;
                continue;
            }
            // Graces before the note.
            if !e.graces.is_empty() {
                let slash = e.graces.iter().any(|g| g.slash);
                let slur = e.graces.iter().any(|g| g.slur);
                let cmd = match (slash, slur) {
                    (true, true) => "\\acciaccatura",
                    (true, false) => "\\slashedGrace",
                    (false, true) => "\\appoggiatura",
                    (false, false) => "\\grace",
                };
                let _ = write!(out, "{cmd} {{ ");
                for g in &e.graces {
                    let d = g.base.max(1);
                    match g.pitches.len() {
                        0 => {}
                        1 => {
                            let q = g.pitches[0];
                            let _ = write!(out, "{}{}{}{d} ", self.ids(q.id, g.id), self.head_style(p, &q), staff_pitch(p, q.step, q.alter, q.octave));
                        }
                        _ => {
                            let heads: Vec<String> = g.pitches.iter().map(|q| format!("{}{}{}", self.ids(q.id, g.id), self.head_style(p, q), staff_pitch(p, q.step, q.alter, q.octave))).collect();
                            let _ = write!(out, "<{}>{d} ", heads.join(" "));
                        }
                    }
                }
                out.push_str("} ");
            }
            let mut text = self.event_in(p, &ties_kept(e, events.get(k + 1)), &slurs, r);
            // A rest filling whole bars: bar rests, centred.
            if e.pitches.is_empty() && open.is_empty() {
                if let Some(i) = whole.iter().position(|b| b.0 == e.start) {
                    let len = whole[i].1;
                    let n = whole[i..].iter().take_while(|b| b.1 == len && b.0 < e.start + e.dur).count() as i64;
                    if let ([v], true) = (&decompose(len)[..], e.dur == len * Frac::int(n)) {
                        let dur = if n > 1 { format!("{}*{n}", value(*v)) } else { value(*v) };
                        text = self.body(p, e, &dur, true, true, &slurs).replacen(&format!("r{dur}"), &format!("R{dur}"), 1);
                    }
                }
            }
            out.push_str(&text);
            if let Some(b) = beams_after.get(&k) {
                out.push_str(b);
            }
            now = e.start + e.dur;
            if cross.is_some() {
                let _ = write!(out, "\\change Staff = {} ", quote(&staff_names[pi]));
            }
        }
        while let Some(t) = open.pop() {
            let end = t.start + t.length;
            if end > now {
                let _ = write!(out, "s{} ", length((end - now) * ratio(&open) * Frac::new(t.actual, t.normal)));
                now = end;
            }
            out.push_str("} ");
        }
        if s.length > now {
            out.push_str(&gap(v, &bar_list, now, s.length));
        }
        out
    }

    /// A notehead's shape on a percussion staff.
    fn head_style(&self, p: &Part, q: &Pitch) -> String {
        let pos = q.step as i32 + 7 * q.octave as i32;
        match p.head_shapes.iter().find(|h| h.0 == pos).map(|h| h.1) {
            Some(1) => "\\tweak style #'cross ".into(),
            Some(2) => "\\tweak style #'xcircle ".into(),
            Some(3) => "\\tweak style #'diamond ".into(),
            Some(4) => "\\tweak style #'triangle ".into(),
            _ => String::new(),
        }
    }

    /// An event at its written length (`ratio`: written over sounding).
    fn event_in(&self, p: &Part, e: &Event, slurs: &[(usize, &Slur)], ratio: Frac) -> String {
        // Rests split on the beats, as ours.
        // Notes across barlines split there, rests on the beats, as ours.
        let values = match (e.pitches.is_empty(), ratio == Frac::int(1)) {
            (true, true) => rest_values(&bars(self.s), e),
            (false, true) => note_values(&bars(self.s), e),
            _ => decompose(e.dur * ratio),
        };
        let mut out = String::new();
        let cue = e.art & art::CUE != 0;
        if cue {
            out.push_str("\\tiny ");
        }
        for (k, v) in values.iter().enumerate() {
            let first = k == 0;
            let last = k + 1 == values.len();
            out.push_str(&self.body(p, e, &value(*v), first, last, slurs));
        }
        if cue {
            out.push_str("\\normalsize ");
        }
        out
    }

    /// An event inside a tremolo, at the tremolo's unit.
    fn event(&self, p: &Part, e: &Event, slurs: &[(usize, &Slur)], unit: Option<Frac>) -> String {
        let d = unit.map_or_else(|| "4".to_string(), |u| u.den.to_string());
        self.body(p, e, &d, true, true, slurs)
    }

    /// One written piece of an event: heads, duration and what is attached
    /// (to the first piece; ties between pieces).
    fn body(&self, p: &Part, e: &Event, dur: &str, first: bool, last: bool, slurs: &[(usize, &Slur)]) -> String {
        let mut out = String::new();
        let tie_on = !last || e.pitches.iter().all(|q| q.tie) && !e.pitches.is_empty();
        let finger = |i: usize| {
            let f = e.fingering.get(i).copied().filter(|f| *f > 0 && first).map_or(String::new(), |f| format!("-{f}"));
            // A string chosen by hand (the TabStaff follows it).
            let s = e.strings.get(i).copied().filter(|s| *s > 0 && first && !p.tab.is_empty()).map_or(String::new(), |s| format!("\\{s}"));
            f + &s
        };
        match e.pitches.len() {
            0 => {
                let _ = write!(out, "{}r{dur}", self.ids(0, e.id));
            }
            1 => {
                let q = &e.pitches[0];
                let _ = write!(out, "{}{}{}{dur}{}", self.ids(q.id, e.id), self.head_style(p, q), staff_pitch(p, q.step, q.alter, q.octave), finger(0));
            }
            _ => {
                let heads: Vec<String> = e
                    .pitches
                    .iter()
                    .enumerate()
                    .map(|(i, q)| {
                        let tie = if last && q.tie && !tie_on { "~" } else { "" };
                        format!("{}{}{}{}{tie}", self.ids(q.id, e.id), self.head_style(p, q), staff_pitch(p, q.step, q.alter, q.octave), finger(i))
                    })
                    .collect();
                let _ = write!(out, "<{}>{dur}", heads.join(" "));
            }
        }
        if tie_on && !e.pitches.is_empty() {
            out.push('~');
        }
        if first {
            out.push_str(&self.attached(e, slurs));
        }
        // Slurs close on the last piece.
        if last {
            for (n, _) in slurs.iter().filter(|(_, x)| x.to == e.id && x.from != e.id) {
                let _ = write!(out, "\\={} )", n + 1);
            }
            if e.art & art::BREATH != 0 {
                let _ = write!(out, " {}\\breathe", self.tweak(e.id));
            }
            if e.art & art::CAESURA != 0 {
                out.push_str(" \\caesura");
            }
        }
        out.push(' ');
        out
    }

    /// Articulations, ornaments, dynamics, hairpins, slur starts.
    fn attached(&self, e: &Event, slurs: &[(usize, &Slur)]) -> String {
        let mut out = String::new();
        let t = self.tag(e.id);
        for (bit, name) in [
            (art::STACCATO, "staccato"),
            (art::ACCENT, "accent"),
            (art::TENUTO, "tenuto"),
            (art::MARCATO, "marcato"),
            (art::STACCATISSIMO, "staccatissimo"),
            (art::FERMATA, "fermata"),
            (art::TRILL, "trill"),
            (art::MORDENT, "mordent"),
            (art::TURN, "turn"),
            (art::UP_BOW, "upbow"),
            (art::DOWN_BOW, "downbow"),
            (art::ARPEGGIO, "arpeggio"),
        ] {
            if e.art & bit != 0 {
                let _ = write!(out, "{t}\\{name}");
            }
        }
        if e.art & art::TREMOLO != 0 && e.spans & span::TREM_PAIR == 0 {
            let flags = decompose(e.dur).first().map_or(0, |v| (v.base.max(4) as f64).log2() as i64 - 2);
            let _ = write!(out, ":{}", 8 << (span::strokes(e.spans) as i64 + flags - 1).max(0));
        }
        if e.spans & span::HAIRPIN_END != 0 {
            out.push_str("\\!");
        }
        if let Some(d) = &e.dynamic {
            let _ = write!(out, "{}{}", self.tag(ids::dynamic(e.id)), dynamic(d));
        }
        let words = e.spans & span::TEXT_HAIRPIN != 0;
        if e.spans & span::CRESC_START != 0 {
            let _ = write!(out, "{}{}", self.tag(ids::hairpin(e.id)), if words { "\\cresc" } else { "\\<" });
        } else if e.spans & span::DIM_START != 0 {
            let _ = write!(out, "{}{}", self.tag(ids::hairpin(e.id)), if words { "\\dim" } else { "\\>" });
        }
        if e.spans & span::GLISS != 0 {
            if e.spans & span::WAVY != 0 {
                out.push_str("-\\tweak style #'zigzag ");
            }
            out.push_str("\\glissando");
        }
        if e.spans & span::LET_RING != 0 {
            out.push_str("\\laissezVibrer");
        }
        for (n, sl) in slurs.iter().filter(|(_, x)| x.from == e.id) {
            let dir = match sl.dir {
                1 => "^",
                -1 => "_",
                _ => "",
            };
            let _ = write!(out, "\\={} {dir}{}(", n + 1, self.tweak(sl.id));
        }
        out
    }

    /// The lyrics of a voice's verse, timed by the notes they are under.
    fn lyrics(&self, v: &Voice, verse: u8) -> Option<String> {
        let syl: Vec<(&Event, &Lyric)> = v.events.iter().filter_map(|e| e.lyrics.iter().find(|l| l.verse == verse).map(|l| (e, l))).collect();
        if syl.is_empty() {
            return None;
        }
        let mut out = String::new();
        if syl[0].0.start > Frac::ZERO {
            let _ = write!(out, "\\skip {} ", length(syl[0].0.start));
        }
        for (k, (e, l)) in syl.iter().enumerate() {
            let end = syl.get(k + 1).map_or(e.start + e.dur, |n| n.0.start);
            let _ = write!(out, "{}{}{} ", self.tweak(ids::lyric(e.id, verse)), quote(&l.text), length(end - e.start));
            // (A hyphen into nothing: LilyPond drops it.)
            if l.hyphen && k + 1 < syl.len() {
                out.push_str("-- ");
            }
            if l.extend {
                out.push_str("__ ");
            }
        }
        Some(out)
    }

    /// The chord symbols over a staff.
    fn chords(&self, p: &Part) -> Option<String> {
        if p.chords.is_empty() {
            return None;
        }
        let mut cs: Vec<&ChordSymbol> = p.chords.iter().collect();
        cs.sort_by_key(|c| c.at);
        let mut out = String::new();
        let mut now = Frac::ZERO;
        for (k, c) in cs.iter().enumerate() {
            if c.at > now {
                let _ = write!(out, "s{} ", length(c.at - now));
            }
            let end = cs.get(k + 1).map_or(self.s.length.max(c.at + Frac::new(1, 4)), |n| n.at);
            let id = self.once_id("ChordName", c.id);
            match (c.kind.is_chord(), chord_mode(&c.text)) {
                (true, Some(ch)) => {
                    let (root, rest) = ch.split_at(ch.find([':', '/']).unwrap_or(ch.len()));
                    let _ = write!(out, "{id}{root}{}{rest} ", length(end - c.at));
                }
                _ => {
                    let _ = write!(out, "{id}\\once \\override ChordName.text = \\markup {} c{} ", quote(&c.text), length(end - c.at));
                }
            }
            now = end;
        }
        Some(out)
    }

    fn write(&self) -> String {
        let s = self.s;
        let mut ly = String::from("\\version \"2.24.0\"\n");
        if self.o.report {
            ly.push_str(REPORT);
            ly.push_str(CZ);
        }
        // The page.
        if let Some(pg) = self.o.page {
            let pt = 4.0 * pg.space_mm * 72.27 / 25.4;
            let _ = writeln!(ly, "#(set-global-staff-size {pt:.3})");
            let mm = |ss: f32| format!("{:.3}\\mm", ss * pg.space_mm);
            let _ = writeln!(
                ly,
                "\\paper {{ paper-width = {} paper-height = {} left-margin = {} right-margin = {} top-margin = {} bottom-margin = {} }}",
                mm(pg.width),
                mm(pg.height),
                mm(pg.margin_x),
                mm(pg.margin_x),
                mm(pg.margin_y),
                mm(pg.margin_y)
            );
        } else {
            let _ = writeln!(ly, "#(set-global-staff-size {})", self.o.staff_pt.unwrap_or(18.0));
        }
        let _ = writeln!(ly, "\\paper {{ tagline = ##f {} }}", self.o.paper);
        if self.o.systems.is_some() {
            ly.push_str("\\layout { \\context { \\Score \\override NonMusicalPaperColumn.line-break-permission = ##f } }\n");
            if self.o.pages.is_some() {
                ly.push_str("\\layout { \\context { \\Score \\override NonMusicalPaperColumn.page-break-permission = ##f } }\n");
            }
        }
        // The header.
        ly.push_str("\\header {\n");
        for (k, v) in [("title", &s.title), ("subtitle", &s.subtitle), ("composer", &s.composer), ("arranger", &s.arranger), ("poet", &s.lyricist), ("copyright", &s.copyright)] {
            if !v.is_empty() {
                let _ = writeln!(ly, "  {k} = {}", quote(v));
            }
        }
        ly.push_str("  tagline = ##f\n}\n\n");

        // The staves (audio tracks are left out), named for cross-staff notes.
        let staves: Vec<usize> = (0..s.parts.len()).filter(|&i| !s.parts[i].audio).collect();
        // (A division's staff named for it, which the import reads.)
        let names: Vec<String> = (0..s.parts.len()).map(|i| if s.parts[i].division >= 2 { format!("staff{i}-div{}", s.parts[i].division) } else { format!("staff{i}") }).collect();
        let voice_name = |pi: usize, vi: usize| format!("p{}v{}", letters(pi), letters(vi));
        for &pi in &staves {
            let p = &s.parts[pi];
            for (vi, v) in p.voices.iter().enumerate() {
                let _ = writeln!(ly, "{} = {{ {} }}", voice_name(pi, vi), self.voice(pi, v, &names));
            }
        }
        ly.push('\n');
        ly.push_str("\\score {\n  <<\n");
        let first = staves.first().copied();
        let mut k = 0;
        while k < staves.len() {
            let pi = staves[k];
            let p = &s.parts[pi];
            // A grand staff (brace) or a bracketed group.
            let (group_end, open, close) = if p.brace && k + 1 < staves.len() {
                (k + 2, format!("    \\new PianoStaff \\with {{ instrumentName = {} shortInstrumentName = {} }} <<\n", quote(&p.name), quote(&p.abbr)), "    >>\n")
            } else if p.group != 0 {
                let mut j = k + 1;
                while j < staves.len() && s.parts[staves[j]].group == p.group {
                    j += 1;
                }
                if j > k + 1 {
                    (j, "    \\new StaffGroup <<\n".to_string(), "    >>\n")
                } else {
                    (k + 1, String::new(), "")
                }
            } else {
                (k + 1, String::new(), "")
            };
            // Chord symbols go over the group.
            for &qi in &staves[k..group_end] {
                if let Some(c) = self.chords(&s.parts[qi]) {
                    let _ = writeln!(ly, "    \\new ChordNames \\chordmode {{ {c}}}");
                }
            }
            ly.push_str(&open);
            for &qi in &staves[k..group_end] {
                let q = &s.parts[qi];
                let named = !(p.brace && k + 1 < staves.len());
                let mut with = String::new();
                if named {
                    let _ = write!(with, "instrumentName = {} shortInstrumentName = {} ", quote(&q.name), quote(&q.abbr));
                }
                if q.scale > 0.0 && q.scale < 0.99 {
                    let _ = write!(with, "\\magnifyStaff #{:.3} ", q.scale);
                }
                // A division's staff only where it has notes.
                if q.division >= 2 {
                    with.push_str("\\RemoveAllEmptyStaves ");
                }
                let _ = writeln!(ly, "    \\new Staff = {} \\with {{ {with}}} <<", quote(&names[qi]));
                let _ = writeln!(ly, "      \\new Voice {{ {} }}", self.structure(q, Some(qi) == first));
                let _ = writeln!(ly, "      \\new Voice {{ {} }}", self.attachments(q));
                let many = q.voices.len() > 1;
                for (vi, v) in q.voices.iter().enumerate() {
                    // (Voices count from 1.)
                    let style = if many { ["\\voiceOne ", "\\voiceTwo ", "\\voiceThree ", "\\voiceFour "][(v.index.max(1) as usize - 1).min(3)] } else { "" };
                    let _ = writeln!(ly, "      \\new Voice = {} {{ {style}\\{} }}", quote(&voice_name(qi, vi)), voice_name(qi, vi));
                }
                ly.push_str("    >>\n");
                // Lyrics under the staff, verse by verse: each below the
                // one before (every `alignBelowContext` of the staff itself
                // would go straight under it, the later verses above).
                let mut above = names[qi].clone();
                let mut n = 0;
                for v in &q.voices {
                    let verses: std::collections::BTreeSet<u8> = v.events.iter().flat_map(|e| e.lyrics.iter().map(|l| l.verse)).collect();
                    for verse in verses {
                        if let Some(l) = self.lyrics(v, verse) {
                            n += 1;
                            let name = format!("{}-lyrics{n}", names[qi]);
                            let _ = writeln!(ly, "    \\new Lyrics = {} \\with {{ alignBelowContext = {} }} \\lyricmode {{ {l}}}", quote(&name), quote(&above));
                            above = name;
                        }
                    }
                }
                // A tablature staff under it.
                if !q.tab.is_empty() {
                    // With a capo the strings sound higher and frets count from it.
                    let tuning: Vec<String> = q.tab.iter().map(|k| midi_pitch(k.saturating_add(q.capo).min(127))).collect();
                    let _ = write!(ly, "    \\new TabStaff \\with {{ stringTunings = \\stringTuning <{}> }} << ", tuning.join(" "));
                    for vi in 0..q.voices.len() {
                        let _ = write!(ly, "\\new TabVoice \\{} ", voice_name(qi, vi));
                    }
                    ly.push_str(">>\n");
                }
            }
            ly.push_str(close);
            k = group_end;
        }
        // Notes across a barline are split there and tied, as ours are.
        ly.push_str("  >>\n  \\layout { \\context { \\Score rehearsalMarkFormatter = #format-mark-box-letters } \\context { \\Voice \\remove Note_heads_engraver \\consists Completion_heads_engraver \\remove Rest_engraver \\consists Completion_rest_engraver } }\n}\n");
        ly
    }
}

/// The event with only the ties LilyPond can write: a tie needs the same
/// pitch in the next note (a tie into another pitch, or into nothing, is
/// left out).
/// Nothing in a voice from `from` to `to`: spacers, but voice 1's empty
/// bars have a bar rest, as ours do.
fn gap(v: &Voice, bars: &[(Frac, Frac, &Meter, Frac)], from: Frac, to: Frac) -> String {
    let mut out = String::new();
    if v.index != 1 {
        if to > from {
            let _ = write!(out, "s{} ", length(to - from));
        }
        return out;
    }
    // The first voice leaves no time unwritten, as ours: a whole bar is a
    // bar rest, any other gap rests split on the beats.
    for &(start, len, m, phase) in bars.iter().filter(|b| b.0 + b.1 > from && b.0 < to) {
        let (a, b) = (from.max(start), to.min(start + len));
        if a == start && b == start + len && phase.is_zero() {
            if let [nv] = decompose(len)[..] {
                let _ = write!(out, "R{} ", value(nv));
                continue;
            }
        }
        let rest = Event { strings: vec![], id: 0, start: a, dur: b - a, pitches: vec![], art: 0, dynamic: None, spans: 0, lyrics: vec![], graces: vec![], fingering: vec![] };
        for nv in rest_values(&[(start, len, m, phase)], &rest) {
            let _ = write!(out, "r{} ", value(nv));
        }
    }
    out
}

/// A rest's written values: in each bar it covers, split on the beats.
fn rest_values(bars: &[(Frac, Frac, &Meter, Frac)], e: &Event) -> Vec<NoteValue> {
    let end = e.start + e.dur;
    let mut out = Vec::new();
    let mut t = e.start;
    for &(start, len, m, phase) in bars.iter().filter(|b| b.0 + b.1 > e.start && b.0 < end) {
        let b = end.min(start + len);
        let beat = if m.den >= 8 && m.num % 3 == 0 && m.num > 3 { Frac::new(3, m.den) } else { Frac::new(1, m.den.max(1)) };
        out.extend(decompose_rest(t - start + phase, b - t, beat));
        t = b;
    }
    if t < end || out.is_empty() {
        out.extend(decompose(end - t));
    }
    out
}

/// A note's written values: in each bar it covers, tied across.
fn note_values(bars: &[(Frac, Frac, &Meter, Frac)], e: &Event) -> Vec<NoteValue> {
    let end = e.start + e.dur;
    let mut out = Vec::new();
    let mut t = e.start;
    for &(start, len, _, _) in bars.iter().filter(|b| b.0 + b.1 > e.start && b.0 < end) {
        let b = end.min(start + len);
        out.extend(decompose(b - t));
        t = b;
    }
    if t < end || out.is_empty() {
        out.extend(decompose(end - t));
    }
    out
}

/// The bars: start, length, the signature they are grouped by, and where
/// in that signature's bar they start (a pickup's phase).
fn bars(s: &Score) -> Vec<(Frac, Frac, &Meter, Frac)> {
    let mut out = Vec::new();
    for (i, m) in s.meter.iter().enumerate() {
        let end = s.meter.get(i + 1).map_or(s.length, |n| n.at);
        let len = Frac::new(m.num, m.den);
        if len <= Frac::ZERO {
            continue;
        }
        if m.pickup {
            let sig = s.meter.get(i + 1).unwrap_or(m);
            out.push((m.at, len, sig, Frac::new(sig.num, sig.den) - len));
            continue;
        }
        let mut t = m.at;
        while t < end {
            out.push((t, len, m, Frac::ZERO));
            t = t + len;
        }
    }
    out
}

/// Beams set by hand: in a bar of a voice with any, the engraver's groups
/// written out (see `corinzia_score::beams`) with automatic beams off.
/// The event indices to turn them off before, and what follows events.
fn hand_beams(s: &Score, v: &Voice) -> (Vec<usize>, BTreeMap<usize, String>) {
    use corinzia_score::beams::{groups, BeamNote};
    let (mut off, mut after) = (Vec::new(), BTreeMap::<usize, String>::new());
    if v.events.iter().all(|e| e.spans & span::BEAMS == 0) {
        return (off, after);
    }
    for (start, len, m, phase) in bars(s) {
        let idx: Vec<usize> = (0..v.events.len()).filter(|&k| v.events[k].start >= start && v.events[k].start < start + len).collect();
        if idx.iter().all(|&k| v.events[k].spans & span::BEAMS == 0) {
            continue;
        }
        let notes: Vec<BeamNote> = idx
            .iter()
            .map(|&k| {
                let e = &v.events[k];
                let mut around: Vec<(usize, &Tuplet)> = v.tuplets.iter().enumerate().filter(|(_, t)| e.start >= t.start && e.start < t.start + t.length).collect();
                around.sort_by(|a, b| a.1.start.cmp(&b.1.start).then(b.1.length.cmp(&a.1.length)));
                let r = around.iter().fold(Frac::int(1), |r, t| r * Frac::new(t.1.actual, t.1.normal));
                let base = decompose(e.dur * r).first().map_or(4, |nv| nv.base);
                let beams = match base {
                    8 => 1,
                    16 => 2,
                    32 => 3,
                    b if b >= 64 => 4,
                    _ => 0,
                };
                let trem = e.spans & span::TREM_PAIR != 0 || k > 0 && v.events[k - 1].spans & span::TREM_PAIR != 0;
                BeamNote { rel: e.start - start + phase, beams: if trem { 0 } else { beams }, rest: e.pitches.is_empty(), hand: e.spans & span::BEAMS, tuplet: around.last().map(|a| a.0) }
            })
            .collect();
        off.push(idx[0]);
        for g in groups(m.num, m.den, &m.beams, &notes) {
            after.entry(idx[g[0]]).or_default().push_str("[ ");
            after.entry(idx[g[g.len() - 1]]).or_default().push_str("] ");
        }
        after.entry(idx[idx.len() - 1]).or_default().push_str("\\autoBeamOn ");
    }
    (off, after)
}

fn ties_kept(e: &Event, next: Option<&Event>) -> Event {
    let mut e = e.clone();
    for q in e.pitches.iter_mut().filter(|q| q.tie) {
        q.tie = next.is_some_and(|n| n.start == e.start + e.dur && n.pitches.iter().any(|o| (o.step, o.alter, o.octave) == (q.step, q.alter, q.octave)));
    }
    e
}

/// A MIDI key as a LilyPond pitch (sharps).
fn midi_pitch(k: u8) -> String {
    const STEPS: [(u8, i8); 12] = [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (3, 0), (3, 1), (4, 0), (4, 1), (5, 0), (5, 1), (6, 0)];
    let (step, alter) = STEPS[(k % 12) as usize];
    pitch(step, alter, (k / 12) as i8 - 1)
}

/// A name of letters for a number (LilyPond's identifiers take no digits).
fn letters(mut n: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (n % 26) as u8) as char);
        n /= 26;
        if n == 0 {
            break s;
        }
        n -= 1;
    }
}

/// The score as a LilyPond file.
pub fn score(s: &Score, o: &Options) -> String {
    Writer { s, o }.write()
}

/// A movement's document as a LilyPond file.
pub fn write(doc: &Document) -> Result<String, String> {
    let mut s = doc.score.clone();
    if s.composer.is_empty() {
        s.composer = doc.composer.clone();
    }
    if s.title.is_empty() {
        s.title = doc.title.clone();
    }
    Ok(score(&s, &Options::default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitches_keys_and_chords_are_spelt_as_lilypond_spells_them() {
        assert_eq!(pitch(0, 0, 4), "c'");
        assert_eq!(pitch(3, 1, 5), "fis''");
        assert_eq!(pitch(6, -1, 2), "bes,");
        assert_eq!(key(2, false), "\\key d \\major");
        assert_eq!(key(-3, true), "\\key c \\minor");
        assert_eq!(chord_mode("A7/C♯").as_deref(), Some("a:7/cis"));
        assert_eq!(chord_mode("Bm").as_deref(), Some("b:m"));
        assert_eq!(chord_mode("E♭maj7").as_deref(), Some("ees:maj7"));
        assert_eq!(chord_mode("A7♭9").as_deref(), Some("a:7.9-"));
        assert_eq!(chord_mode("Hm"), None);
        assert_eq!(length(Frac::new(3, 8)), "1*3/8");
        assert_eq!(letters(0), "A");
        assert_eq!(letters(27), "AB");
    }
}
