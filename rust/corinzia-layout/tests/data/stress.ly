\version "2.24.0"
% The stress-test score of tests/stress.rs as LilyPond writes it: the
% reference the engraver is measured against. Kept in step with
% `stress_score()` by hand.
%
% Every drawn object is reported on stdout when the systems are output:
%   STAFF <system> <y0> <y1>
%   GROB <system> <name> <when num> <when den> <grace> <column x> <x0> <x1> <y0> <y1> <text>
% in staff spaces relative to the system, y up; `when` in whole notes.

#(set-global-staff-size 18)
\header { title = "Stress Test" tagline = ##f }
\paper {
  #(set-paper-size "a4")
  top-margin = 12.7\mm bottom-margin = 12.7\mm
  left-margin = 12.7\mm right-margin = 12.7\mm
  print-page-number = ##f
  tagline = ##f
}

#(define cz-system 0)
#(define (cz-text grob)
   (let ((t (ly:grob-property grob 'text #f)))
     (cond ((string? t) t)
           ((markup? t) (markup->string t))
           (else ""))))
#(define (cz-column g)
   (cond ((ly:spanner? g) (let ((b (ly:spanner-bound g LEFT))) (if (ly:grob? b) (cz-column b) #f)))
         ((ly:item? g) (ly:item-get-column g))
         (else #f)))
#(define (cz-report sys)
   (set! cz-system (1+ cz-system))
   (for-each
    (lambda (st)
      (let ((ye (ly:grob-extent st sys Y)))
        (format #t "STAFF ~a ~,3f ~,3f\n" cz-system (car ye) (cdr ye))))
    (filter (lambda (g) (eq? (grob::name g) 'StaffSymbol))
            (ly:grob-array->list (ly:grob-object sys 'all-elements))))
   (for-each
    (lambda (g)
      (let ((st (ly:grob-property g 'stencil #f)))
        (if (and (ly:stencil? st) (not (ly:stencil-empty? st)))
            (let ((xe (ly:grob-extent g sys X)) (ye (ly:grob-extent g sys Y))
                  (col (cz-column g)))
              (if (and (number? (car xe)) (< (car xe) (cdr xe)) (< (car ye) (cdr ye)))
                  (let* ((wh (if col (ly:grob-property col 'when #f) #f))
                         (m (if (ly:moment? wh) (ly:moment-main wh) 0))
                         (gr (if (ly:moment? wh) (ly:moment-grace wh) 0))
                         (cx (if col (ly:grob-relative-coordinate col sys X) 0)))
                    (format #t "GROB ~a ~a ~a ~a ~a ~,3f ~,3f ~,3f ~,3f ~,3f ~a\n" cz-system (grob::name g)
                            (numerator m) (denominator m) (if (< gr 0) 1 0) cx
                            (car xe) (cdr xe) (car ye) (cdr ye)
                            (string-map (lambda (c) (if (char-whitespace? c) #\_ c)) (cz-text g)))))))))
    (ly:grob-array->list (ly:grob-object sys 'all-elements))))

#(define (cz-shape g)
   (let ((n (ly:pitch-steps (ly:event-property (event-cause g) 'pitch))))
     (case n ((10) 'cross) ((9) 'xcircle) ((8) 'diamond) ((5) 'triangle) (else 'default))))

\layout {
  \context { \Score
    \numericTimeSignature
    \override System.stencil = #(grob-transformer 'stencil (lambda (g orig) (cz-report g) orig))
  }
}

% Keys, meters and barlines: in every staff.
global = {
  \tag #'keys \key d \major \time 4/4
  s1 \bar ".|:" s1 s1 \bar ":|." s1 \bar "||"
  \tag #'keys \key f \major \time 2/2
  s1 \bar ":|.|:" s1 \bar "|."
}
% Tempi, marks, voltas and navigation: once, over the top staff.
marks = {
  \tempo "Allegro" 4 = 132
  s1
  \mark \default \segnoMark 1
  s1
  \set Score.repeatCommands = #'((volta "1."))
  s1
  \textEndMark \markup { "To Coda" \musicglyph "scripts.coda" }
  \set Score.repeatCommands = #'((volta #f) (volta "2."))
  s1
  \textEndMark "D.S. al Coda"
  \set Score.repeatCommands = #'((volta #f))
  \tempo "Meno mosso" 4 = 96 \mark \default
  s1
  \codaMark 1
  s1
}

soprano = \relative c'' {
  d8-.(\f\< _\markup \italic "dolce" e-. fis-> g-- a4)\ff \grace b16 a4\fermata
  \tuplet 3/2 { b8 a g } fis4\trill e8-1 d-2 cis4\mordent
  <d fis a>2\arpeggio\p\> _\markup \italic "molto espress." b4\turn a4\!
  \ottava #1 a16\ff b cis d e fis g a b2\breathe \ottava #0
  g4\upbow fis\downbow e-^ d-!
  d1\fermata\pp\startTrillSpan
  <>\stopTrillSpan
}
words = \lyricmode {
  \set ignoreMelismata = ##t
  Glo -- ri -- a in ex -- cel -- sis De -- o et in ter -- ra
  _ _ _ pax _ ho -- _ mi -- _ ni -- _ bus
}

rightHand = \relative c' {
  <fis a d>4-> <e g cis> <d fis b>2 | e'8^\markup \italic "sim." dis e fis g4 gis | a2 <a, cis e>4. r8
  | \acciaccatura b'8 a4 g8 fis e4 eis | fis1 | <d fis a d>1
}
inner = \relative c' { a4 b cis d | cis2 b | a1 | d2 cis | d1 | a1 }
leftHand = \relative c, {
  \clef bass d4\mf\sustainOn fis a d | a2 g | fis8\sustainOff\sustainOn a d fis a4 a,
  | b4\sustainOff cis d eis | << d,1 { s2 \clef tenor s2 } >> | d1
}
perc = \relative c'' {
  \override NoteHead.style = #cz-shape
  f8\mp^\markup \italic "l.v." f d4 a8 a e'4 | f8 f d4 a8 a e'4 | f4 d a e' | f8 f d4 a8 a e'4 | f2 d | e1
}
harmonies = \chordmode {
  d2 a:7/cis b:m e:7 a:sus4 a d g:maj7 d/fis e:m7 a:7.9- d
}

\score {
  <<
    \new Staff \with { instrumentName = "Soprano" shortInstrumentName = "S." } <<
      \global \marks
      \new Voice = "sop" \soprano
    >>
    \new Lyrics \lyricsto "sop" \words
    \new ChordNames \harmonies
    \new PianoStaff \with { instrumentName = "Piano" shortInstrumentName = "Pno." } <<
      \new Staff << \global { \voiceOne \rightHand } \\ { \voiceTwo \inner } >>
      \new Staff << \global \leftHand >>
    >>
    \new Staff \with { instrumentName = "Percussion" shortInstrumentName = "Perc." } << \removeWithTag #'keys \global \perc >>
  >>
  \layout { }
}
