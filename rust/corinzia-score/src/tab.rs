//! Fretted strings: which string and fret play each note of a chord.
//!
//! Shared by the tablature engraver and playback (a strumming engine needs
//! the same string choice the tab shows). Strings are numbered as players
//! number them: 1 is the highest; a tuning lists open strings lowest
//! first, as MIDI keys. With a capo, frets count from the capo (fret 0 is
//! the capoed string), as tablature writes them.

/// The highest fret a note may be placed on.
pub const MAX_FRET: i32 = 24;

/// Where a note is played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placed {
    /// 1: the highest string.
    pub string: u8,
    /// From the capo (or the nut without one).
    pub fret: u8,
}

/// The fret of `key` on string `string` (1 the highest), if it can be
/// played there.
pub fn fret_on(key: i32, string: u8, tuning: &[u8], capo: u8) -> Option<u8> {
    let n = tuning.len();
    let s = string as usize;
    if s == 0 || s > n {
        return None;
    }
    let open = tuning[n - s] as i32 + capo as i32;
    let f = key - open;
    (0..=MAX_FRET - capo as i32).contains(&f).then_some(f as u8)
}

/// The sounding key of `fret` on `string` (1 the highest).
pub fn key_of(string: u8, fret: u8, tuning: &[u8], capo: u8) -> Option<i32> {
    let n = tuning.len();
    let s = string as usize;
    (s >= 1 && s <= n).then(|| tuning[n - s] as i32 + capo as i32 + fret as i32)
}

/// Places a chord's notes (`keys`: sounding MIDI keys, bottom head to
/// top) on strings. `forced[i]` is a string chosen for head `i` (0 or
/// missing: free). Forced heads keep their string when the note can be
/// played on it; the others take free strings, as many as can be placed,
/// preferring higher strings for higher notes (the lowest frets). A head
/// that cannot be played (out of range, a forced string that cannot reach
/// it, more notes than strings) is `None`: callers must show or report
/// it, never drop it silently.
pub fn assign(keys: &[i32], forced: &[u8], tuning: &[u8], capo: u8) -> Vec<Option<Placed>> {
    let n = tuning.len();
    let mut out: Vec<Option<Placed>> = vec![None; keys.len()];
    let mut used = vec![false; n + 1];
    for (i, &k) in keys.iter().enumerate() {
        let s = forced.get(i).copied().unwrap_or(0);
        if s == 0 || used.get(s as usize).copied().unwrap_or(true) {
            continue;
        }
        if let Some(fret) = fret_on(k, s, tuning, capo) {
            used[s as usize] = true;
            out[i] = Some(Placed { string: s, fret });
        }
    }
    // The free heads, top down: a small search for the placement that
    // plays the most of them, the first found preferring high strings.
    let free: Vec<usize> = (0..keys.len()).rev().filter(|&i| forced.get(i).copied().unwrap_or(0) == 0).collect();
    let mut best: (usize, Vec<Option<u8>>) = (0, vec![None; free.len()]);
    let mut cur = vec![None; free.len()];
    search(keys, &free, 0, 0, tuning, capo, &mut used, &mut cur, &mut best);
    for (j, &i) in free.iter().enumerate() {
        if let Some(s) = best.1[j] {
            out[i] = fret_on(keys[i], s, tuning, capo).map(|fret| Placed { string: s, fret });
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn search(keys: &[i32], free: &[usize], j: usize, placed: usize, tuning: &[u8], capo: u8, used: &mut [bool], cur: &mut Vec<Option<u8>>, best: &mut (usize, Vec<Option<u8>>)) {
    if placed > best.0 || (best.0 == 0 && j == 0) {
        *best = (placed, cur.clone());
    }
    if j == free.len() || best.0 == free.len() || placed + (free.len() - j) <= best.0 {
        return;
    }
    // Strings below the one taken by the head above, so voices keep their
    // order (higher note, higher string).
    let above = (0..j).rev().find_map(|q| cur[q]).unwrap_or(0);
    for s in (above + 1)..=(tuning.len() as u8) {
        if !used[s as usize] && fret_on(keys[free[j]], s, tuning, capo).is_some() {
            used[s as usize] = true;
            cur[j] = Some(s);
            search(keys, free, j + 1, placed + 1, tuning, capo, used, cur, best);
            cur[j] = None;
            used[s as usize] = false;
            if best.0 == free.len() {
                return;
            }
        }
    }
    search(keys, free, j + 1, placed, tuning, capo, used, cur, best);
}

#[cfg(test)]
mod tests {
    use super::*;
    const GTR: [u8; 6] = [40, 45, 50, 55, 59, 64];
    const BASS5: [u8; 5] = [23, 28, 33, 38, 43];

    fn strings(p: &[Option<Placed>]) -> Vec<Option<(u8, u8)>> {
        p.iter().map(|x| x.map(|p| (p.string, p.fret))).collect()
    }

    #[test]
    fn single_notes_take_the_highest_string_that_reaches() {
        assert_eq!(strings(&assign(&[64], &[], &GTR, 0)), [Some((1, 0))]);
        assert_eq!(strings(&assign(&[40], &[], &GTR, 0)), [Some((6, 0))]);
        // Low B only on a five-string bass.
        assert_eq!(strings(&assign(&[23], &[], &BASS5, 0)), [Some((5, 0))]);
        assert_eq!(strings(&assign(&[23], &[], &BASS5[1..], 0)), [None]);
    }

    #[test]
    fn a_chord_that_greed_would_break_is_still_placed() {
        // An open C major shape, C3 E3 G3 C4 E4: five strings, one each.
        let c = assign(&[48, 52, 55, 60, 64], &[], &GTR, 0);
        assert!(c.iter().all(|p| p.is_some()));
        let mut s: Vec<u8> = c.iter().map(|p| p.unwrap().string).collect();
        s.dedup();
        assert_eq!(s.len(), 5);
        // Two notes only the top string reaches: one is reported, not lost.
        let hi = assign(&[86, 88], &[], &GTR, 0);
        assert_eq!(hi.iter().filter(|p| p.is_none()).count(), 1);
    }

    #[test]
    fn forced_strings_and_capo() {
        // A3 forced on string 4 (D): fret 7, not the open 5th string.
        assert_eq!(strings(&assign(&[57], &[4], &GTR, 0)), [Some((4, 7))]);
        // A forced string that cannot reach it: reported.
        assert_eq!(strings(&assign(&[40], &[1], &GTR, 0)), [None]);
        // Capo 2: open low string is F#2, E2 no longer playable.
        assert_eq!(strings(&assign(&[42], &[], &GTR, 2)), [Some((6, 0))]);
        assert_eq!(strings(&assign(&[40], &[], &GTR, 2)), [None]);
        assert_eq!(key_of(6, 0, &GTR, 2), Some(42));
    }
}
