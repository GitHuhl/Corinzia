//! The arrange view (Mix tab): one lane per DAW track over time, notes as
//! blocks placed by pitch within the lane (a mini piano roll), a bar ruler
//! that locates the playhead, selection shared with the score.

use corinzia_audio::media::AudioData;
use corinzia_audio::snapshot::Section;
use corinzia_model::{Id, Project};
use std::sync::Arc;
use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

pub const RULER: f32 = 24.0;
/// The track headers' width to start with (it can be dragged).
pub const HEADER: f32 = 150.0;
/// Track heights and header widths allowed.
pub const LANE_HEIGHTS: (f32, f32) = (28.0, 240.0);
pub const HEADER_WIDTHS: (f32, f32) = (90.0, 420.0);

#[derive(Clone, Debug, Default)]
pub struct Lane {
    pub track: Id,
    pub name: String,
    /// An audio track's lane: clips, no notes.
    pub audio: bool,
    pub color: Color,
    pub folder: String,
    /// A bus's or the master's lane (automation only).
    pub mixer: bool,
    pub min_key: i32,
    pub max_key: i32,
}

#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub lane: usize,
    pub start_q: f64,
    pub length_q: f64,
    pub key: i32,
    pub element: Id,
}

/// A row of the arrange view: a folder's header, or a track's lane.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Folder { name: String, collapsed: bool, tracks: usize },
    Lane(usize),
}

#[derive(Clone, Debug, Default)]
pub struct Content {
    pub lanes: Vec<Lane>,
    /// The rows shown, top to bottom, and each lane's row (none: folded away).
    pub rows: Vec<Row>,
    pub row_of: Vec<Option<usize>>,
    pub blocks: Vec<Block>,
    pub bars: Vec<f64>, // bar line quarters, with the final barline
    /// The beats (quarters), bar lines among them.
    pub beats: Vec<f64>,
    /// Each lane's notes gathered into items: (lane, from, to) in quarters,
    /// whole bars, a bar or more of rest between two.
    pub items: Vec<(usize, f64, f64)>,
    pub length_q: f64,
}

/// The current movement's notes, per track that sounds them.
pub fn content(project: &Project, movement: usize) -> Content {
    let mut c = Content { lanes: project.tracks.iter().map(|t| Lane { track: t.id, name: t.name.clone(), audio: t.audio, color: crate::mix::track_color(project, t.id), folder: t.folder.clone(), mixer: false, min_key: i32::MAX, max_key: i32::MIN }).collect(), ..Default::default() };
    let Some(m) = project.movements.get(movement) else { return c };
    let q = |f: corinzia_score::Frac| f.num as f64 * 4.0 / f.den as f64;
    for lane in &m.lanes {
        for v in &lane.voices {
            for e in v.events.iter().filter(|e| !e.is_rest()) {
                let Some(track) = lane.instrument_at(e.start).and_then(|i| project.instrument(i)).and_then(|i| i.track) else { continue };
                let Some(li) = c.lanes.iter().position(|l| l.track == track) else { continue };
                for h in &e.heads {
                    let key = h.pitch.midi_key();
                    c.lanes[li].min_key = c.lanes[li].min_key.min(key);
                    c.lanes[li].max_key = c.lanes[li].max_key.max(key);
                    c.blocks.push(Block { lane: li, start_q: q(e.start), length_q: q(e.duration), key, element: h.id });
                }
            }
        }
    }
    for l in c.lanes.iter_mut() {
        if l.min_key > l.max_key {
            (l.min_key, l.max_key) = (60, 72);
        }
        // At least an octave of room, centred.
        let pad = (12 - (l.max_key - l.min_key)).max(0);
        l.min_key -= pad / 2 + 1;
        l.max_key += pad - pad / 2 + 1;
    }
    // Buses and the master last, for their automation.
    let grey = Color::from_rgb(0.55, 0.57, 0.62);
    for (id, name) in project.buses.iter().map(|b| (b.id, b.name.clone())).chain(std::iter::once((crate::editor::MASTER, "Master".to_string()))) {
        c.lanes.push(Lane { track: id, name, audio: false, color: grey, folder: BUSES.into(), mixer: true, min_key: 60, max_key: 72 });
    }
    c.bars = corinzia_edit::bar_starts(m).into_iter().map(q).collect();
    c.length_q = q(m.length);
    c.bars.push(c.length_q);
    for w in c.bars.windows(2) {
        let unit = corinzia_perform::follow::beat_unit(m, w[0]);
        let mut b = w[0];
        while b < w[1] - 1e-9 {
            c.beats.push(b);
            b += unit;
        }
    }
    c.items = note_items(&c);
    c
}

/// The notes of each lane as items: from the bar of a note to the end of
/// the bar of the last one before a whole bar's rest.
fn note_items(c: &Content) -> Vec<(usize, f64, f64)> {
    let bar_of = |q: f64| c.bars.partition_point(|&b| b <= q + 1e-9).saturating_sub(1);
    let mut out = Vec::new();
    for lane in 0..c.lanes.len() {
        let mut spans: Vec<(usize, usize)> = c.blocks.iter().filter(|b| b.lane == lane).map(|b| (bar_of(b.start_q), bar_of((b.start_q + b.length_q - 1e-6).max(b.start_q)))).collect();
        spans.sort();
        let mut cur: Option<(usize, usize)> = None;
        for (a, b) in spans {
            cur = match cur {
                Some((x, y)) if a <= y + 1 => Some((x, y.max(b))),
                Some((x, y)) => {
                    out.push((lane, c.bars[x], c.bars.get(y + 1).copied().unwrap_or(c.length_q)));
                    Some((a, b))
                }
                None => Some((a, b)),
            };
        }
        if let Some((x, y)) = cur {
            out.push((lane, c.bars[x], c.bars.get(y + 1).copied().unwrap_or(c.length_q)));
        }
    }
    out
}

/// The folder buses' and the master's lanes are shown in.
pub const BUSES: &str = "Buses";

/// Brings the lanes' names, colours and folders up to date and lays out
/// the rows: a folder's tracks together under its header (where the first
/// of them is), folded away when `collapsed` names it.
pub fn layout_rows(c: &mut Content, project: &Project, collapsed: &std::collections::HashSet<String>) {
    for l in c.lanes.iter_mut() {
        if let Some(t) = project.track(l.track).filter(|_| !l.mixer) {
            l.name = t.name.clone();
            l.folder = t.folder.clone();
            l.color = crate::mix::track_color(project, t.id);
        } else if let Some(b) = project.bus(l.track) {
            l.name = b.name.clone();
        }
    }
    c.rows.clear();
    c.row_of = vec![None; c.lanes.len()];
    let mut done: Vec<&str> = Vec::new();
    for (i, l) in c.lanes.iter().enumerate() {
        if l.folder.is_empty() {
            c.row_of[i] = Some(c.rows.len());
            c.rows.push(Row::Lane(i));
            continue;
        }
        if done.contains(&l.folder.as_str()) {
            continue;
        }
        done.push(&l.folder);
        let members: Vec<usize> = (0..c.lanes.len()).filter(|&j| c.lanes[j].folder == l.folder).collect();
        let shut = collapsed.contains(&l.folder);
        c.rows.push(Row::Folder { name: l.folder.clone(), collapsed: shut, tracks: members.len() });
        if !shut {
            for j in members {
                c.row_of[j] = Some(c.rows.len());
                c.rows.push(Row::Lane(j));
            }
        }
    }
}

// ---------------------------------------------------------------- clips --

/// Seconds after a movement's start, as written quarters of the movement
/// (the first pass through repeats; past the end, at the last tempo).
pub fn quarter_of(sec: Option<&Section>, seconds: f64) -> f64 {
    let Some(sec) = sec else { return seconds * 2.0 };
    let (perf_end, written_end) = ends(sec);
    let p = sec.tempo.quarter_at(seconds.max(0.0));
    if p >= perf_end {
        return written_end + (p - perf_end);
    }
    sec.written_quarter(p)
}

/// Written quarters of a movement -> seconds after its start.
pub fn seconds_of(sec: Option<&Section>, q: f64) -> f64 {
    let Some(sec) = sec else { return q / 2.0 };
    let (perf_end, written_end) = ends(sec);
    let p = if q >= written_end { perf_end + (q - written_end) } else { sec.performed_from_written(q.max(0.0)) };
    sec.tempo.seconds_at(p)
}

fn ends(sec: &Section) -> (f64, f64) {
    let perf = sec.spans.last().map(|s| s.performed_q + s.length_q).unwrap_or(0.0);
    let written = sec.spans.iter().map(|s| s.written_q + s.length_q).fold(0.0, f64::max);
    (perf, written)
}

/// A clip as drawn on its lane.
#[derive(Clone, Debug)]
pub struct ClipBlock {
    pub lane: usize,
    pub track: Id,
    pub clip: Id,
    pub name: String,
    pub start_q: f64,
    pub end_q: f64,
    /// Where the fade in ends and the fade out starts.
    pub fade_in_q: f64,
    pub fade_out_q: f64,
    pub in_shape: corinzia_model::FadeShape,
    pub out_shape: corinzia_model::FadeShape,
    pub gain_db: f64,
    pub muted: bool,
    /// The sound (once decoded) and the part of it played, in seconds.
    pub data: Option<Arc<AudioData>>,
    pub offset: f64,
    pub length: f64,
    /// Its stretch markers, and where each is (quarters; none when
    /// outside the part played).
    pub warp: Vec<corinzia_model::WarpMarker>,
    pub markers_q: Vec<Option<f64>>,
}

/// A clip's length in seconds: as set, or the rest of its file.
pub fn clip_length(c: &corinzia_model::AudioClip, data: Option<&AudioData>) -> f64 {
    let file = data.map(|d| (c.played_length(d.seconds()) - c.offset).max(0.0));
    match (c.length > 0.0, file) {
        (true, Some(f)) => c.length.min(f),
        (true, None) => c.length,
        (false, f) => f.unwrap_or(4.0), // not decoded yet: a placeholder
    }
}

/// The current movement's clips, per audio track.
pub fn clips(project: &Project, movement: usize, sec: Option<&Section>, media: &corinzia_audio::media::Media) -> Vec<ClipBlock> {
    let Some(m) = project.movements.get(movement) else { return vec![] };
    let mut out = Vec::new();
    for (lane, t) in project.tracks.iter().enumerate().filter(|(_, t)| t.audio) {
        for c in t.clips.iter().filter(|c| c.movement == m.id) {
            let data = media.loaded(&c.file);
            let length = clip_length(c, data.as_deref());
            let q = |s: f64| quarter_of(sec, s);
            out.push(ClipBlock {
                lane,
                track: t.id,
                clip: c.id,
                name: c.name.clone(),
                start_q: q(c.at),
                end_q: q(c.at + length),
                fade_in_q: q(c.at + c.fade_in.min(length)),
                fade_out_q: q(c.at + length - c.fade_out.min(length)),
                in_shape: c.fade_in_shape,
                out_shape: c.fade_out_shape,
                gain_db: c.gain_db,
                muted: c.mute,
                data,
                offset: c.offset,
                length,
                warp: c.warp.clone(),
                markers_q: c.warp.iter().map(|m| (m.played >= c.offset && m.played <= c.offset + length).then(|| q(c.at + m.played - c.offset))).collect(),
            });
        }
    }
    // Overlapping clips on a lane crossfade (as they play: see
    // `corinzia_audio::snapshot::crossfade`).
    out.sort_by(|a, b| (a.lane, a.start_q).partial_cmp(&(b.lane, b.start_q)).unwrap_or(std::cmp::Ordering::Equal));
    for i in 0..out.len() {
        for j in i + 1..out.len() {
            if out[j].lane != out[i].lane || out[j].start_q >= out[i].end_q {
                break;
            }
            if out[j].end_q <= out[i].end_q || out[i].muted || out[j].muted {
                continue;
            }
            let (a, b) = (out[j].start_q, out[i].end_q);
            if out[i].fade_out_q > a {
                (out[i].fade_out_q, out[i].out_shape) = (a, corinzia_model::FadeShape::EqualPower);
            }
            if out[j].fade_in_q < b {
                (out[j].fade_in_q, out[j].in_shape) = (b, corinzia_model::FadeShape::EqualPower);
            }
        }
    }
    out
}

/// Where a clip's gain line sits in its block (0 at the bottom, 1 at the
/// top): the faders' law, so 0 dB is three quarters up.
pub fn gain_pos(db: f64) -> f32 {
    crate::fader::db_to_pos(db) as f32
}

/// What a drag on a clip changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipEdit {
    Move,
    TrimStart,
    TrimEnd,
    FadeIn,
    FadeOut,
    /// The gain line, dragged up or down.
    Gain,
    /// A stretch marker (its index), dragged along: the sound before and
    /// after it stretches to follow.
    Marker(usize),
}

#[derive(Debug, Clone)]
pub enum ArrangeEvent {
    Select(Option<Id>),
    Locate(f64), // quarters
    Scroll(f32),
    Zoom(f32),
    /// Zoom along time keeping the beat under `x` (pixels from the view's
    /// left edge) where it is.
    ZoomAt { factor: f32, x: f32 },
    /// A double-click below the last track: a new (audio) track.
    AddTrack,
    /// Automation in a lane: a new point, a point dragged, a point deleted,
    /// the drag over.
    AutoAdd { lane: usize, q: f64, value: f64 },
    AutoMove { lane: usize, index: usize, q: f64, value: f64 },
    AutoDelete { lane: usize, index: usize },
    /// Shift+click on a point: it holds to the next one (a step), or not.
    AutoHold { lane: usize, index: usize },
    AutoRelease,
    /// A clip pressed (selected; `copy`: Ctrl held, a copy is dragged),
    /// dragged (`q`: the new start, edge or fade point, in quarters), let go.
    ClipPress { track: Id, clip: Id, copy: bool },
    ClipDrag { edit: ClipEdit, q: f64 },
    ClipRelease,
    /// Alt+click on a clip: split it there (`q`: quarters, on the beat
    /// unless Shift is held too).
    ClipSplit { track: Id, clip: Id, q: f64 },
    /// A double-click on a clip: a stretch marker there (`q`: quarters);
    /// Alt+click on a marker: it goes.
    MarkerAdd { track: Id, clip: Id, q: f64 },
    MarkerDelete { track: Id, clip: Id, index: usize },
    /// A double-click on a track's lane: its piano roll (only with the
    /// `piano-roll` feature).
    OpenRoll(Id),
    /// Shift+drag along the ruler: the cycle over [from, to) (quarters).
    Cycle { from: f64, to: f64 },
    /// A folder's header clicked: fold it away, or open it.
    ToggleFolder(String),
    /// Scrolled up or down (pixels).
    ScrollY(f32),
    /// A track's mute or solo button in its header.
    Mute(Id),
    Solo(Id),
    /// The tracks' height (a lane's bottom edge dragged, or Alt+wheel), the
    /// headers' width (their edge dragged); then the drag let go.
    LaneHeight(f32),
    HeaderWidth(f32),
    LayoutDone,
}

/// A lane's automation as shown: what it drives, its range, its points
/// (quarters, value).
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub label: String,
    pub min: f64,
    pub max: f64,
    pub points: Vec<(f64, f64)>,
    /// Per point: it holds its value to the next (a step).
    pub holds: Vec<bool>,
}

/// The canvas's own state: modifiers held, and the point being dragged.
#[derive(Default)]
pub struct State {
    mods: iced::keyboard::Modifiers,
    drag: Option<(usize, usize)>,
    /// A clip being dragged: what changes, and the pointer's distance in
    /// quarters from the clip's start when pressed (for moves).
    clip_drag: Option<(ClipEdit, f64)>,
    /// Shift+drag along the ruler: where it started (quarters).
    cycle_from: Option<f64>,
    /// The last click on a lane (for double-clicks).
    last_click: Option<(std::time::Instant, usize)>,
    /// The last click on a clip (for double-clicks).
    last_clip: Option<(std::time::Instant, Id)>,
    /// Resizing: the lanes from a row's bottom edge (the row, the height
    /// and the y where the drag began), or the headers.
    resize_lanes: Option<(usize, f32, f32)>,
    resize_header: bool,
    /// The last click below the tracks (for double-clicks).
    last_empty: Option<std::time::Instant>,
}

#[derive(Clone)]
pub struct ArrangeView<'a> {
    pub content: &'a Content,
    pub pixels_per_quarter: f32,
    pub scroll_x: f32,
    /// Scrolled down this far (pixels), and the headers' width.
    pub scroll_y: f32,
    pub header: f32,
    pub lane_height: f32,
    pub selected: &'a std::collections::HashSet<u64>,
    pub playhead: Option<f64>,
    /// Where playback starts (the caret, quarters), shown while stopped.
    pub cursor: Option<f64>,
    pub cache: &'a canvas::Cache,
    /// The lanes' drawing, made at the scroll `anchor` a `margin` wider
    /// each side and moved as the view scrolls.
    pub body: &'a canvas::Cache,
    pub anchor: f32,
    pub margin: f32,
    /// Per lane: its automation, when shown (clicks there edit it).
    pub curves: &'a [Option<Curve>],
    pub clips: &'a [ClipBlock],
    pub selected_clip: Option<Id>,
    /// The cycle on this movement (quarters) and whether it is on.
    pub cycle: Option<(f64, f64, bool)>,
    /// Per lane: (muted, soloed), for the headers' buttons.
    pub mute_solo: Vec<(bool, bool)>,
    /// Files dragged over from a file manager: where they would land (the
    /// lane, or none: a new track; quarters).
    pub drop_at: Option<(Option<usize>, f64)>,
    /// The track (or bus) selected in the mixer: its header lit.
    pub selected_track: Option<Id>,
    /// Per lane: its level (left, right peak), for the headers' meters.
    pub levels: Vec<(f32, f32)>,
}

const PALETTE: [Color; 6] = [
    Color::from_rgb(0.25, 0.47, 0.85),
    Color::from_rgb(0.85, 0.45, 0.20),
    Color::from_rgb(0.30, 0.65, 0.40),
    Color::from_rgb(0.65, 0.35, 0.75),
    Color::from_rgb(0.80, 0.30, 0.40),
    Color::from_rgb(0.20, 0.65, 0.70),
];

impl ArrangeView<'_> {
    fn x(&self, q: f64) -> f32 {
        self.header + q as f32 * self.pixels_per_quarter - self.scroll_x
    }
    fn quarter_at(&self, x: f32) -> f64 {
        ((x - self.header + self.scroll_x) / self.pixels_per_quarter).max(0.0) as f64
    }
    /// The top of a lane's row; folded away: far above the view.
    fn lane_y(&self, lane: usize) -> f32 {
        match self.content.row_of.get(lane).copied().flatten() {
            Some(r) => self.row_y(r),
            None => -1.0e6,
        }
    }
    /// The top of the row shown `r`th (under the ruler when scrolled away).
    fn row_y(&self, r: usize) -> f32 {
        RULER + r as f32 * self.lane_height - self.scroll_y
    }
    fn row_index_at(&self, y: f32) -> Option<usize> {
        if y < RULER {
            return None;
        }
        let i = ((y - RULER + self.scroll_y) / self.lane_height).floor();
        (i >= 0.0 && (i as usize) < self.content.rows.len()).then_some(i as usize)
    }
    fn row_at(&self, y: f32) -> Option<&Row> {
        self.content.rows.get(self.row_index_at(y)?)
    }
    /// The row whose bottom edge is at y (in the headers: a lane resize).
    fn edge_at(&self, x: f32, y: f32) -> Option<usize> {
        if x > self.header || y < RULER {
            return None;
        }
        (0..self.content.rows.len()).find(|&r| (self.row_y(r) + self.lane_height - y).abs() < 4.0)
    }
    /// A lane's mute and solo buttons (in its header, at the right).
    fn ms_buttons(&self, lane: usize) -> Option<(Rectangle, Rectangle)> {
        let l = self.content.lanes.get(lane)?;
        if l.mixer || self.header < 120.0 {
            return None;
        }
        let y = self.lane_y(lane) + 5.0;
        let s = Rectangle::new(Point::new(self.header - 24.0, y), Size::new(18.0, 16.0));
        let m = Rectangle::new(Point::new(self.header - 45.0, y), Size::new(18.0, 16.0));
        Some((m, s))
    }
    fn on_header_edge(&self, x: f32, y: f32) -> bool {
        y >= RULER && (x - self.header).abs() < 4.0
    }
    /// A lane's curve area: (top, height).
    fn curve_band(&self, lane: usize) -> (f32, f32) {
        (self.lane_y(lane) + 6.0, self.lane_height - 12.0)
    }
    fn curve_y(&self, lane: usize, c: &Curve, v: f64) -> f32 {
        let (top, h) = self.curve_band(lane);
        let k = if c.max > c.min { ((v - c.min) / (c.max - c.min)).clamp(0.0, 1.0) } else { 0.5 };
        top + (1.0 - k as f32) * h
    }
    fn curve_value(&self, lane: usize, c: &Curve, y: f32) -> f64 {
        let (top, h) = self.curve_band(lane);
        let k = (1.0 - ((y - top) / h.max(1.0))).clamp(0.0, 1.0) as f64;
        c.min + k * (c.max - c.min)
    }
    /// A position snapped to the sixteenth of a quarter.
    fn snapped(&self, x: f32) -> f64 {
        (self.quarter_at(x) * 16.0).round() / 16.0
    }
    fn lane_at(&self, y: f32) -> Option<usize> {
        match self.row_at(y)? {
            Row::Lane(l) => Some(*l),
            Row::Folder { .. } => None,
        }
    }
    /// The point of a lane's curve under (x, y), if any.
    fn point_at(&self, lane: usize, c: &Curve, p: Point) -> Option<usize> {
        c.points.iter().position(|&(q, v)| (self.x(q) - p.x).abs() < 7.0 && (self.curve_y(lane, c, v) - p.y).abs() < 7.0)
    }

    /// The y of a clip's gain line.
    fn gain_y(&self, c: &ClipBlock) -> f32 {
        let r = self.clip_rect(c);
        r.y + r.height - gain_pos(c.gain_db) * r.height
    }

    pub fn clip_rect(&self, c: &ClipBlock) -> Rectangle {
        let y = self.lane_y(c.lane) + 3.0;
        Rectangle::new(Point::new(self.x(c.start_q), y), Size::new(((c.end_q - c.start_q) as f32 * self.pixels_per_quarter).max(4.0), self.lane_height - 6.0))
    }

    /// The clip under a point and what dragging there does: the top
    /// corners fade, the edges trim, the body moves.
    pub fn clip_at(&self, p: Point) -> Option<(&ClipBlock, ClipEdit)> {
        let c = self.clips.iter().rev().find(|c| self.clip_rect(c).contains(p) && p.x > self.header)?;
        let r = self.clip_rect(c);
        let edge = 6.0f32.min(r.width / 4.0);
        let corner = 12.0f32.min(r.width / 3.0);
        let edit = if p.y < r.y + 10.0 && p.x < r.x + corner {
            ClipEdit::FadeIn
        } else if p.y < r.y + 10.0 && p.x > r.x + r.width - corner {
            ClipEdit::FadeOut
        } else if let Some(i) = self.marker_at(c, p) {
            ClipEdit::Marker(i)
        } else if (p.y - self.gain_y(c)).abs() <= 3.0 && r.height >= 24.0 {
            ClipEdit::Gain
        } else if p.x < r.x + edge {
            ClipEdit::TrimStart
        } else if p.x > r.x + r.width - edge {
            ClipEdit::TrimEnd
        } else {
            ClipEdit::Move
        };
        Some((c, edit))
    }

    /// The stretch marker of a clip under a point (below the fade corners).
    fn marker_at(&self, c: &ClipBlock, p: Point) -> Option<usize> {
        let r = self.clip_rect(c);
        if p.y < r.y + 10.0 {
            return None;
        }
        c.markers_q.iter().enumerate().filter_map(|(i, q)| Some((i, (self.x((*q)?) - p.x).abs()))).filter(|m| m.1 <= 4.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|m| m.0)
    }

    /// Quarters snapped to the grid a stretch marker lands on (finer as
    /// the view zooms in: quarters, eighths, sixteenths), unless Shift.
    fn grid(&self, q: f64, free: bool) -> f64 {
        let step = if self.pixels_per_quarter >= 160.0 { 0.25 } else if self.pixels_per_quarter >= 70.0 { 0.5 } else { 1.0 };
        if free { q.max(0.0) } else { ((q / step).round() * step).max(0.0) }
    }

    /// Quarters snapped to the beat (quarter notes), unless Shift is held.
    fn beat(&self, q: f64, free: bool) -> f64 {
        if free { q.max(0.0) } else { q.round().max(0.0) }
    }

    /// The height of an item's title bar (none in short lanes).
    fn title_h(&self) -> f32 {
        if self.lane_height >= 44.0 { 14.0 } else { 0.0 }
    }

    pub fn block_rect(&self, b: &Block) -> Rectangle {
        let lane = &self.content.lanes[b.lane];
        let span = (lane.max_key - lane.min_key).max(1) as f32;
        let top = 3.0 + self.title_h() + 3.0;
        let h = (self.lane_height - top - 6.0) / span;
        let y = self.lane_y(b.lane) + top + (lane.max_key - b.key) as f32 * h - h / 2.0;
        Rectangle::new(Point::new(self.x(b.start_q), y), Size::new((b.length_q as f32 * self.pixels_per_quarter - 1.0).max(2.0), h.max(3.0)))
    }
}

impl canvas::Program<ArrangeEvent> for ArrangeView<'_> {
    type State = State;

    fn update(&self, state: &mut Self::State, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<ArrangeEvent>> {
        let pos = cursor.position_in(bounds);
        let mods = &mut state.mods;
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.resize_lanes.is_some() => {
                let (row, h0, y0) = state.resize_lanes?;
                let p = pos?;
                // The edge of row `row` follows the pointer: every lane above
                // it grows alike.
                let h = (h0 + (p.y - y0) / (row + 1) as f32).clamp(LANE_HEIGHTS.0, LANE_HEIGHTS.1);
                Some(canvas::Action::publish(ArrangeEvent::LaneHeight(h)).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.resize_header => {
                let p = pos?;
                Some(canvas::Action::publish(ArrangeEvent::HeaderWidth(p.x.clamp(HEADER_WIDTHS.0, HEADER_WIDTHS.1))).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.resize_lanes.is_some() || state.resize_header => {
                state.resize_lanes = None;
                state.resize_header = false;
                Some(canvas::Action::publish(ArrangeEvent::LayoutDone).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.drag.is_some() => {
                let (lane, index) = state.drag?;
                let p = pos?;
                let c = self.curves.get(lane)?.as_ref()?;
                let ev = ArrangeEvent::AutoMove { lane, index, q: self.snapped(p.x.max(self.header)), value: self.curve_value(lane, c, p.y) };
                Some(canvas::Action::publish(ev).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.cycle_from.is_some() => {
                let (a, p) = (state.cycle_from?, pos?);
                let b = self.beat(self.quarter_at(p.x.max(self.header)), mods.alt());
                (a != b).then(|| canvas::Action::publish(ArrangeEvent::Cycle { from: a.min(b), to: a.max(b) }).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.cycle_from.is_some() => {
                state.cycle_from = None;
                Some(canvas::Action::capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.clip_drag.is_some() => {
                let (edit, grab) = state.clip_drag?;
                let p = pos?;
                let at = self.quarter_at(p.x.max(self.header));
                let free = mods.shift();
                let q = match edit {
                    ClipEdit::Move => self.beat(at - grab, free),
                    ClipEdit::TrimStart | ClipEdit::TrimEnd => self.beat(at, free),
                    ClipEdit::FadeIn | ClipEdit::FadeOut => at,
                    ClipEdit::Marker(_) => self.grid(at, free),
                    // The gain (dB) where the pointer is in the clip.
                    ClipEdit::Gain => {
                        let c = self.clips.iter().find(|c| Some(c.clip) == self.selected_clip)?;
                        let r = self.clip_rect(c);
                        let db = crate::fader::pos_to_db(((r.y + r.height - p.y) / r.height) as f64);
                        if free { db } else { (db * 2.0).round() / 2.0 }
                    }
                };
                Some(canvas::Action::publish(ArrangeEvent::ClipDrag { edit, q }).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.clip_drag.is_some() => {
                state.clip_drag = None;
                Some(canvas::Action::publish(ArrangeEvent::ClipRelease).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.drag.is_some() => {
                state.drag = None;
                Some(canvas::Action::publish(ArrangeEvent::AutoRelease).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let p = pos.filter(|p| p.x > self.header)?;
                let lane = self.lane_at(p.y)?;
                let c = self.curves.get(lane)?.as_ref()?;
                let index = self.point_at(lane, c, p)?;
                Some(canvas::Action::publish(ArrangeEvent::AutoDelete { lane, index }).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = pos?;
                // Below the last track: a double-click adds one.
                if p.y > self.row_y(self.content.rows.len()) && p.y > RULER {
                    let now = std::time::Instant::now();
                    let double = state.last_empty.is_some_and(|t| now.duration_since(t) < std::time::Duration::from_millis(450));
                    state.last_empty = if double { None } else { Some(now) };
                    return double.then(|| canvas::Action::publish(ArrangeEvent::AddTrack).and_capture());
                }
                if self.on_header_edge(p.x, p.y) {
                    state.resize_header = true;
                    return Some(canvas::Action::capture());
                }
                if let Some(row) = self.edge_at(p.x, p.y) {
                    state.resize_lanes = Some((row, self.lane_height, p.y));
                    return Some(canvas::Action::capture());
                }
                if let Some(Row::Lane(lane)) = self.row_at(p.y).cloned() {
                    if let Some((m, s)) = self.ms_buttons(lane) {
                        let track = self.content.lanes[lane].track;
                        if m.contains(p) {
                            return Some(canvas::Action::publish(ArrangeEvent::Mute(track)).and_capture());
                        }
                        if s.contains(p) {
                            return Some(canvas::Action::publish(ArrangeEvent::Solo(track)).and_capture());
                        }
                    }
                }
                if p.y < RULER && p.x > self.header && mods.shift() {
                    state.cycle_from = Some(self.beat(self.quarter_at(p.x), false));
                    return Some(canvas::Action::capture());
                }
                if p.y < RULER && p.x > self.header {
                    return Some(canvas::Action::publish(ArrangeEvent::Locate(self.quarter_at(p.x))).and_capture());
                }
                if let Some(Row::Folder { name, .. }) = self.row_at(p.y) {
                    return Some(canvas::Action::publish(ArrangeEvent::ToggleFolder(name.clone())).and_capture());
                }
                // A lane showing automation: grab a point, or add one.
                if let Some((lane, c)) = self.lane_at(p.y).filter(|_| p.x > self.header).and_then(|l| Some((l, self.curves.get(l)?.as_ref()?))) {
                    if let Some(index) = self.point_at(lane, c, p) {
                        if mods.shift() {
                            return Some(canvas::Action::publish(ArrangeEvent::AutoHold { lane, index }).and_capture());
                        }
                        state.drag = Some((lane, index));
                        return Some(canvas::Action::capture());
                    }
                    let q = self.snapped(p.x);
                    let index = c.points.partition_point(|x| x.0 <= q);
                    state.drag = Some((lane, index));
                    return Some(canvas::Action::publish(ArrangeEvent::AutoAdd { lane, q, value: self.curve_value(lane, c, p.y) }).and_capture());
                }
                if let Some((c, ClipEdit::Marker(index))) = self.clip_at(p).filter(|_| mods.alt()) {
                    return Some(canvas::Action::publish(ArrangeEvent::MarkerDelete { track: c.track, clip: c.clip, index }).and_capture());
                }
                if let Some((c, ClipEdit::Move)) = self.clip_at(p).filter(|_| mods.alt()) {
                    let q = self.beat(self.quarter_at(p.x), mods.shift());
                    return Some(canvas::Action::publish(ArrangeEvent::ClipSplit { track: c.track, clip: c.clip, q }).and_capture());
                }
                if let Some((c, edit)) = self.clip_at(p) {
                    // A second click on a clip's body: a stretch marker there.
                    let now = std::time::Instant::now();
                    let double = edit == ClipEdit::Move && state.last_clip.is_some_and(|(t, id)| id == c.clip && now.duration_since(t) < std::time::Duration::from_millis(450));
                    state.last_clip = if double { None } else { Some((now, c.clip)) };
                    if double {
                        state.clip_drag = None;
                        return Some(canvas::Action::publish(ArrangeEvent::MarkerAdd { track: c.track, clip: c.clip, q: self.quarter_at(p.x) }).and_capture());
                    }
                    state.clip_drag = Some((edit, self.quarter_at(p.x) - c.start_q));
                    return Some(canvas::Action::publish(ArrangeEvent::ClipPress { track: c.track, clip: c.clip, copy: mods.control() && edit == ClipEdit::Move }).and_capture());
                }
                // A second click on the same instrument track's lane: its piano
                // roll (in builds with it; see the `piano-roll` feature).
                if let Some(lane) = self.lane_at(p.y) {
                    let now = std::time::Instant::now();
                    let double = state.last_click.is_some_and(|(t, l)| l == lane && now.duration_since(t) < std::time::Duration::from_millis(450));
                    state.last_click = if double { None } else { Some((now, lane)) };
                    let l = &self.content.lanes[lane];
                    if double && !l.audio && !l.mixer && cfg!(feature = "piano-roll") {
                        return Some(canvas::Action::publish(ArrangeEvent::OpenRoll(l.track)).and_capture());
                    }
                }
                let hit = self.content.blocks.iter().rev().find(|b| self.block_rect(b).expand(1.5).contains(p)).map(|b| b.element);
                Some(canvas::Action::publish(ArrangeEvent::Select(hit)).and_capture())
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let (dx, dy) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (x * 40.0, y * 40.0),
                    mouse::ScrollDelta::Pixels { x, y } => (*x, *y),
                };
                // The common DAW layout: the wheel zooms time (around the
                // pointer), Ctrl+wheel the tracks' height, Alt+wheel (or
                // Shift, or a sideways swipe) scrolls along time,
                // Ctrl+Alt+wheel up and down the tracks.
                let p = pos?;
                // Over the track headers (the column on the left): up and
                // down the tracks.
                let ev = if p.x < self.header && !mods.control() {
                    ArrangeEvent::ScrollY(-(dy + dx))
                } else if mods.control() && mods.alt() {
                    ArrangeEvent::ScrollY(-dy)
                } else if mods.control() {
                    ArrangeEvent::LaneHeight((self.lane_height * (1.0 + dy / 400.0)).clamp(LANE_HEIGHTS.0, LANE_HEIGHTS.1))
                } else if mods.alt() || mods.shift() {
                    ArrangeEvent::Scroll(-(dx + dy))
                } else if dx.abs() > dy.abs() {
                    ArrangeEvent::Scroll(-dx)
                } else {
                    ArrangeEvent::ZoomAt { factor: (1.0 + dy / 300.0).clamp(0.5, 2.0), x: p.x.max(self.header) }
                };
                Some(canvas::Action::publish(ev).and_capture())
            }
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => {
                *mods = *m;
                None
            }
            _ => None,
        }
    }

    fn mouse_interaction(&self, state: &Self::State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let Some(p) = cursor.position_in(bounds) else { return mouse::Interaction::default() };
        if state.resize_header || self.on_header_edge(p.x, p.y) {
            mouse::Interaction::ResizingHorizontally
        } else if state.resize_lanes.is_some() || self.edge_at(p.x, p.y).is_some() {
            mouse::Interaction::ResizingVertically
        } else if matches!(state.clip_drag, Some((ClipEdit::Marker(_), _))) || matches!(self.clip_at(p), Some((_, ClipEdit::Marker(_)))) {
            mouse::Interaction::ResizingHorizontally
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(&self, state: &Self::State, renderer: &Renderer, theme: &Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let l = self.layers(state, renderer, theme, bounds, cursor);
        let mut out = l.body;
        out.extend(l.fixed);
        out.extend(l.above);
        out
    }
}

/// The arrange view drawn in layers: the lanes and ruler (`body`), drawn
/// once over a strip wider than the view at the scroll `anchor` and then
/// only moved by `shift` as the view scrolls; the headers (`fixed`) over
/// them; and what changes often (`above`).
pub struct Layers {
    pub body: Vec<Geometry>,
    pub shift: f32,
    pub fixed: Vec<Geometry>,
    pub above: Vec<Geometry>,
}

impl ArrangeView<'_> {
    pub fn layers(&self, _state: &State, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Layers {
        let c = self.content;
        // The body as drawn at the anchor: a view's width more each side.
        let at = ArrangeView { scroll_x: self.anchor, curves: self.curves, clips: self.clips, mute_solo: Vec::new(), levels: Vec::new(), ..*self };
        let margin = self.margin;
        let body = {
            let s = &at;
            self.body.draw(renderer, Size::new(bounds.width + margin, bounds.height), |f: &mut Frame| {
                let this = s;
                let (lo, hi) = (this.header - margin, bounds.width + margin);
                this.draw_body(f, bounds, lo, hi);
            })
        };
        let geometry = self.cache.draw(renderer, bounds.size(), |f: &mut Frame| {
            let pal = crate::theme::palette();
            let bold = iced::Font { weight: iced::font::Weight::Bold, ..iced::Font::DEFAULT };
            let bottom = self.row_y(c.rows.len()).min(bounds.height);
            // Track headers over everything that scrolled under them.
            f.fill_rectangle(Point::ORIGIN, Size::new(self.header, bounds.height), pal.surface);
            // Text is drawn after every shape in a layer, so the corner's
            // fill can't hide a row's text scrolled up under it: text that
            // would reach above the ruler is left out.
            let shown = |ty: f32| ty >= RULER;
            for (i, row) in c.rows.iter().enumerate() {
                let y = self.row_y(i);
                if y + self.lane_height < RULER || y > bounds.height {
                    continue;
                }
                f.stroke(&Path::line(Point::new(0.0, y + self.lane_height), Point::new(self.header, y + self.lane_height)), Stroke::default().with_width(1.0).with_color(pal.base));
                let (lane, l) = match row {
                    Row::Folder { name, collapsed, tracks } => {
                        let label = format!("{} {name}  ({tracks})", if *collapsed { "▸" } else { "▾" });
                        if shown(y + 6.0) {
                            f.fill_text(Text { content: label, position: Point::new(8.0, y + 6.0), size: iced::Pixels(12.0), font: bold, color: pal.dim, ..Text::default() });
                        }
                        continue;
                    }
                    Row::Lane(l) => (*l, &c.lanes[*l]),
                };
                let indent = if l.folder.is_empty() { 0.0 } else { 8.0 };
                if self.selected_track == Some(l.track) {
                    f.fill_rectangle(Point::new(0.0, y), Size::new(self.header, self.lane_height), pal.hover);
                }
                f.fill_rectangle(Point::new(indent, y), Size::new(4.0, self.lane_height), l.color);
                let number = if l.mixer { String::new() } else { format!("{}", lane + 1) };
                if shown(y + 5.0) {
                    f.fill_text(Text { content: number, position: Point::new(indent + 8.0, y + 6.0), size: iced::Pixels(10.0), color: pal.faint, font: iced::Font::MONOSPACE, ..Text::default() });
                    f.fill_text(Text { content: l.name.clone(), position: Point::new(indent + 28.0, y + 5.0), size: iced::Pixels(12.0), font: bold, color: pal.text, ..Text::default() });
                }
                if self.lane_height >= 40.0 && shown(y + 21.0) {
                    let kind = if l.mixer { if l.track == crate::editor::MASTER { "Master" } else { "Bus" } } else if l.audio { "Audio" } else { "Instrument" };
                    f.fill_text(Text { content: kind.into(), position: Point::new(indent + 28.0, y + 21.0), size: iced::Pixels(10.0), color: pal.faint, ..Text::default() });
                }
            }
            f.fill_rectangle(Point::ORIGIN, Size::new(self.header, RULER), pal.surface);
            f.stroke(&Path::line(Point::new(self.header, 0.0), Point::new(self.header, bounds.height)), Stroke::default().with_width(1.0).with_color(pal.base));
            f.fill_text(Text { content: "Tracks".into(), position: Point::new(8.0, 5.0), size: iced::Pixels(11.0), color: pal.faint, ..Text::default() });
            if c.rows.is_empty() || bottom < bounds.height - 30.0 {
                f.fill_text(Text { content: "Double-click here to add an audio track".into(), position: Point::new(self.header + 12.0, bottom.max(RULER) + 10.0), size: iced::Pixels(11.0), color: pal.faint, ..Text::default() });
            }
        });
        let mut overlay = Frame::new(renderer, bounds.size());
        // Automation over the lanes that show it.
        for (lane, c) in self.curves.iter().enumerate().filter_map(|(i, c)| Some((i, c.as_ref()?))).filter(|(i, _)| self.content.row_of.get(*i).copied().flatten().is_some()) {
            let (top, h) = self.curve_band(lane);
            if top < RULER || top > bounds.height {
                continue;
            }
            overlay.fill_rectangle(Point::new(self.header, top), Size::new(bounds.width - self.header, h), Color { a: 0.12, ..crate::theme::palette().accent });
            let pts: Vec<Point> = c.points.iter().map(|&(q, v)| Point::new(self.x(q).max(self.header), self.curve_y(lane, c, v))).collect();
            if let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) {
                // A held point steps: flat to the next point, then up or down.
                let path = Path::new(|b| {
                    b.move_to(Point::new(self.header, first.y));
                    for (i, p) in pts.iter().enumerate() {
                        if i > 0 && c.holds.get(i - 1).copied().unwrap_or(false) {
                            b.line_to(Point::new(p.x, pts[i - 1].y));
                        }
                        b.line_to(*p);
                    }
                    b.line_to(Point::new(bounds.width, last.y));
                });
                overlay.stroke(&path, Stroke::default().with_width(2.0).with_color(crate::theme::palette().accent));
                for (i, p) in pts.iter().enumerate() {
                    if p.x > self.header {
                        // Held points are squares.
                        if c.holds.get(i).copied().unwrap_or(false) {
                            overlay.fill(&Path::rectangle(Point::new(p.x - 4.0, p.y - 4.0), Size::new(8.0, 8.0)), crate::theme::palette().accent);
                        } else {
                            overlay.fill(&Path::circle(*p, 4.0), crate::theme::palette().accent);
                        }
                    }
                }
            }
            overlay.fill_text(Text { content: c.label.clone(), position: Point::new(12.0, self.lane_y(lane) + 26.0), size: iced::Pixels(11.0), color: crate::theme::palette().accent, ..Text::default() });
        }
        // The headers' mute and solo buttons and level meters (not cached:
        // they change often).
        let pal = crate::theme::palette();
        for lane in 0..self.content.lanes.len() {
            let Some(row) = self.content.row_of.get(lane).copied().flatten() else { continue };
            let y = self.row_y(row);
            if y + self.lane_height < RULER || y > bounds.height {
                continue;
            }
            if let Some((m, s)) = self.ms_buttons(lane) {
                let (muted, soloed) = self.mute_solo.get(lane).copied().unwrap_or((false, false));
                // Not over the headers' corner when scrolled up under it.
                for (r, on, label, color) in [(m, muted, "M", crate::theme::MUTE), (s, soloed, "S", crate::theme::SOLO)].into_iter().filter(|(r, ..)| r.y >= RULER) {
                    overlay.fill_rectangle(r.position(), r.size(), if on { color } else { pal.base });
                    overlay.stroke(&Path::rectangle(r.position(), r.size()), Stroke::default().with_width(1.0).with_color(if on { color } else { pal.line }));
                    overlay.fill_text(Text { content: label.into(), position: Point::new(r.x + r.width / 2.0, r.y + r.height / 2.0), size: iced::Pixels(10.0), color: if on { Color::from_rgb8(0x10, 0x10, 0x12) } else { pal.dim }, align_x: iced::alignment::Horizontal::Center.into(), align_y: iced::alignment::Vertical::Center, ..Text::default() });
                }
            }
            // A thin meter along the header's foot, −60 to +6 dB.
            if self.lane_height >= 30.0 {
                let indent = if self.content.lanes[lane].folder.is_empty() { 0.0 } else { 8.0 };
                let (x0, x1) = (indent + 8.0, self.header - 6.0);
                let (l, r) = self.levels.get(lane).copied().unwrap_or((0.0, 0.0));
                for (k, v) in [l, r].into_iter().enumerate() {
                    let my = y + self.lane_height - 9.0 + k as f32 * 3.0;
                    if my < RULER {
                        continue;
                    }
                    overlay.fill_rectangle(Point::new(x0, my), Size::new(x1 - x0, 2.0), pal.base);
                    if v > 1e-5 {
                        let db = 20.0 * v.log10();
                        let w = ((db + 60.0) / 66.0).clamp(0.0, 1.0) * (x1 - x0);
                        let color = if db > 0.0 { crate::theme::MUTE } else if db > -6.0 { crate::theme::SOLO } else { pal.success };
                        overlay.fill_rectangle(Point::new(x0, my), Size::new(w, 2.0), color);
                    }
                }
            }
        }
        // The cycle along the ruler (dim when off).
        if let Some((a, b, on)) = self.cycle {
            let (x0, x1) = (self.x(a).max(self.header), self.x(b).min(bounds.width));
            if x1 > x0 {
                let c = if on { crate::theme::palette().accent } else { crate::theme::palette().dim };
                overlay.fill_rectangle(Point::new(x0, 2.0), Size::new(x1 - x0, RULER - 6.0), Color { a: 0.35, ..c });
                overlay.stroke(&Path::rectangle(Point::new(x0, 2.0), Size::new(x1 - x0, RULER - 6.0)), Stroke::default().with_width(1.0).with_color(c));
            }
        }
        // Files dragged over: the lane they would go on (or the whole view,
        // for new tracks) and the beat they would start on.
        if let Some((lane, q)) = self.drop_at {
            let pal = crate::theme::palette();
            let (y0, y1) = match lane {
                Some(l) => (self.lane_y(l), self.lane_y(l) + self.lane_height),
                None => (RULER, bounds.height),
            };
            let (y0, y1) = (y0.max(RULER), y1.min(bounds.height));
            if y1 > y0 {
                let (pos, size) = (Point::new(self.header, y0), Size::new((bounds.width - self.header).max(0.0), y1 - y0));
                overlay.fill_rectangle(pos, size, Color { a: 0.14, ..pal.accent });
                overlay.stroke(&Path::rectangle(pos, size), Stroke::default().with_width(2.0).with_color(pal.accent));
                let x = self.x(q);
                if x >= self.header {
                    overlay.stroke(&Path::line(Point::new(x, y0), Point::new(x, y1)), Stroke::default().with_width(2.0).with_color(pal.accent));
                    let label = if lane.is_some() { "Add here" } else { "New audio track" };
                    overlay.fill_text(Text { content: label.into(), position: Point::new(x + 5.0, y0 + 4.0), size: iced::Pixels(12.0), color: pal.accent, ..Text::default() });
                }
            }
        }
        if let Some(q) = self.playhead {
            let x = self.x(q);
            if x >= self.header {
                overlay.stroke(&Path::line(Point::new(x, 0.0), Point::new(x, bounds.height)), Stroke::default().with_width(2.0).with_color(crate::theme::palette().success));
            }
        } else if let Some(q) = self.cursor {
            // The cursor: where playback will start.
            let x = self.x(q);
            if x >= self.header {
                overlay.stroke(&Path::line(Point::new(x, 0.0), Point::new(x, bounds.height)), Stroke::default().with_width(1.5).with_color(crate::theme::palette().accent));
            }
        }
        Layers { body: vec![body], shift: self.anchor - self.scroll_x, fixed: vec![geometry], above: vec![overlay.into_geometry()] }
    }

    /// The lanes, grid, items, clips and ruler, from `lo` to `hi`.
    fn draw_body(&self, f: &mut Frame, bounds: Rectangle, lo: f32, hi: f32) {
        let c = self.content;
            let pal = crate::theme::palette();
            let bottom = self.row_y(c.rows.len()).min(bounds.height);
            f.fill_rectangle(Point::new(lo, 0.0), Size::new(hi - lo, bounds.height), pal.base);
            // Rows: lanes (the selected track's lit), and folders' headers.
            for (i, row) in c.rows.iter().enumerate() {
                let y = self.row_y(i);
                if y + self.lane_height < RULER || y > bounds.height {
                    continue;
                }
                let lit = matches!(row, Row::Lane(l) if self.selected_track == Some(c.lanes[*l].track));
                let bg = match row {
                    Row::Folder { .. } => pal.surface,
                    _ if lit => Color { a: 1.0, ..mix(pal.desk, pal.hover, 0.5) },
                    _ => pal.desk,
                };
                f.fill_rectangle(Point::new(lo, y), Size::new(hi - lo, self.lane_height), bg);
                f.stroke(&Path::line(Point::new(lo, y + self.lane_height), Point::new(hi, y + self.lane_height)), Stroke::default().with_width(1.0).with_color(pal.base));
            }
            // The grid: beats faint (when there is room for them), bars.
            let beat_px = c.beats.windows(2).map(|w| ((w[1] - w[0]) as f32) * self.pixels_per_quarter).fold(f32::MAX, f32::min);
            if beat_px > 10.0 {
                for &bq in &c.beats {
                    let x = self.x(bq);
                    if x > lo && x < hi {
                        f.stroke(&Path::line(Point::new(x, RULER), Point::new(x, bottom)), Stroke::default().with_width(1.0).with_color(Color { a: 0.35, ..pal.line }));
                    }
                }
            }
            for &bq in c.bars.iter() {
                let x = self.x(bq);
                if x > lo && x < hi {
                    f.stroke(&Path::line(Point::new(x, RULER), Point::new(x, bottom)), Stroke::default().with_width(1.0).with_color(pal.line));
                }
            }
            // Items: each lane's notes in bodies of its colour, a title bar
            // with its name, the notes inside.
            let title = self.title_h();
            for &(lane, a, b) in c.items.iter().filter(|it| c.row_of.get(it.0).copied().flatten().is_some()) {
                let (x0, x1) = (self.x(a).max(lo), self.x(b).min(hi));
                if x1 <= x0 {
                    continue;
                }
                let l = &c.lanes[lane];
                let y = self.lane_y(lane) + 2.0;
                let h = self.lane_height - 4.0;
                f.fill_rectangle(Point::new(x0, y), Size::new(x1 - x0, h), Color { a: 0.22, ..l.color });
                if title > 0.0 {
                    f.fill_rectangle(Point::new(x0, y), Size::new(x1 - x0, title), Color { a: 0.75, ..mix(l.color, Color::BLACK, 0.25) });
                    if self.x(a) >= lo - 1.0 && x1 - x0 > 30.0 {
                        f.fill_text(Text { content: l.name.clone(), position: Point::new(x0 + 4.0, y + 1.0), size: iced::Pixels(10.0), color: Color::WHITE, ..Text::default() });
                    }
                }
                f.stroke(&Path::rectangle(Point::new(x0, y), Size::new(x1 - x0, h)), Stroke::default().with_width(1.0).with_color(Color { a: 0.9, ..mix(l.color, Color::BLACK, 0.3) }));
            }
            for b in c.blocks.iter().filter(|b| c.row_of.get(b.lane).copied().flatten().is_some()) {
                let r = self.block_rect(b);
                if r.x + r.width < lo || r.x > hi {
                    continue;
                }
                let color = if self.selected.contains(&b.element) { pal.accent } else { mix(c.lanes[b.lane].color, Color::WHITE, 0.45) };
                f.fill_rectangle(Point::new(r.x.max(lo), r.y), Size::new(r.width - (lo - r.x).max(0.0), r.height), color);
            }
            // Clips, with their waveform and fades.
            for clip in self.clips.iter().filter(|x| c.row_of.get(x.lane).copied().flatten().is_some()) {
                draw_clip(f, self, clip, lo, hi);
            }
            // The ruler over the rows scrolled under it: bar numbers, beat
            // ticks, the headers' edge.
            f.fill_rectangle(Point::new(lo, 0.0), Size::new(hi - lo, RULER), pal.surface);
            f.stroke(&Path::line(Point::new(lo, RULER - 0.5), Point::new(hi, RULER - 0.5)), Stroke::default().with_width(1.0).with_color(pal.base));
            if beat_px > 6.0 {
                for &bq in &c.beats {
                    let x = self.x(bq);
                    if x > lo && x < hi {
                        f.stroke(&Path::line(Point::new(x, RULER - 5.0), Point::new(x, RULER)), Stroke::default().with_width(1.0).with_color(pal.faint));
                    }
                }
            }
            let bar_px = c.bars.windows(2).map(|w| ((w[1] - w[0]) as f32) * self.pixels_per_quarter).fold(f32::MAX, f32::min);
            let every = if bar_px >= 28.0 { 1 } else if bar_px >= 14.0 { 2 } else if bar_px >= 7.0 { 4 } else { 8 };
            for (n, &bq) in c.bars.iter().enumerate() {
                let x = self.x(bq);
                if x < lo || x > hi {
                    continue;
                }
                f.stroke(&Path::line(Point::new(x, RULER - 11.0), Point::new(x, RULER)), Stroke::default().with_width(1.0).with_color(pal.dim));
                if n + 1 < c.bars.len() && n % every == 0 {
                    f.fill_text(Text { content: format!("{}", n + 1), position: Point::new(x + 3.0, 3.0), size: iced::Pixels(11.0), color: pal.text, font: iced::Font::MONOSPACE, ..Text::default() });
                }
            }
    }
}

/// A clip: a block in the lane's colour (grey when muted), its waveform,
/// its fades as lines from the top corners, its name.
fn draw_clip(f: &mut Frame, v: &ArrangeView, c: &ClipBlock, lo: f32, width: f32) {
    let r = v.clip_rect(c);
    if r.x + r.width < lo || r.x > width {
        return;
    }
    let base = if c.muted { Color::from_rgb(0.55, 0.55, 0.58) } else { v.content.lanes.get(c.lane).map(|l| l.color).unwrap_or(PALETTE[0]) };
    let selected = v.selected_clip == Some(c.clip);
    let (x0, x1) = (r.x.max(lo), (r.x + r.width).min(width));
    f.fill_rectangle(Point::new(x0, r.y), Size::new(x1 - x0, r.height), Color { a: 0.35, ..base });
    let wave = Color { a: 0.9, ..base };
    if let Some(d) = c.data.as_ref().filter(|d| !d.peaks.is_empty()) {
        let mid = r.y + r.height / 2.0 + 6.0;
        let half = (r.height - 16.0) / 2.0;
        let px = r.width / c.length.max(1e-6) as f32; // pixels per second, along the clip
        let mut x = x0.floor();
        while x < x1 {
            // The peaks under this pixel column.
            // (Through the stretch markers: seconds as played -> in the file.)
            let file_at = |t: f64| corinzia_model::warp_file_at(&c.warp, t);
            let (s0, s1) = (file_at(((x - r.x) / px) as f64 + c.offset), file_at(((x + 1.0 - r.x) / px) as f64 + c.offset));
            let (k0, k1) = ((s0 * d.sample_rate) as usize / corinzia_audio::media::PEAK_FRAMES, ((s1 * d.sample_rate) as usize / corinzia_audio::media::PEAK_FRAMES + 1).min(d.peaks.len()));
            if k0 < k1 {
                let (lo, hi) = d.peaks[k0..k1].iter().fold((0.0f32, 0.0f32), |a, p| (a.0.min(p.0), a.1.max(p.1)));
                f.fill_rectangle(Point::new(x, mid - hi.min(1.0) * half), Size::new(1.0, ((hi - lo).min(2.0) * half).max(1.0)), wave);
            }
            x += 1.0;
        }
    }
    // Stretch markers: a line through the clip with a handle at its foot.
    for q in c.markers_q.iter().flatten() {
        let x = v.x(*q);
        if x < x0 || x > x1 {
            continue;
        }
        let gold = Color::from_rgb(0.98, 0.78, 0.25);
        f.stroke(&Path::line(Point::new(x, r.y + 10.0), Point::new(x, r.y + r.height)), Stroke::default().with_width(1.0).with_color(Color { a: 0.8, ..gold }));
        let b = r.y + r.height;
        f.fill(&Path::new(|p| {
            p.move_to(Point::new(x, b - 7.0));
            p.line_to(Point::new(x + 4.0, b));
            p.line_to(Point::new(x - 4.0, b));
            p.close();
        }), gold);
    }
    // Fades: their curves, from the bottom corner to the top where they end.
    let fade = Stroke::default().with_width(1.5).with_color(Color::WHITE);
    let curve = |x0: f32, x1: f32, shape: corinzia_model::FadeShape, rising: bool| {
        Path::new(|b| {
            for k in 0..=24 {
                let t = k as f32 / 24.0;
                let g = shape.gain(if rising { t } else { 1.0 - t });
                let p = Point::new(x0 + (x1 - x0) * t, r.y + r.height - g * r.height);
                if k == 0 { b.move_to(p) } else { b.line_to(p) }
            }
        })
    };
    if c.fade_in_q > c.start_q {
        f.stroke(&curve(r.x, v.x(c.fade_in_q), c.in_shape, true), fade);
    }
    if c.fade_out_q < c.end_q {
        f.stroke(&curve(v.x(c.fade_out_q), r.x + r.width, c.out_shape, false), fade);
    }
    // The gain line (brighter when not at 0 dB).
    if r.height >= 24.0 {
        let gy = r.y + r.height - gain_pos(c.gain_db) * r.height;
        let a = if c.gain_db.abs() < 0.05 { 0.35 } else { 0.9 };
        f.stroke(&Path::line(Point::new(x0, gy), Point::new(x1, gy)), Stroke::default().with_width(1.0).with_color(Color { a, ..Color::WHITE }));
        if c.gain_db.abs() >= 0.05 && x1 - x0 > 60.0 {
            f.fill_text(Text { content: format!("{:+.1} dB", c.gain_db), position: Point::new(x1 - 52.0, gy - 13.0), size: iced::Pixels(10.0), color: Color::WHITE, ..Text::default() });
        }
    }
    f.stroke(&Path::rectangle(Point::new(x0, r.y), Size::new(x1 - x0, r.height)), Stroke::default().with_width(if selected { 2.0 } else { 1.0 }).with_color(if selected { crate::theme::palette().accent } else { base }));
    if r.x >= lo - 1.0 {
        f.fill_text(Text { content: c.name.clone(), position: Point::new(r.x + 4.0, r.y + 2.0), size: iced::Pixels(11.0), ..Text::default() });
    }
}

/// `a` towards `b` by `k` (0..1).
fn mix(a: Color, b: Color, k: f32) -> Color {
    Color::from_rgb(a.r + (b.r - a.r) * k, a.g + (b.g - a.g) * k, a.b + (b.b - a.b) * k)
}

/// Keeps the vertical scroll inside the rows (the last one can reach the top).
pub fn clamp_scroll_y(scroll: f32, content: &Content, lane_height: f32) -> f32 {
    scroll.clamp(0.0, ((content.rows.len() as f32 - 1.0) * lane_height).max(0.0))
}

/// Keeps the scroll inside the content.
pub fn clamp_scroll(scroll: f32, content: &Content, ppq: f32) -> f32 {
    scroll.clamp(0.0, (content.length_q as f32 * ppq - 200.0).max(0.0))
}
