//! Engraving off the interface's thread: an edit never waits for the
//! pages. The newest job replaces any not yet started; the pages on screen
//! stay until the new ones are ready.

use super::*;
use std::sync::{Arc, Condvar, Mutex};

/// What to engrave: the music as it stands, and how it is shown.
pub(crate) struct Job {
    pub(crate) revision: u64,
    pub(crate) project: Arc<Project>,
    pub(crate) movement: usize,
    pub(crate) view: View,
    pub(crate) all_movements: bool,
    pub(crate) part: Option<corinzia_model::Id>,
    pub(crate) transposed: bool,
}

impl Job {
    /// What decides which pages are shown (not their music): while it is
    /// the same, the old pages can stand in for the new for a moment.
    pub(crate) fn key(&self) -> (usize, View, bool, Option<corinzia_model::Id>, bool) {
        (self.movement, self.view, self.all_movements, self.part, self.transposed)
    }
}

/// Engraved pages, and which lane and movement each staff and page shows.
pub(crate) struct Engraved {
    pub(crate) revision: u64,
    pub(crate) key: (usize, View, bool, Option<corinzia_model::Id>, bool),
    pub(crate) pages: Vec<DisplayList>,
    pub(crate) staff_lanes: Vec<usize>,
    pub(crate) page_movements: Vec<usize>,
    pub(crate) ms: f64,
}

/// Engraves a job (on any thread).
pub(crate) fn engrave(job: &Job) -> Engraved {
        let t = Instant::now();
        // A part: the player's staves, as written, with multi-bar rests.
        let m = &job.project.movements[job.movement];
        let part = job.part.filter(|p| m.lanes.iter().any(|l| l.player == *p));
        let project = &*job.project;
        let score_of = |mi: usize| {
            let m = &project.movements[mi];
            match part {
                Some(p) => {
                    let s = corinzia_perform::part_score(project, m, p);
                    let lanes = (0..m.lanes.len()).filter(|&li| m.lanes[li].player == p).collect();
                    ((s, lanes), files::page_setup(&project.part_layout, true))
                }
                None => {
                    let mut s = corinzia_perform::score_as(project, m, job.transposed);
                    let lanes = if project.layout.condense { corinzia_model::notation::condense(&mut s) } else { (0..s.parts.len()).collect() };
                    ((s, lanes), files::page_setup(&project.layout, false))
                }
            }
        };
        let ((score, lanes), (opt, spec)) = score_of(job.movement);
        let staff_lanes = lanes;
        let mut page_movements = Vec::new();
        let pages = match job.view {
            // Every movement, as printed: each from a new page, the work's
            // header on the first, page numbers running on.
            View::Page if job.all_movements => {
                let mut pages = Vec::new();
                for mi in 0..project.movements.len() {
                    if part.is_some_and(|p| !project.movements[mi].lanes.iter().any(|l| l.player == p)) {
                        continue;
                    }
                    let ((mut score, _), (opt, spec)) = score_of(mi);
                    if mi > 0 {
                        for t in [&mut score.work_title, &mut score.composer, &mut score.subtitle, &mut score.lyricist, &mut score.arranger, &mut score.copyright] {
                            t.clear();
                        }
                    }
                    let spec = corinzia_layout::PageSpec { first_page: pages.len() + 1, ..spec };
                    let these = layout_pages(&score, &opt, &spec);
                    page_movements.extend(std::iter::repeat_n(mi, these.len()));
                    pages.extend(these);
                }
                pages
            }
            View::Page => layout_pages(&score, &opt, &spec),
            View::Panorama => {
                // Names as on the first page: centred in the first system's
                // indent where they fit.
                let opt = corinzia_layout::Options { indent: corinzia_layout::first_system_indent(&spec), ..opt.clone() };
                let l = layout_line(&score, &opt);
                // A panorama strip: as tall and wide as everything on it
                // (marks high above or far below the staves included), with
                // a margin all round.
                let font = corinzia_layout::font::Font::bravura();
                let (mut x0, mut y0, mut x1, mut y1) = (0.0f32, 0.0f32, l.width, l.height);
                for it in l.items.iter().chain(&l.signposts) {
                    let r = it.bounds(font);
                    if r.iter().all(|v| v.is_finite()) {
                        (x0, y0, x1, y1) = (x0.min(r[0]), y0.min(r[1]), x1.max(r[2]), y1.max(r[3]));
                    }
                }
                for p in &l.pictures {
                    (x0, y0, x1, y1) = (x0.min(p.rect[0]), y0.min(p.rect[1]), x1.max(p.rect[2]), y1.max(p.rect[3]));
                }
                let pad = 3.0;
                let (dx, dy) = (pad - x0.min(0.0), pad - y0);
                let l = DisplayList {
                    space_pt: l.space_pt,
                    width: x1 - x0.min(0.0) + 2.0 * pad,
                    height: y1 - y0 + 2.0 * pad,
                    items: l.items.into_iter().map(|i| i.translated(dx, dy)).collect(),
                    signposts: l.signposts.into_iter().map(|i| i.translated(dx, dy)).collect(),
                    staves: l
                        .staves
                        .into_iter()
                        .map(|mut s| {
                            s.top += dy;
                            s.left += dx;
                            s.right += dx;
                            s
                        })
                        .collect(),
                    columns: l
                        .columns
                        .into_iter()
                        .map(|mut c| {
                            c.x += dx;
                            c
                        })
                        .collect(),
                    barlines: l
                        .barlines
                        .into_iter()
                        .map(|mut c| {
                            c.x += dx;
                            c
                        })
                        .collect(),
                    pictures: l.pictures.into_iter().map(|p| p.translated(dx, dy)).collect(),
                    text_font: l.text_font,
                    headers: l.headers.into_iter().map(|h| h.translated(dx, dy)).collect(),
                };
                vec![l]
            }
        };
        Engraved { revision: job.revision, key: job.key(), pages, staff_lanes, page_movements, ms: t.elapsed().as_secs_f64() * 1000.0 }
}

#[derive(Default)]
struct Slot {
    job: Option<Job>,
    done: Option<Engraved>,
}

/// The engraving thread: one job at a time, the newest waiting.
pub(crate) struct Worker {
    slot: Arc<(Mutex<Slot>, Condvar)>,
}

impl Worker {
    pub(crate) fn start() -> Worker {
        let slot: Arc<(Mutex<Slot>, Condvar)> = Default::default();
        let s = slot.clone();
        let _ = std::thread::Builder::new().name("engraver".into()).spawn(move || loop {
            let job = {
                let mut g = s.0.lock().unwrap();
                loop {
                    if Arc::strong_count(&s) == 1 {
                        return; // the app is gone
                    }
                    if let Some(j) = g.job.take() {
                        break j;
                    }
                    g = s.1.wait_timeout(g, std::time::Duration::from_millis(500)).unwrap().0;
                }
            };
            let out = engrave(&job);
            let mut g = s.0.lock().unwrap();
            // (Only ever newer than what is waiting.)
            if g.done.as_ref().is_none_or(|d| d.revision <= out.revision) {
                g.done = Some(out);
            }
        });
        Worker { slot }
    }

    /// Asks for pages; a job not yet started is dropped for this one.
    pub(crate) fn submit(&self, job: Job) {
        self.slot.0.lock().unwrap().job = Some(job);
        self.slot.1.notify_one();
    }

    /// Pages engraved since the last call.
    pub(crate) fn take(&self) -> Option<Engraved> {
        self.slot.0.lock().unwrap().done.take()
    }
}
