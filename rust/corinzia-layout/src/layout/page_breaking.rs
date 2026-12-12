//! Breaking systems and pages together, as LilyPond's optimal page breaker
//! does: for each candidate number of systems, the best line breaking, put
//! on the pages that suit it best, and of those the one whose line forces
//! and (ten times weighted) page forces sum least.
//!
//! Ported from GNU LilyPond (`lily/optimal-page-breaking.cc`,
//! `lily/page-breaking.cc`, `lily/page-spacing.cc`,
//! `lily/constrained-breaking.cc`), Copyright (C) 2006–2026 Joe Neeman and
//! the LilyPond authors, under the GNU General Public License, version 3 or
//! later (see `THIRD-PARTY-NOTICES.md`).
//!
//! Not ported: `min-systems-per-page`, `max-systems-per-page`,
//! `systems-per-page`, `page-count`, page turns, footnotes, orphans, and
//! the difference between a system's shape at its start and further on
//! (`Line_shape` keeps one extent for both).

/// LilyPond's `BAD_SPACING_PENALTY`.
pub(super) const BAD_SPACING: f64 = 1e6;
/// `page-spacing-weight` (paper-defaults-init.ly).
const PAGE_SPACING_WEIGHT: f64 = 10.0;

/// A candidate line's force from bar `a` to bar `b`.
pub(super) type ForceFn<'a> = dyn Fn(usize, usize) -> f64 + 'a;

/// `Constrained_breaking` over one chunk (bars `lo..hi`): for every number
/// of lines its breaking of least demerits.
pub(super) struct Constrained {
    lo: usize,
    n: usize,
    // lines[a][b - a - 1]: the force of a line of bars lo + a .. lo + b.
    lines: Vec<Vec<f64>>,
    // best[k][b]: (demerits, the break before) of bars ..b on k + 1 lines.
    best: Vec<Vec<(f64, usize)>>,
}

impl Constrained {
    /// The table for bars `lo..hi`, a line's demerits its force squared
    /// plus the square of its change from the line before's
    /// (`combine_demerits`; the first line's from none).
    pub(super) fn new(force: &ForceFn, lo: usize, hi: usize) -> Self {
        let n = hi - lo;
        let mut lines: Vec<Vec<f64>> = vec![vec![f64::INFINITY; n]; n];
        for a in 0..n {
            for b in a + 1..=n {
                let f = force(lo + a, lo + b);
                lines[a][b - a - 1] = f;
                if f.is_infinite() {
                    break;
                }
            }
        }
        let mut c = Constrained { lo, n, lines, best: Vec::new() };
        for k in 0..n {
            let mut row = vec![(f64::INFINITY, 0usize); n + 1];
            for (b, cell) in row.iter_mut().enumerate().skip(k + 1) {
                if k == 0 {
                    let f = c.line(0, b);
                    if f.is_finite() {
                        *cell = (2.0 * f * f, 0);
                    }
                    continue;
                }
                // (LilyPond tries the latest break first and stops at the
                // first line that cannot be.)
                for a in (k..b).rev() {
                    let f = c.line(a, b);
                    if f.is_infinite() {
                        break;
                    }
                    let (prev_dem, prev_a) = c.best[k - 1][a];
                    if prev_dem.is_infinite() {
                        continue;
                    }
                    let prev_f = c.line(prev_a, a);
                    let dem = prev_dem + f * f + (prev_f - f) * (prev_f - f);
                    if dem < cell.0 {
                        *cell = (dem, a);
                    }
                }
            }
            c.best.push(row);
        }
        if crate::trace::on() {
            for k in 1..=n {
                let sc = c.line_demerits(k);
                crate::trace!("BREAKS {k} {sc:.6} {}", if sc.is_finite() { c.breaking(k).iter().map(|l| format!("{}:{:.6}", l.1, l.2)).collect::<Vec<_>>().join(" ") } else { String::new() });
            }
        }
        c
    }

    fn line(&self, a: usize, b: usize) -> f64 {
        self.lines[a][b - a - 1]
    }

    fn valid(&self, count: usize) -> bool {
        count >= 1 && count <= self.n && self.best[count - 1][self.n].0.is_finite()
    }

    /// `min_system_count`: the fewest lines that can be (1 if none can).
    pub(super) fn min_count(&self) -> usize {
        (1..=self.n).find(|&k| self.valid(k)).unwrap_or(1)
    }

    /// `max_system_count`: a line per bar.
    pub(super) fn max_count(&self) -> usize {
        self.n.max(1)
    }

    /// `best_solution`: the count of least demerits, from the fewest up,
    /// stopping at a count no better whose lines are all stretched.
    pub(super) fn ideal_count(&self) -> usize {
        let mut best = (f64::INFINITY, 0usize);
        for k in self.min_count()..=self.max_count() {
            let dem = if self.valid(k) { self.best[k - 1][self.n].0 } else { f64::INFINITY };
            if dem < best.0 {
                best = (dem, k);
            } else if self.breaking(k).iter().all(|l| l.2 >= 0.0) {
                break;
            }
        }
        if best.1 == 0 { self.max_count() } else { best.1 }
    }

    /// `line_details`: the lines (first bar, end bar, force) of the best
    /// breaking into `count` lines; one line of every bar if none can be.
    pub(super) fn breaking(&self, count: usize) -> Vec<(usize, usize, f64)> {
        if self.n == 0 {
            return vec![];
        }
        if !self.valid(count) {
            let f = self.line(0, self.n);
            return vec![(self.lo, self.lo + self.n, f)];
        }
        let mut out = Vec::new();
        let mut b = self.n;
        for k in (0..count).rev() {
            let a = self.best[k][b].1;
            out.push((self.lo + a, self.lo + b, self.line(a, b)));
            b = a;
        }
        out.reverse();
        out
    }

    /// The sum of the squared forces of the best breaking into `count`.
    pub(super) fn line_demerits(&self, count: usize) -> f64 {
        if !self.valid(count) {
            return f64::INFINITY;
        }
        self.breaking(count).iter().map(|l| l.2 * l.2).sum()
    }
}

/// A system or a markup as the page breaker sees it (`Line_details`), in
/// staff spaces with y up and the origin at the system's top staff's
/// middle line.
#[derive(Clone, Debug, Default)]
pub(super) struct Line {
    /// The extent of its ink (`shape_`): (down, up).
    pub shape: (f64, f64),
    /// Where its first and last staves' reference points are (down, up).
    pub refpoint: (f64, f64),
    /// A title or markup (`title_`).
    pub title: bool,
    pub padding: f64,
    pub title_padding: f64,
    pub min_distance: f64,
    pub title_min_distance: f64,
    /// The spring to the next line (`space_`, `title_space_`).
    pub space: f64,
    pub title_space: f64,
    pub inverse_hooke: f64,
    /// Its line force (`force_`; markups: 0).
    pub force: f64,
    /// The page must end after it (`page-break-permission` 'force).
    pub page_break: bool,
    /// The page may not end after it (`page-break-permission` '()).
    pub no_page_break: bool,
    compressed: usize,
    nontitle: usize,
    tallness: f64,
}

impl Line {
    /// A system: `system-system-spacing` to the next system,
    /// `score-markup-spacing` to a markup.
    pub(super) fn system(shape: (f64, f64), refpoint: (f64, f64), force: f64, padding: f64) -> Self {
        let (space, min, title_space, title_padding) = (12.0, 8.0, 12.0, 0.5);
        let mut l = Line { shape, refpoint, padding, title_padding, min_distance: min, space, title_space, force, ..Default::default() };
        l.inverse_hooke = l.full_height() + space;
        l
    }

    /// A markup (a title, a frame): `markup-system-spacing` to the next
    /// system, `markup-markup-spacing` to a markup.
    pub(super) fn markup(shape: (f64, f64), title: bool) -> Self {
        Line { shape, title, space: 5.0, padding: 0.5, title_space: 1.0, title_padding: 0.5, inverse_hooke: 1.0, ..Default::default() }
    }

    fn full_height(&self) -> f64 {
        self.shape.1 - self.shape.0
    }

    /// The stretchable room from this line's ink to the next's.
    fn spring_length(&self, next: &Line) -> f64 {
        let refpoint_dist = self.tallness + self.refpoint.0 - next.refpoint.1;
        let space = if next.title { self.title_space } else { self.space };
        (space - refpoint_dist).max(0.0)
    }
}

/// `compress_lines`: lines the page may not end after merged with the next.
fn compress(orig: &[Line]) -> Vec<Line> {
    let mut ret: Vec<Line> = Vec::new();
    for l in orig {
        match ret.last_mut() {
            Some(old) if old.no_page_break => {
                let mut c = l.clone();
                let padding = if l.title { old.title_padding } else { old.padding };
                // (`Line_shape::piggyback`, one extent for begin and rest.)
                let elevation = old.shape.1 - l.shape.0;
                c.shape = (old.shape.0, elevation + l.shape.1 + padding);
                c.refpoint.1 = old.refpoint.1;
                c.refpoint.0 += c.shape.1 - old.shape.1;
                c.space += old.space;
                c.inverse_hooke += old.inverse_hooke;
                c.compressed = old.compressed + 1;
                c.nontitle = old.nontitle + usize::from(!l.title);
                c.title = old.title;
                *old = c;
            }
            _ => {
                let mut c = l.clone();
                c.compressed = 1;
                c.nontitle = usize::from(!l.title);
                ret.push(c);
            }
        }
    }
    // `calc_line_heights`: each line's height below the one before's.
    let (mut prev_hanging, mut prev_refpoint_hanging) = (0.0f64, 0.0f64);
    for i in 0..ret.len() {
        let mut refpoint_hanging = prev_hanging + ret[i].shape.1;
        if i > 0 {
            let prev = &ret[i - 1];
            let cur = &ret[i];
            let padding = if cur.title { prev.title_padding } else { prev.padding };
            let min_dist = if cur.title { prev.title_min_distance } else { prev.min_distance };
            refpoint_hanging = (refpoint_hanging + padding).max(prev_refpoint_hanging - prev.refpoint.0 + cur.refpoint.1 + min_dist);
        }
        let hanging = refpoint_hanging - ret[i].shape.0;
        ret[i].tallness = hanging - prev_hanging;
        prev_hanging = hanging;
        prev_refpoint_hanging = refpoint_hanging;
    }
    ret
}

/// The paper: printable height, raggedness, and the least room at the
/// top and bottom of a page (`top-system-spacing`, `top-markup-spacing`,
/// `last-bottom-spacing`: padding 1, minimum distance 0).
#[derive(Clone, Copy, Debug)]
pub(super) struct Paper {
    pub page_height: f64,
    pub paper_height: f64,
    pub ragged: bool,
    pub ragged_last: bool,
}

impl Paper {
    fn top_whitespace(&self, l: &Line) -> f64 {
        let (min_distance, padding) = (0.0f64, 1.0f64);
        padding.max(min_distance - l.shape.1).max(0.0)
    }
    fn bottom_whitespace(&self, l: &Line) -> f64 {
        let (min_distance, padding) = (0.0f64, 1.0f64);
        padding.max(min_distance + l.shape.0).max(0.0)
    }
}

/// `Page_spacing`: systems on one page, the force that fills it.
struct PageSpacing<'a> {
    paper: &'a Paper,
    page_height: f64,
    rod_height: f64,
    spring_len: f64,
    inverse_spring_k: f64,
    first: Line,
    last: Line,
    force: f64,
}

impl<'a> PageSpacing<'a> {
    fn new(paper: &'a Paper) -> Self {
        PageSpacing { paper, page_height: paper.page_height, rod_height: 0.0, spring_len: 0.0, inverse_spring_k: 0.0, first: Line::default(), last: Line::default(), force: 0.0 }
    }
    fn calc_force(&mut self) {
        let height = self.page_height - self.paper.top_whitespace(&self.first) - self.paper.bottom_whitespace(&self.last);
        self.force = if self.rod_height >= height { f64::NEG_INFINITY } else { (height - self.rod_height - self.spring_len) / self.inverse_spring_k.max(0.1) };
    }
    fn prepend(&mut self, l: &Line) {
        if self.rod_height != 0.0 {
            self.spring_len += l.spring_length(&self.first);
        } else {
            self.last = l.clone();
        }
        self.rod_height -= self.first.full_height();
        self.rod_height += self.first.tallness;
        self.rod_height += l.full_height();
        self.inverse_spring_k += l.inverse_hooke;
        self.first = l.clone();
        self.calc_force();
    }
}

/// `Page_spacing_result`.
#[derive(Clone, Debug)]
pub(super) struct Spacing {
    /// Lines on each page (uncompressed: titles and markups count).
    pub systems_per_page: Vec<usize>,
    pub force: Vec<f64>,
    pub penalty: f64,
    pub demerits: f64,
}

impl Default for Spacing {
    fn default() -> Self {
        Spacing { systems_per_page: vec![], force: vec![], penalty: 0.0, demerits: f64::INFINITY }
    }
}

impl Spacing {
    fn page_count(&self) -> usize {
        self.systems_per_page.len()
    }
    fn average_force(&self) -> f64 {
        self.force.iter().sum::<f64>() / self.page_count() as f64
    }
}

/// `Page_spacer::solve ()`: the lines on as many pages as suit them best.
fn space_on_best_pages(lines: &[Line], paper: &Paper) -> Spacing {
    #[derive(Clone)]
    struct Node {
        demerits: f64,
        force: f64,
        penalty: f64,
        prev: Option<usize>,
    }
    let n = lines.len();
    if n == 0 {
        return Spacing::default();
    }
    let mut state: Vec<Node> = Vec::with_capacity(n);
    for line in 0..n {
        let last = line == n - 1;
        let ragged = paper.ragged || paper.ragged_last && last;
        let mut cur = Node { demerits: f64::INFINITY, force: 0.0, penalty: 0.0, prev: None };
        let mut space = PageSpacing::new(paper);
        for page_start in (0..=line).rev() {
            let prev = page_start.checked_sub(1).map(|p| state[p].clone());
            space.prepend(&lines[page_start]);
            let overfull = space.rod_height > paper.paper_height || paper.ragged && space.rod_height + space.spring_len > paper.paper_height;
            if page_start < line && overfull {
                break;
            }
            // (A ragged last page is left half empty, not balanced.)
            if last && ragged && space.force > 0.0 {
                space.force = 0.0;
            }
            let demerits = (space.force * space.force).min(BAD_SPACING) + prev.as_ref().map_or(0.0, |p| p.demerits);
            if demerits < cur.demerits || page_start == line {
                cur = Node { demerits, force: space.force, penalty: prev.as_ref().map_or(0.0, |p| p.penalty), prev: page_start.checked_sub(1) };
            }
            if page_start > 0 && lines[page_start - 1].page_break {
                break;
            }
        }
        state.push(cur);
    }
    let mut ret = Spacing { penalty: state[n - 1].penalty, demerits: 0.0, ..Default::default() };
    let mut system = Some(n - 1);
    while let Some(s) = system {
        let cur = &state[s];
        let count = cur.prev.map_or(s + 1, |p| s - p);
        ret.force.push(cur.force);
        ret.systems_per_page.push(count);
        ret.demerits += cur.force * cur.force;
        system = cur.prev;
    }
    ret.force.reverse();
    ret.systems_per_page.reverse();
    ret
}

/// `min_page_count`: the fewest pages the lines can be packed on.
fn min_page_count(lines: &[Line], paper: &Paper) -> usize {
    if lines.is_empty() {
        return 1;
    }
    let mut ret = 1;
    let mut page_starter = 0;
    let (mut rod, mut spring) = (0.0f64, 0.0f64);
    let mut page_height = paper.page_height - paper.top_whitespace(&lines[0]);
    for i in 0..lines.len() {
        let cur = &lines[i];
        let prev = i.checked_sub(1).map(|p| &lines[p]);
        let ext = if rod > 0.0 { cur.tallness } else { cur.full_height() };
        let spring_len = prev.map_or(0.0, |p| p.spring_length(cur));
        let next_rod = rod + ext;
        let next_spring = spring + spring_len;
        let next_height = next_rod + if paper.ragged { next_spring } else { 0.0 } + paper.bottom_whitespace(cur);
        if next_height > page_height && rod > 0.0 || prev.is_some_and(|p| p.page_break) {
            rod = cur.full_height();
            spring = 0.0;
            page_starter = i;
            page_height = paper.page_height - paper.top_whitespace(cur);
            ret += 1;
        } else {
            rod = next_rod;
            spring = next_spring;
        }
    }
    // (The last page: a system more may not fit once it is known to be
    // the last.)
    let h = paper.page_height - paper.top_whitespace(&lines[page_starter]) - paper.bottom_whitespace(lines.last().unwrap());
    if rod > h && rod > lines.last().unwrap().full_height() {
        ret += 1;
    }
    ret
}

/// `finalize_spacing_result`: the demerits of a page spacing, its lines'
/// forces squared and ten times its pages'.
fn finalize(mut res: Spacing, uncompressed: &[Line], paper: &Paper) -> Spacing {
    if res.force.is_empty() {
        return res;
    }
    let line_force: f64 = uncompressed.iter().map(|l| l.force * l.force).sum();
    let mut page_demerits = res.penalty;
    let start = if paper.ragged { res.force.len() - 1 } else { 0 };
    let end = res.force.len() - usize::from(paper.ragged_last);
    for f in &res.force[start.min(end)..end] {
        page_demerits += (f * f).min(BAD_SPACING);
    }
    res.demerits = line_force + page_demerits * PAGE_SPACING_WEIGHT;
    res
}

/// A configuration's lines, uncompressed (to count) and compressed (to
/// space).
pub(super) struct Config {
    pub lines: Vec<Line>,
    compressed: Vec<Line>,
}

impl Config {
    pub(super) fn new(lines: Vec<Line>) -> Self {
        let compressed = compress(&lines);
        Config { lines, compressed }
    }
    /// Map a compressed solution back onto the lines (`uncompress_solution`).
    fn uncompress(&self, mut res: Spacing) -> Spacing {
        let mut k = 0;
        for c in res.systems_per_page.iter_mut() {
            let n: usize = self.compressed[k..k + *c].iter().map(|l| l.compressed).sum();
            k += *c;
            *c = n;
        }
        res
    }
    fn best_pages(&self, paper: &Paper) -> Spacing {
        let res = space_on_best_pages(&self.compressed, paper);
        finalize(self.uncompress(res), &self.lines, paper)
    }
}

/// `Optimal_page_breaking::solve`: of the line breakings with each number
/// of systems, the one whose page spacing has the least demerits.
///
/// `chunks` are the movement's parts between forced page breaks (each
/// with its line-breaking table); `lines(division)` gives the lines of
/// the systems that taking each chunk's breaking into that many lines
/// makes (with markups, titles and forced page breaks), and is called
/// for every configuration tried. Returns the division and the lines on
/// each page (uncompressed).
pub(super) fn solve(chunks: &[Constrained], paper: &Paper, lines: &mut dyn FnMut(&[usize]) -> Config) -> (Vec<usize>, Vec<usize>) {
    let ideal: Vec<usize> = chunks.iter().map(Constrained::ideal_count).collect();
    let mins: Vec<usize> = chunks.iter().map(Constrained::min_count).collect();
    let maxs: Vec<usize> = chunks.iter().map(Constrained::max_count).collect();
    let ideal_sys: usize = ideal.iter().sum();
    let max_sys: usize = maxs.iter().sum();
    let mut try_div = |div: &[usize]| -> Spacing {
        let cfg = lines(div);
        let r = cfg.best_pages(paper);
        crate::trace!("PAGES {} {:.6} {:?} {}", div.iter().sum::<usize>(), r.demerits, div, r.systems_per_page.iter().zip(&r.force).map(|(s, f)| format!("{s}:{f:.6}")).collect::<Vec<_>>().join(" "));
        r
    };
    let mut best = try_div(&ideal);
    let mut best_div = ideal.clone();
    let page_count = best.page_count();
    let mut min_sys = 1usize;
    if page_count > 0 {
        let mut m = ideal_sys as i64 - best.systems_per_page[page_count - 1] as i64;
        if page_count > 1 && best.systems_per_page[page_count - 2] > 1 {
            m -= best.systems_per_page[page_count - 2] as i64;
        }
        min_sys = if m <= 0 { 1 } else { m as usize };
    }
    // Configurations of `count` systems in all, each chunk's count within
    // its bounds, the five of least line demerits.
    let configs = |count: usize, lower: &[usize], upper: &[usize]| -> Vec<Vec<usize>> {
        let mut out = Vec::new();
        divisions(count, lower, upper, &mut Vec::new(), &mut out);
        if out.len() > 5 {
            let dem = |d: &Vec<usize>| d.iter().zip(chunks).map(|(&k, c)| c.line_demerits(k)).sum::<f64>();
            out.sort_by(|x, y| dem(x).total_cmp(&dem(y)));
            out.truncate(5);
        }
        out
    };
    // Fewer systems than the ideal.
    let mut bound = ideal.clone();
    let mut sys = ideal_sys + 1;
    while sys > min_sys {
        sys -= 1;
        let mut best_here = Spacing::default();
        for div in configs(sys, &mins, &bound) {
            let cur = try_div(&div);
            if cur.demerits < best_here.demerits {
                best_here = cur;
                bound = div;
            }
        }
        if best_here.demerits < best.demerits {
            best = best_here.clone();
            best_div = bound.clone();
        }
        if best_here.page_count() < page_count && best_here.average_force() > 0.0 {
            break;
        }
        if best_here.demerits >= BAD_SPACING {
            break;
        }
    }
    // More.
    let mut bound = ideal.clone();
    for sys in ideal_sys + 1..=max_sys {
        let mut best_here = f64::INFINITY;
        for div in configs(sys, &bound, &maxs) {
            let cfg = lines(&div);
            if min_page_count(&cfg.compressed, paper) > page_count {
                continue;
            }
            let cur = cfg.best_pages(paper);
            crate::trace!("PAGES {} {:.6} {:?} {}", sys, cur.demerits, div, cur.systems_per_page.iter().zip(&cur.force).map(|(s, f)| format!("{s}:{f:.6}")).collect::<Vec<_>>().join(" "));
            if cur.demerits < best.demerits {
                best = cur.clone();
                best_div = div.clone();
            }
            if cur.demerits < best_here {
                best_here = cur.demerits;
                bound = div;
            }
        }
        if best_here >= BAD_SPACING {
            break;
        }
    }
    crate::trace!("PICK {} {:.6} {:?}", best_div.iter().sum::<usize>(), best.demerits, best.systems_per_page);
    (best_div, best.systems_per_page)
}

/// `line_divisions_rec`: every way to share `count` systems among the
/// chunks within their bounds.
fn divisions(count: usize, lo: &[usize], hi: &[usize], cur: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    let i = cur.len();
    let others_min: usize = lo[i + 1..].iter().sum();
    let others_max: usize = hi[i + 1..].iter().sum::<usize>().min(count);
    if count < others_min {
        return;
    }
    let real_min = lo[i].max(count - others_max);
    let real_max = hi[i].min(count - others_min);
    for k in real_min..=real_max {
        cur.push(k);
        if i + 1 == lo.len() {
            out.push(cur.clone());
        } else {
            divisions(count - k, lo, hi, cur, out);
        }
        cur.pop();
    }
}

/// Lines on pages for one fixed set of systems (bars per system set by
/// hand): `space_systems_on_best_pages`.
pub(super) fn pages_of(cfg: &Config, paper: &Paper) -> Vec<usize> {
    cfg.best_pages(paper).systems_per_page
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper(h: f64) -> Paper {
        Paper { page_height: h, paper_height: h, ragged: false, ragged_last: true }
    }
    fn sys(h: f64) -> Line {
        Line::system((-h, 0.0), (-h, 0.0), 0.0, 1.0)
    }

    #[test]
    fn systems_fill_pages_evenly() {
        // Six systems of 10 that fit four to a page: 3 + 3 beats 4 + 2
        // (the last page ragged, the first's force counts).
        let cfg = Config::new((0..6).map(|_| sys(10.0)).collect());
        let p = pages_of(&cfg, &paper(70.0));
        assert_eq!(p.iter().sum::<usize>(), 6);
        assert_eq!(p.len(), 2);
    }

    #[test]
    fn forced_page_break() {
        let mut lines: Vec<Line> = (0..3).map(|_| sys(5.0)).collect();
        lines[0].page_break = true;
        let p = pages_of(&Config::new(lines), &paper(200.0));
        assert_eq!(p, vec![1, 2]);
    }

    #[test]
    fn title_stays_with_first_system() {
        let mut title = Line::markup((-10.0, 0.0), true);
        title.no_page_break = true;
        let lines = vec![title, sys(10.0), sys(10.0)];
        let p = pages_of(&Config::new(lines), &paper(25.0));
        assert_eq!(p, vec![2, 1]);
    }

    #[test]
    fn divisions_share_systems() {
        let mut out = Vec::new();
        divisions(4, &[1, 1], &[3, 3], &mut Vec::new(), &mut out);
        assert_eq!(out, vec![vec![1, 3], vec![2, 2], vec![3, 1]]);
    }
}
