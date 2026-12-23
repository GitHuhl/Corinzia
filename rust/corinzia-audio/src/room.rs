//! The virtual room: players placed on a floor plan, heard through a
//! three-microphone tree (left, centre, right omnis over the conductor).
//!
//! Each player is a point source, except a built-in string section, whose
//! direct sound comes from each of its desks ([`place_section`]). Its sound
//! reaches each microphone along the direct path and, mirrored in the
//! walls, floor and ceiling up to two reflections deep (image sources,
//! [`ORDER`]), as reflections: each path arrives after its travel time,
//! quieter with distance (1/r) and by the wall's absorption. The
//! reflections are heard at half the rate ([`Early`]): most of the paths,
//! at half the cost.
//! Each microphone is a channel of its own in the mixer (a bus, panned
//! left, centre and right by default): the ensemble is heard out of them,
//! so the stereo image comes from the arrival times and levels at the
//! microphones, as in a recording, not from a pan.
//! What follows the first reflections is a shared reverberation (a
//! feedback delay network) whose decay is the room's reverberation time;
//! each player feeds it so that its direct sound and the reverberation are
//! equally loud at the room's critical distance.

use corinzia_model::{DrumRoom, Mic, Room};

/// The most microphones a room can have (the tree's three included).
pub const MAX_MICS: usize = 32;

/// The speed of sound in air at 20 °C (m/s): 331.3 + 0.606·T.
pub const SPEED: f64 = 331.3 + 0.606 * 20.0;
/// Each player's delay line (samples; a power of two): the longest path
/// it can hold (0.34 s at 48 kHz, longer paths are cut to it).
pub const LINE: usize = 1 << 14;
/// The distance at which a player is heard at the fader's level (m).
const REFERENCE: f64 = 3.0;
/// Microphones and players above the floor (m).
pub const MIC_HEIGHT: f64 = 3.2;
const PLAYER_HEIGHT: f64 = 1.2;

/// One path from a player to a microphone (its index in [`all`]: 0 left,
/// 1 centre, 2 right of the tree, then the room's others):
/// after `delay` samples, this much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub delay: u32,
    pub mic: u8,
    pub gain: f32,
    /// The direct path (no reflection).
    pub direct: bool,
}

/// A player in the room: its paths, the air's softening of its highs over
/// the distance (a one-pole low-pass coefficient: 0 none .. 1 all), and
/// how much of it feeds the reverberation.
#[derive(Clone, Debug, PartialEq)]
pub struct Placement {
    pub taps: Vec<Tap>,
    pub air: f32,
    pub reverb_send: f32,
    /// When its sound first reaches the tree (samples): the reverberation
    /// it feeds starts from there.
    pub direct: u32,
    /// A section spread over its desks: each source's direct paths (see
    /// [`place_section`]); empty for a player heard from one point.
    pub spread: Vec<Vec<Tap>>,
}

/// The room's reverberation: its decay (seconds to −60 dB), brightness
/// (0..1), size (the delay lines' scale), and the delay before it starts
/// (samples).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    pub reverb_time: f32,
    pub brightness: f32,
    pub size: f32,
    pub predelay: u32,
}

/// The three microphones: (x, y) of left, centre, right.
pub fn microphones(room: &Room) -> [(f64, f64); 3] {
    let (x, y) = room.tree;
    let h = room.tree_width / 2.0;
    [(x - h, y), (x, y - room.tree_width / 3.0), (x + h, y)]
}

/// Every microphone of the room: the tree's three omnis (left, centre,
/// right), then the others, at most [`MAX_MICS`].
pub fn all(room: &Room) -> Vec<Mic> {
    let tree = microphones(room).into_iter().zip(["Tree L", "Tree C", "Tree R"]).map(|((x, y), name)| Mic { name: name.into(), x, y, height: MIC_HEIGHT, aim: 0.0, pattern: Mic::OMNI, bus: 0 });
    tree.chain(room.extra.iter().cloned()).take(MAX_MICS).collect()
}

/// How each microphone hears the reverberation: the eight lines mixed
/// (each microphone differently: uncorrelated), scaled by how much of a
/// diffuse field its pattern picks up.
pub fn reverb_mix(mics: &[Mic]) -> Vec<[f32; 8]> {
    // Rows of an 8×8 Hadamard matrix (the tree's three as before).
    const ROWS: [[f32; 8]; 8] = [
        [1.0, 0.0, -1.0, 0.0, 1.0, 0.0, -1.0, 0.0],
        [1.0, 1.0, 0.0, 0.0, -1.0, -1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, -1.0, 0.0, 1.0, 0.0, -1.0],
        [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0],
        [1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0],
        [1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0],
        [1.0, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0],
    ];
    mics.iter()
        .enumerate()
        .map(|(k, m)| {
            let row = ROWS[k % 8];
            // The first three rows have four taps, the others eight: as loud.
            let n = row.iter().filter(|v| **v != 0.0).count() as f32;
            // Past eight, the rows again, the lines rotated (still apart).
            let rot = k / 8;
            let g = m.diffuse().sqrt() as f32 * (4.0 / n).sqrt() * 0.5;
            std::array::from_fn(|i| row[(i + rot) % 8] * g)
        })
        .collect()
}

/// The walls' reflection (pressure) coefficient from the reverberation
/// time, by Sabine: the mean absorption α = 0.161·V / (T·S), r = √(1 − α).
pub fn reflection(room: &Room) -> f64 {
    let (w, d, h) = (room.width, room.depth, room.height);
    let volume = w * d * h;
    let surface = 2.0 * (w * d + w * h + d * h);
    let alpha = (0.161 * volume / (room.reverb_time.max(0.1) * surface)).clamp(0.02, 0.95);
    (1.0 - alpha).sqrt()
}

/// The distance from a source at which its direct sound is as loud as the
/// reverberation (m): 0.057·√(V/T).
pub fn critical_distance(room: &Room) -> f64 {
    0.057 * (room.width * room.depth * room.height / room.reverb_time.max(0.1)).sqrt()
}

/// A player at `seat` in `room`, at this sample rate.
pub fn place(room: &Room, seat: (f64, f64), sample_rate: f64) -> Placement {
    let mics = all(room);
    let p = place_among(room, &mics, (seat.0, seat.1, PLAYER_HEIGHT), Near::HALL, sample_rate);
    // (From when it reaches the tree: the hall's microphones hear it later.)
    let direct = p.taps.iter().filter(|t| t.mic < 3).map(|t| t.delay).min().unwrap_or(0);
    // The air over the distance to the tree.
    let (cx, cy) = room.tree;
    let dist = ((seat.0 - cx).powi(2) + (seat.1 - cy).powi(2)).sqrt();
    Placement { direct, air: air(dist, sample_rate), ..p }
}

/// How close a microphone can be heard from: paths shorter than
/// `closest` count as that long, and none louder than `loudest` (the
/// gain at the reference distance being 1).
#[derive(Clone, Copy)]
pub struct Near {
    pub closest: f64,
    pub loudest: f64,
}

impl Near {
    /// A hall's microphones: none nearer than half a metre, +6 dB at most.
    pub const HALL: Near = Near { closest: 0.5, loudest: 2.0 };
    /// A drum kit's close microphones: a few centimetres off a head
    /// (+30 dB over the reference distance; their channels start low).
    pub const CLOSE: Near = Near { closest: 0.1, loudest: 30.0 };
}

/// The air's softening of the highs over `dist` metres: about 1 dB a
/// metre at 10 kHz, here a gentle low-pass falling from 20 kHz.
fn air(dist: f64, sample_rate: f64) -> f32 {
    let cutoff = (20_000.0 / (1.0 + dist / 15.0)).min(sample_rate * 0.45);
    (-2.0 * std::f64::consts::PI * cutoff / sample_rate).exp() as f32
}

/// How many reflections the room's image sources go to: past them the
/// shared reverberation takes over. Two gives the 25 paths of a shoebox
/// (the direct one, six off one surface, eighteen off two), so the early
/// sound thickens from the walls' geometry before the tail starts.
pub const ORDER: u32 = 2;

/// The image sources of `source` in `room`'s shoebox (floor, ceiling and
/// four walls) up to [`ORDER`] reflections (Allen and Berkley): each
/// position with how many reflections its path took, the direct one
/// first.
pub fn images(room: &Room, source: (f64, f64, f64)) -> Vec<(f64, f64, f64, u32)> {
    // Along one axis of length `len`: (1 − 2p)·x + 2n·len took |n − p| + |n|.
    let axis = |x: f64, len: f64| {
        let mut v = Vec::with_capacity(6);
        for n in -1i32..=1 {
            for p in 0..=1i32 {
                let b = ((n - p).abs() + n.abs()) as u32;
                if b <= ORDER {
                    v.push(((1 - 2 * p) as f64 * x + 2.0 * n as f64 * len, b));
                }
            }
        }
        v.sort_by_key(|&(_, b)| b);
        v
    };
    let (xs, ys, zs) = (axis(source.0, room.width), axis(source.1, room.depth), axis(source.2, room.height));
    let mut out = Vec::with_capacity(25);
    for &(x, bx) in &xs {
        for &(y, by) in &ys {
            for &(z, bz) in &zs {
                if bx + by + bz <= ORDER {
                    out.push((x, y, z, bx + by + bz));
                }
            }
        }
    }
    out.sort_by_key(|i| i.3);
    out
}

/// A source at `source` (x, y, height) heard by `mics` in `room` (its
/// floor, height, walls): the direct path and the image sources to each.
fn place_among(room: &Room, mics: &[Mic], source: (f64, f64, f64), near: Near, sample_rate: f64) -> Placement {
    let r = reflection(room);
    let images = images(room, source);
    let mut taps = Vec::with_capacity(mics.len() * images.len());
    for (m, mic) in mics.iter().enumerate() {
        for &(ix, iy, iz, bounces) in &images {
            let dir = (ix - mic.x, iy - mic.y, iz - mic.height);
            let d = (dir.0.powi(2) + dir.1.powi(2) + dir.2.powi(2)).sqrt().max(near.closest);
            // Quieter with distance, by the walls, and off its axis.
            let g = ((REFERENCE / d).min(near.loudest) * r.powi(bounces as i32) * mic.response(dir)) as f32;
            let delay = ((d / SPEED * sample_rate).round() as u32).min(LINE as u32 - 1);
            // (Paths under −66 dB, in a pattern's null, cost a tap for nothing.)
            if g.abs() < 5e-4 {
                continue;
            }
            taps.push(Tap { delay, mic: m as u8, gain: g, direct: bounces == 0 });
        }
    }
    // Direct sound at the reference distance is 1; the reverberation
    // matches the direct sound at the critical distance.
    let reverb_send = (REFERENCE / critical_distance(room)).min(2.0) as f32 * 0.5;
    let direct = taps.iter().map(|t| t.delay).min().unwrap_or(0);
    Placement { taps, air: 0.0, reverb_send, direct, spread: vec![] }
}

/// Room between desks side by side, and between rows (m).
const DESK_WIDTH: f64 = 1.1;
const ROW_DEPTH: f64 = 1.2;

/// Where the desks of a section of `players` sitting at `seat` are: in
/// rows facing the podium (before the tree), two players a desk, the
/// front row nearest it, the whole centred on the seat.
pub fn desks(room: &Room, seat: (f64, f64), players: usize) -> Vec<(f64, f64)> {
    let n = players.div_ceil(2).max(1);
    let cols = ((n as f64 * 2.0).sqrt().ceil() as usize).clamp(1, 4).min(n);
    let rows = n.div_ceil(cols);
    // Towards the podium (forward), and across.
    let (px, py) = (room.tree.0, room.tree.1 - 1.0);
    let (dx, dy) = (px - seat.0, py - seat.1);
    let len = (dx * dx + dy * dy).sqrt();
    let (fx, fy) = if len > 1e-6 { (dx / len, dy / len) } else { (0.0, -1.0) };
    let (ax, ay) = (-fy, fx);
    (0..n)
        .map(|d| {
            let (row, col) = (d / cols, d % cols);
            let in_row = if row + 1 == rows { n - row * cols } else { cols };
            let across = (col as f64 - (in_row as f64 - 1.0) / 2.0) * DESK_WIDTH;
            let back = (row as f64 - (rows as f64 - 1.0) / 2.0) * ROW_DEPTH;
            let (x, y) = (seat.0 + ax * across - fx * back, seat.1 + ay * across - fy * back);
            (x.clamp(0.3, room.width - 0.3), y.clamp(0.3, room.depth - 0.3))
        })
        .collect()
}

/// Where each of a section's sources is (the middle of its desks: see
/// `corinzia_ensemble::voice::source_of`), as many as it uses.
pub fn sources(room: &Room, seat: (f64, f64), players: usize) -> Vec<(f64, f64)> {
    let d = desks(room, seat, players);
    let k = d.len().min(corinzia_ensemble::SOURCES);
    (0..k)
        .map(|s| {
            let mine: Vec<&(f64, f64)> = d.iter().skip(s).step_by(corinzia_ensemble::SOURCES).collect();
            let c = mine.len() as f64;
            (mine.iter().map(|p| p.0).sum::<f64>() / c, mine.iter().map(|p| p.1).sum::<f64>() / c)
        })
        .collect()
}

/// A section of `players` at `seat`: as [`place`], and each of its
/// sources' direct paths to every microphone (its reflections and
/// reverberation are its whole sound's, from the seat: the early sound
/// and the tail are where a section's breadth matters least, and so cost
/// one set of paths, not one a desk).
pub fn place_section(room: &Room, seat: (f64, f64), players: usize, sample_rate: f64) -> Placement {
    let mut p = place(room, seat, sample_rate);
    if players < 2 {
        return p;
    }
    let mics = all(room);
    p.spread = sources(room, seat, players)
        .into_iter()
        .map(|at| {
            let q = place_among(room, &mics, (at.0, at.1, PLAYER_HEIGHT), Near::HALL, sample_rate);
            q.taps.into_iter().filter(|t| t.direct).collect()
        })
        .collect();
    p
}

/// The drum room as a room (its floor, height and walls; no tree).
pub fn drum_space_room(d: &DrumRoom) -> Room {
    Room { on: d.on, width: d.width, depth: d.depth, height: d.height, reverb_time: d.reverb_time, brightness: d.brightness, tree: d.kit, tree_width: 1.0, mics: [0; 3], extra: vec![], seats: vec![] }
}

/// The drum room's microphones, at most [`MAX_MICS`].
pub fn drum_mics(d: &DrumRoom) -> Vec<Mic> {
    d.mics.iter().take(MAX_MICS).cloned().collect()
}

/// A drum kit in its drum room, heard by the room's microphones (in
/// order): each of its sources' direct sound from where its pieces stand
/// (see `corinzia_ensemble::kit::source_positions`: the kick, the snare,
/// the toms, the hi-hat, the cymbals, each close to its own microphone),
/// its reflections and reverberation from the kit's middle. (The drummer
/// sits behind the kit, at -y, as in `DrumRoom::standard_mics`.)
/// (No air: the room is small and the close microphones close.)
pub fn place_kit(d: &DrumRoom, sample_rate: f64) -> Placement {
    let room = drum_space_room(d);
    let mics = drum_mics(d);
    let mut p = place_among(&room, &mics, (d.kit.0, d.kit.1, DrumRoom::KIT_HEIGHT), Near::CLOSE, sample_rate);
    p.spread = kit_sources(d)
        .into_iter()
        .map(|at| place_among(&room, &mics, at, Near::CLOSE, sample_rate).taps.into_iter().filter(|t| t.direct).collect())
        .collect();
    p
}

/// Where each of a kit's sources is in its drum room (x, y, height).
pub fn kit_sources(d: &DrumRoom) -> Vec<(f64, f64, f64)> {
    corinzia_ensemble::kit::source_positions()
        .iter()
        // (StruckKit's x is the drummer's right, its y away from them.)
        .map(|q| ((d.kit.0 + q[0] as f64).clamp(0.1, d.width - 0.1), (d.kit.1 + q[1] as f64).clamp(0.1, d.depth - 0.1), (q[2] as f64).clamp(0.05, d.height - 0.1)))
        .collect()
}

/// The room's reverberation at this sample rate.
pub fn space(room: &Room, sample_rate: f64) -> Space {
    // The mean free path, 4V/S: the reverberation starts after about one.
    let (w, d, h) = (room.width, room.depth, room.height);
    let path = 4.0 * w * d * h / (2.0 * (w * d + w * h + d * h));
    Space {
        reverb_time: room.reverb_time.max(0.1) as f32,
        brightness: room.brightness.clamp(0.0, 1.0) as f32,
        size: ((w * d * h).cbrt() / 20.0).clamp(0.3, 2.0) as f32,
        predelay: ((path / SPEED * sample_rate) as u32).min(LINE as u32 / 2),
    }
}

/// A player's state in the engine: its delay line and the air filter's;
/// a section's, also one for each of its sources and one for the rest of
/// its sound (heard from its seat).
pub struct Voice {
    line: Vec<f32>,
    at: usize,
    lp: f32,
    /// Its sound at the reflections' rate (see [`Early`]).
    low: Vec<f32>,
    low_at: usize,
    rest: Vec<f32>,
    lines: Vec<Vec<f32>>,
    lps: Vec<f32>,
}

impl Default for Voice {
    fn default() -> Self {
        Voice { line: vec![0.0; LINE], at: 0, lp: 0.0, low: vec![0.0; LINE / EARLY_DIV], low_at: 0, rest: vec![], lines: vec![], lps: vec![] }
    }
}

impl Voice {
    /// Silent again (playback stopped or moved).
    pub fn clear(&mut self) {
        self.line.fill(0.0);
        self.lp = 0.0;
        self.low.fill(0.0);
        self.rest.fill(0.0);
        for l in self.lines.iter_mut() {
            l.fill(0.0);
        }
        self.lps.fill(0.0);
    }

    /// Places the player's sound (its stereo output, summed to the point
    /// source it is, times `gain`) in the room: what each microphone hears
    /// of it is added to `mics`; `reverb` gets its share for the
    /// reverberation (from when the sound reaches the tree). `sources`
    /// (one a source of `p.spread`, else empty): a section's players by
    /// where they sit, part of the stereo output, their direct sound heard
    /// from there instead of from the seat.
    #[allow(clippy::too_many_arguments)]
    /// `low`: each microphone's reflections at the lower rate, `early`'s
    /// block (see [`Early`]; its own, or a thread's to add to it).
    pub fn process(&mut self, p: &Placement, gain: f32, left: &[f32], right: &[f32], sources: &[&[f32]], mics: &mut [Vec<f32>], low: &mut [Vec<f32>], early: &Early, reverb: &mut [f32]) {
        let mask = LINE - 1;
        let n = left.len().min(LINE);
        let start = self.at;
        let spread = !p.spread.is_empty() && sources.len() >= p.spread.len();
        if spread && self.lines.len() < p.spread.len() {
            // (Made the first time a section is placed, as the main line.)
            self.rest.resize(LINE, 0.0);
            self.lines.resize_with(p.spread.len(), || vec![0.0; LINE]);
            self.lps.resize(p.spread.len(), 0.0);
        }
        // The block into the line (through the air), then each path over
        // the whole block: tap by tap, a straight run the compiler can
        // vectorise (split where the ring wraps).
        for f in 0..n {
            let x = 0.5 * (left[f] + right[f]) * gain;
            self.lp = x + p.air * (self.lp - x);
            self.line[(start + f) & mask] = self.lp;
        }
        if spread {
            // Each source through the air too; the rest is what the
            // sources leave of the whole (the filter is linear).
            for f in 0..n {
                self.rest[(start + f) & mask] = self.line[(start + f) & mask];
            }
            for (k, src) in sources.iter().take(p.spread.len()).enumerate() {
                let (line, lp) = (&mut self.lines[k], &mut self.lps[k]);
                for f in 0..n {
                    let x = src.get(f).copied().unwrap_or(0.0) * gain;
                    *lp = x + p.air * (*lp - x);
                    line[(start + f) & mask] = *lp;
                    self.rest[(start + f) & mask] -= *lp;
                }
            }
        }
        // Its sound at the reflections' rate: at each of the block's
        // instants (see `Early`), through the band limit.
        let (low_mask, low_start) = (LINE / EARLY_DIV - 1, self.low_at);
        for (j, &f) in early.instants().iter().enumerate() {
            // (The filter's span as a straight run, unless it wraps.)
            let at = (start + f) & mask;
            let y = if at + 1 >= EARLY_TAPS {
                let w = &self.line[at + 1 - EARLY_TAPS..=at];
                early.h_rev.iter().zip(w).map(|(h, x)| h * x).sum::<f32>()
            } else {
                early.h.iter().enumerate().map(|(k, h)| h * self.line[(at + LINE - k) & mask]).sum::<f32>()
            };
            self.low[(low_start + j) & low_mask] = y;
        }
        let nl = early.count;
        self.low_at = (low_start + nl) & low_mask;
        fn read(line: &[f32], start: usize, n: usize, delay: u32, out: &mut [f32], g: f32) {
            let len = line.len();
            let from = (start + len - delay as usize) & (len - 1);
            let first = (len - from).min(n);
            for (o, x) in out[..first].iter_mut().zip(&line[from..from + first]) {
                *o += x * g;
            }
            for (o, x) in out[first..n].iter_mut().zip(&line[..n - first]) {
                *o += x * g;
            }
        }
        for t in &p.taps {
            if t.direct {
                if let Some(m) = mics.get_mut(t.mic as usize) {
                    let line = if spread { &self.rest } else { &self.line };
                    read(line, start, n, t.delay, m, t.gain);
                }
            } else {
                let d = early.delay(t.delay);
                if let Some(m) = low.get_mut(t.mic as usize) {
                    read(&self.low, low_start, nl, d, m, t.gain);
                }
            }
        }
        if spread {
            for (taps, line) in p.spread.iter().zip(&self.lines) {
                for t in taps {
                    if let Some(m) = mics.get_mut(t.mic as usize) {
                        read(line, start, n, t.delay, m, t.gain);
                    }
                }
            }
        }
        read(&self.line, start, n, p.direct, reverb, p.reverb_send);
        self.at = (start + n) & mask;
    }
}

/// The reflections are heard at a lower rate than the direct sound, by
/// this much: what walls reflect loses its highest octave to them and to
/// the air (here: kept up to 0.45 of the lower rate, 10.8 kHz at 48 kHz),
/// and they are most of a room's paths, so this halves the room's cost.
pub const EARLY_DIV: usize = 2;
/// The band limit's length (samples at the full rate).
const EARLY_TAPS: usize = 16 * EARLY_DIV;

/// The reflections of a room's players, as each microphone hears them, at
/// the lower rate ([`EARLY_DIV`]): every player's reflections are added
/// in, then each microphone's back up to the full rate, once a block.
/// The lower rate's samples fall on every `EARLY_DIV`th sample of the
/// whole playback, alike for every player.
/// The players' reflections are added to buffers of their own, one a
/// microphone (see [`Early::accumulators`]; a thread's each, when they are
/// placed side by side).
pub struct Early {
    /// The band limit (a windowed sinc, its sum 1), and backwards.
    h: Vec<f32>,
    h_rev: Vec<f32>,
    /// Each microphone's latest samples at the lower rate (for going back up).
    hist: Vec<Vec<f32>>,
    hist_at: usize,
    /// Samples played so far (the lower rate's place), and this block's
    /// instants (offsets in it) and their count.
    clock: u64,
    at: Vec<usize>,
    pub count: usize,
}

impl Early {
    pub fn new(max_frames: usize) -> Early {
        let c = (EARLY_TAPS - 1) as f64 / 2.0;
        let fc = 0.45 / EARLY_DIV as f64;
        let mut h: Vec<f32> = (0..EARLY_TAPS)
            .map(|k| {
                let x = k as f64 - c;
                let sinc = if x.abs() < 1e-9 { 2.0 * fc } else { (2.0 * std::f64::consts::PI * fc * x).sin() / (std::f64::consts::PI * x) };
                let w = 0.42 - 0.5 * (2.0 * std::f64::consts::PI * k as f64 / (EARLY_TAPS - 1) as f64).cos() + 0.08 * (4.0 * std::f64::consts::PI * k as f64 / (EARLY_TAPS - 1) as f64).cos();
                (sinc * w) as f32
            })
            .collect();
        let sum: f32 = h.iter().sum();
        h.iter_mut().for_each(|v| *v /= sum);
        let m = max_frames / EARLY_DIV + 2;
        let h_rev = h.iter().rev().copied().collect();
        Early { h, h_rev, hist: (0..MAX_MICS).map(|_| vec![0.0; (EARLY_TAPS / EARLY_DIV).next_power_of_two()]).collect(), hist_at: 0, clock: 0, at: Vec::with_capacity(m), count: 0 }
    }

    /// The block's instants (offsets) at the lower rate.
    pub fn instants(&self) -> &[usize] {
        &self.at
    }

    /// A path of `delay` samples (full rate) at the lower rate: less the
    /// band limit's latency, going down and back up.
    pub fn delay(&self, delay: u32) -> u32 {
        ((delay as usize).saturating_sub(EARLY_TAPS - 1) / EARLY_DIV) as u32
    }

    /// A new block of `frames`: its instants.
    pub fn begin(&mut self, frames: usize) {
        self.at.clear();
        let d = EARLY_DIV as u64;
        for f in 0..frames {
            if (self.clock + f as u64) % d == d - 1 {
                self.at.push(f);
            }
        }
        self.count = self.at.len();
    }

    /// The block's stretch of each of `low` silent.
    pub fn silence(&self, low: &mut [Vec<f32>]) {
        for m in low.iter_mut() {
            m[..self.count].fill(0.0);
        }
    }

    /// Each of the first `n` microphones' reflections (`low`) back at the
    /// full rate, added to `mics` (`frames` each); the clock on.
    pub fn finish(&mut self, low: &[Vec<f32>], mics: &mut [Vec<f32>], n: usize, frames: usize) {
        let len = self.hist[0].len();
        let per = EARLY_TAPS / EARLY_DIV;
        let gain = EARLY_DIV as f32;
        let d = EARLY_DIV as u64;
        for (k, out) in mics.iter_mut().enumerate().take(n) {
            let (hist, low) = (&mut self.hist[k], &low[k]);
            let mut at = self.hist_at;
            let mut j = 0;
            for (f, o) in out.iter_mut().enumerate().take(frames) {
                let g = self.clock + f as u64;
                if g % d == d - 1 {
                    hist[at & (len - 1)] = low[j];
                    at += 1;
                    j += 1;
                }
                // The newest instant at or before this sample, and how far.
                let r = ((g + 1) % d) as usize;
                let mut y = 0.0;
                for i in 0..per {
                    y += self.h[r + i * EARLY_DIV] * hist[(at + len - 1 - i) & (len - 1)];
                }
                *o += y * gain;
            }
        }
        self.hist_at += self.count;
        self.clock += frames as u64;
    }

    /// Buffers for a thread's share of the reflections (as [`Early::mics`]).
    pub fn accumulators(max_frames: usize) -> Vec<Vec<f32>> {
        (0..MAX_MICS).map(|_| vec![0.0; max_frames / EARLY_DIV + 2]).collect()
    }

    /// Silent again.
    pub fn clear(&mut self) {
        for h in self.hist.iter_mut() {
            h.fill(0.0);
        }
    }
}

/// The shared reverberation: eight delay lines feeding back through a
/// Householder matrix, each line losing what the reverberation time asks
/// for its length: at low frequencies the room's reverberation time, at
/// high ones a shorter time by the walls' dullness and the air ([`high_time`]),
/// both exact for every line's length (a one-pole absorption filter, Jot).
pub struct Reverb {
    lines: [Vec<f32>; 8],
    at: [usize; 8],
    len: [usize; 8],
    gain: [f32; 8],
    lp: [f32; 8],
    damp: [f32; 8],
    pre: Vec<f32>,
    pre_at: usize,
    pre_len: usize,
    set: Option<Space>,
}

/// The reverberation time at high frequencies (≈ 4 kHz and up) for a room
/// of `reverb_time` at low ones: the walls absorb more of the highs the
/// duller they are, and the air takes its share (a stone hall keeps about
/// 0.8 of its time, a curtained one about 0.4).
pub fn high_time(reverb_time: f64, brightness: f64) -> f64 {
    reverb_time * (0.4 + 0.4 * brightness.clamp(0.0, 1.0))
}

/// The lines' lengths at size 1 (samples at 48 kHz; mutually prime).
const LENGTHS: [usize; 8] = [1543, 1747, 1907, 2111, 2311, 2531, 2713, 2939];

impl Default for Reverb {
    fn default() -> Self {
        Reverb { lines: std::array::from_fn(|_| vec![0.0; 2939 * 4 + 1]), at: [0; 8], len: LENGTHS, gain: [0.0; 8], lp: [0.0; 8], damp: [0.0; 8], pre: vec![0.0; LINE], pre_at: 0, pre_len: 1, set: None }
    }
}

impl Reverb {
    /// Silent again (playback stopped or moved).
    pub fn clear(&mut self) {
        for l in self.lines.iter_mut() {
            l.fill(0.0);
        }
        self.pre.fill(0.0);
        self.lp = [0.0; 8];
    }

    // (Eight parallel lines, walked together by index.)
    #[allow(clippy::needless_range_loop)]
    /// Sets the room (cheap when unchanged).
    pub fn set(&mut self, s: Space, sample_rate: f64) {
        if self.set == Some(s) {
            return;
        }
        self.set = Some(s);
        let k = s.size as f64 * sample_rate / 48_000.0;
        for i in 0..8 {
            self.len[i] = ((LENGTHS[i] as f64 * k) as usize).clamp(64, self.lines[i].len() - 1);
            // −60 dB over the reverberation time: this much a pass.
            let pass = |t: f64| 10f64.powf(-3.0 * self.len[i] as f64 / (t * sample_rate));
            let (low, high) = (pass(s.reverb_time as f64), pass(high_time(s.reverb_time as f64, s.brightness as f64)));
            self.gain[i] = low as f32;
            // DC gain `low`, Nyquist gain `high`: b = (1 − r)/(1 + r), r = high/low.
            let r = high / low;
            self.damp[i] = ((1.0 - r) / (1.0 + r)) as f32;
            self.at[i] %= self.len[i];
        }
        self.pre_len = (s.predelay as usize).clamp(1, LINE - 1);
        self.pre_at %= self.pre_len;
    }

    // (Eight parallel lines, walked together by index.)
    #[allow(clippy::needless_range_loop)]
    /// The reverberation of `input` (mono) as each microphone hears it
    /// (each by its row of `mix`, see [`reverb_mix`]), added to `mics`.
    pub fn process(&mut self, input: &[f32], mix: &[[f32; 8]], mics: &mut [Vec<f32>]) {
        if self.set.is_none() {
            return;
        }
        for f in 0..input.len() {
            let x = self.pre[self.pre_at];
            self.pre[self.pre_at] = input[f];
            self.pre_at = (self.pre_at + 1) % self.pre_len;
            let mut out = [0.0f32; 8];
            for i in 0..8 {
                let y = self.lines[i][self.at[i]];
                // The walls' damping, then the line's loss.
                self.lp[i] = y + self.damp[i] * (self.lp[i] - y);
                out[i] = self.lp[i] * self.gain[i];
            }
            // Householder feedback: y − (2/8)·Σy keeps the energy.
            let sum: f32 = out.iter().sum::<f32>() * 0.25;
            for i in 0..8 {
                let v = out[i] - sum + x * 0.35;
                self.lines[i][self.at[i]] = v;
                self.at[i] = (self.at[i] + 1) % self.len[i];
            }
            for (m, w) in mics.iter_mut().zip(mix) {
                m[f] += (0..8).map(|i| out[i] * w[i]).sum::<f32>();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hall() -> Room {
        Room::of_kind(2)
    }

    /// The energy reaching the left and right microphones.
    fn energy(taps: &[Tap]) -> (f32, f32) {
        let e = |m: u8| taps.iter().filter(|t| t.mic == m).map(|t| t.gain * t.gain).sum::<f32>();
        (e(0), e(2))
    }

    /// The direct path to microphone `m` (its first tap).
    fn first(p: &Placement, m: u8) -> Tap {
        *p.taps.iter().find(|t| t.mic == m).unwrap()
    }


    #[test]
    fn a_kit_is_heard_from_each_of_its_drums() {
        let d = DrumRoom { mics: DrumRoom::of_kind(1).standard_mics().into_iter().map(|(m, _, _)| m).collect(), ..DrumRoom::of_kind(1) };
        let p = place_kit(&d, 48_000.0);
        assert_eq!(p.spread.len(), corinzia_ensemble::SOURCES);
        assert!(p.spread.iter().all(|t| t.len() == d.mics.len() && t.iter().all(|t| t.direct)));
        // The kick (source 0) is loudest in the kick's microphone (0), the
        // snare (1) in the snare's (1), the hi-hat (4) in the hi-hat's (2).
        for (source, mic) in [(0, 0), (1, 1), (4, 2)] {
            let g = |s: usize| p.spread[s].iter().find(|t| t.mic as usize == mic).map_or(0.0, |t| t.gain);
            assert!((0..corinzia_ensemble::SOURCES).all(|s| s == source || g(s) <= g(source)), "source {source} in mic {mic}: {:?}", (0..8).map(g).collect::<Vec<_>>());
        }
    }
    #[test]
    fn the_early_sound_has_every_path_off_one_and_two_surfaces() {
        let room = hall();
        let src = (room.width * 0.3, room.depth * 0.4, PLAYER_HEIGHT);
        let im = images(&room, src);
        let count = |b| im.iter().filter(|i| i.3 == b).count();
        assert_eq!((im.len(), count(0), count(1), count(2)), (25, 1, 6, 18));
        // Each image is as far from the source as its bounces put it: off
        // the floor and the left wall, mirrored in both.
        assert!(im.iter().any(|&(x, y, z, b)| b == 2 && (x + src.0).abs() < 1e-9 && (y - src.1).abs() < 1e-9 && (z + src.2).abs() < 1e-9));
        // No image twice.
        for (a, i) in im.iter().enumerate() {
            assert!(im[a + 1..].iter().all(|j| (i.0 - j.0).abs() + (i.1 - j.1).abs() + (i.2 - j.2).abs() > 1e-9));
        }
        // Heard: second-order paths arrive later and quieter than the direct one.
        let p = place(&room, (src.0, src.1), 48_000.0);
        let d = first(&p, 1);
        assert!(p.taps.iter().filter(|t| t.mic == 1).count() > 7);
        assert!(p.taps.iter().filter(|t| t.mic == 1).all(|t| t.delay >= d.delay && t.gain <= d.gain));
    }

    #[test]
    fn a_section_sits_at_desks_facing_the_podium_and_is_heard_from_each() {
        let room = hall();
        let (tx, ty) = room.tree;
        // First violins, to the conductor's left.
        let seat = (tx - 5.0, ty - 4.0);
        let d = desks(&room, seat, 16);
        assert_eq!(d.len(), 8);
        // Centred on the seat; the front row nearer the podium than the back.
        let (cx, cy) = (d.iter().map(|p| p.0).sum::<f64>() / 8.0, d.iter().map(|p| p.1).sum::<f64>() / 8.0);
        assert!((cx - seat.0).abs() < 1e-9 && (cy - seat.1).abs() < 1e-9);
        let to = |p: &(f64, f64)| ((p.0 - tx).powi(2) + (p.1 - (ty - 1.0)).powi(2)).sqrt();
        assert!(to(&d[0]) + 1.0 < to(&d[7]), "{} {}", to(&d[0]), to(&d[7]));
        // About 4.4 m across and 2.4 m deep: a section's breadth.
        let span = d.iter().map(|a| d.iter().map(|b| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()).fold(0.0, f64::max)).fold(0.0, f64::max);
        assert!((3.0..6.0).contains(&span), "{span}");
        // Past eight desks, sources share them (the middle of theirs).
        assert_eq!(sources(&room, seat, 32).len(), corinzia_ensemble::SOURCES);
        assert_eq!(sources(&room, seat, 5).len(), 3);
        // Each source its own direct path to every microphone, at its own time;
        // a soloist none.
        let p = place_section(&room, seat, 16, 48_000.0);
        assert_eq!(p.spread.len(), 8);
        assert!(p.spread.iter().all(|t| t.len() == 3 && t.iter().all(|t| t.direct)));
        let left = |k: usize| p.spread[k][0].delay as i64 - p.spread[k][2].delay as i64;
        assert!((0..8).map(left).max().unwrap() - (0..8).map(left).min().unwrap() > 48, "the desks are apart in time");
        assert!(place_section(&room, seat, 1, 48_000.0).spread.is_empty());
    }

    /// A section heard from its desks: when they all play the same, the
    /// tree hears the whole section's direct sound from each desk (the
    /// rest, from its seat, silent).
    #[test]
    fn a_spread_section_takes_its_direct_sound_from_its_desks() {
        let room = hall();
        let (tx, ty) = room.tree;
        let p = place_section(&room, (tx - 5.0, ty - 4.0), 4, 48_000.0);
        let n = 4096;
        let mut x = vec![0.0f32; n];
        x[0] = 1.0;
        let half: Vec<f32> = x.iter().map(|v| v * 0.5).collect();
        let srcs: Vec<&[f32]> = vec![&half, &half];
        let mut mics = vec![vec![0.0f32; n]; 3];
        let mut rv = vec![0.0f32; n];
        let p = Placement { air: 0.0, ..p };
        let mut early = Early::new(n);
        early.begin(n);
        let mut low = Early::accumulators(n);
        Voice::default().process(&p, 1.0, &x, &x, &srcs, &mut mics, &mut low, &early, &mut rv);
        // Each desk's direct arrival at the left microphone, half as loud.
        for t in p.spread.iter().map(|s| s[0]) {
            assert!((mics[0][t.delay as usize] - 0.5 * t.gain).abs() < 0.05 * t.gain, "{} {}", mics[0][t.delay as usize], t.gain);
        }
        // Nothing at the seat's own direct arrival (unless a desk's lands
        // there; the reflections are added later, in `Early::finish`).
        let seat = p.taps.iter().find(|t| t.mic == 0 && t.direct).unwrap();
        if p.spread.iter().all(|s| s[0].delay.abs_diff(seat.delay) > 1) {
            assert!(mics[0][seat.delay as usize].abs() < 1e-6);
        }
    }

    /// The reflections at the lower rate: a path of a given delay comes
    /// back up at that delay (within a sample), as loud, for every phase
    /// of the playback's clock; highs above the band limit gone.
    #[test]
    fn reflections_at_the_lower_rate_arrive_on_time_and_as_loud() {
        let room = hall();
        let (tx, ty) = room.tree;
        let base = place(&room, (tx - 3.0, ty - 5.0), 48_000.0);
        let r = *base.taps.iter().find(|t| t.mic == 1 && !t.direct).unwrap();
        let p = Placement { taps: vec![Tap { gain: 1.0, ..r }], air: 0.0, reverb_send: 0.0, spread: vec![], ..base };
        for skew in 0..EARLY_DIV {
            let n = 4096;
            let mut early = Early::new(n);
            // Some playback before (the clock's phase).
            let mut low = Early::accumulators(n);
            early.begin(skew);
            early.finish(&low, &mut vec![vec![0.0; n]; 3], 3, skew);
            // A smooth pulse (within the band).
            let x: Vec<f32> = (0..n).map(|f| (-((f as f32 - 64.0) / 6.0).powi(2)).exp()).collect();
            let mut mics = vec![vec![0.0f32; n]; 3];
            let mut rv = vec![0.0f32; n];
            early.begin(n);
            early.silence(&mut low);
            Voice::default().process(&p, 1.0, &x, &x, &[], &mut mics, &mut low, &early, &mut rv);
            early.finish(&low, &mut mics, 3, n);
            let y = &mics[1];
            let peak = (0..n).max_by(|a, b| y[*a].total_cmp(&y[*b])).unwrap();
            assert!((peak as i64 - 64 - r.delay as i64).abs() <= 1, "skew {skew}: at {peak}, {} expected", 64 + r.delay);
            assert!((y[peak] - 1.0).abs() < 0.05, "skew {skew}: {}", y[peak]);
        }
        // A tone past the band limit: gone.
        let n = 8192;
        let mut early = Early::new(n);
        let x: Vec<f32> = (0..n).map(|f| (f as f32 * 0.48 * std::f32::consts::TAU).sin()).collect();
        let mut mics = vec![vec![0.0f32; n]; 3];
        let mut low = Early::accumulators(n);
        early.begin(n);
        Voice::default().process(&p, 1.0, &x, &x, &[], &mut mics, &mut low, &early, &mut vec![0.0; n]);
        early.finish(&low, &mut mics, 3, n);
        let tail = &mics[1][n / 2..];
        assert!(tail.iter().map(|v| v * v).sum::<f32>() / (tail.len() as f32) < 1e-4);
    }

    #[test]
    fn a_player_on_the_left_is_heard_on_the_left_and_sooner_there() {
        let room = hall();
        let (cx, cy) = room.tree;
        let p = place(&room, (cx - 6.0, cy - 4.0), 48_000.0);
        let (l, r) = energy(&p.taps);
        assert!(l > 1.3 * r, "{l} {r}");
        // The direct path to the left microphone comes before the right's.
        let direct = |m: u8| p.taps.iter().find(|t| t.mic == m).unwrap().delay;
        assert!(direct(0) < direct(2));
        // In the middle: as loud on both sides.
        let (l, r) = energy(&place(&room, (cx, cy - 4.0), 48_000.0).taps);
        assert!((l - r).abs() < 0.01 * l);
    }

    #[test]
    fn the_highs_die_away_sooner_in_a_duller_room() {
        // An impulse: its tail's high band against its low, late on.
        let tail = |brightness: f32| {
            let mut rv = Reverb::default();
            rv.set(Space { reverb_time: 2.0, brightness, size: 1.0, predelay: 1 }, 48_000.0);
            let mut x = vec![0.0f32; 96_000];
            x[0] = 1.0;
            let mut mics = vec![vec![0.0f32; 96_000]];
            rv.process(&x, &[[1.0; 8]], &mut mics);
            let y = &mics[0][48_000..];
            let low: f32 = y.windows(8).map(|w| w.iter().sum::<f32>().powi(2)).sum();
            let high: f32 = y.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
            high / low
        };
        assert!(tail(0.1) < tail(0.9) * 0.5, "{} {}", tail(0.1), tail(0.9));
        assert!((high_time(2.0, 0.0) - 0.8).abs() < 1e-9 && high_time(2.0, 1.0) < 2.0);
    }

    #[test]
    fn farther_players_are_quieter_later_duller_and_more_reverberant() {
        let room = hall();
        let (cx, cy) = room.tree;
        let near = place(&room, (cx, cy - 2.0), 48_000.0);
        let far = place(&room, (cx, cy - 14.0), 48_000.0);
        assert!(first(&far, 1).gain < first(&near, 1).gain / 3.0, "the direct sound falls with distance");
        assert!(first(&far, 1).delay > first(&near, 1).delay + 1000);
        assert!(far.air > near.air, "the air takes more highs");
        // The direct sound against the (equal) reverberation send.
        assert!(first(&far, 1).gain / far.reverb_send < first(&near, 1).gain / near.reverb_send);
        // Sound takes 2.91 ms a metre (at 20 °C), along the true path from
        // the middle microphone (above the players) to each.
        let [_, (mx, my), _] = microphones(&room);
        let path = |y: f64| ((cx - mx).powi(2) + (y - my).powi(2) + (MIC_HEIGHT - PLAYER_HEIGHT).powi(2)).sqrt();
        let ms = (first(&far, 1).delay - first(&near, 1).delay) as f64 / 48.0;
        let expected = (path(cy - 14.0) - path(cy - 2.0)) / SPEED * 1000.0;
        assert!((ms - expected).abs() < 0.05, "{ms} ms against {expected} ms");
    }

    #[test]
    fn livelier_rooms_reflect_more_and_ring_longer() {
        let studio = Room::of_kind(0);
        let church = Room::of_kind(3);
        assert!(reflection(&church) > reflection(&studio));
        assert!(critical_distance(&church) > 0.5 && critical_distance(&studio) > 0.5);
        // The reverberation decays by about its time: −60 dB in RT.
        let sr = 48_000.0;
        for room in [studio, church] {
            let mut rv = Reverb::default();
            rv.set(space(&room, sr), sr);
            let n = (room.reverb_time * sr) as usize + 48_000;
            let mut input = vec![0.0f32; n];
            input[0] = 1.0;
            let mut mics = [vec![0.0; n], vec![0.0; n], vec![0.0; n]];
            rv.process(&input, &reverb_mix(&all(&room)), &mut mics);
            let l = &mics[0];
            let rms = |a: &[f32]| (a.iter().map(|x| x * x).sum::<f32>() / a.len() as f32).sqrt();
            let early = rms(&l[..9600]);
            let at_rt = (room.reverb_time * sr) as usize;
            let late = rms(&l[at_rt..at_rt + 9600]);
            let db = 20.0 * (late / early).log10();
            assert!((-75.0..-40.0).contains(&db), "{db} dB after the reverberation time");
        }
    }

    fn with(room: &Room, m: Mic) -> Room {
        Room { extra: vec![m], ..room.clone() }
    }

    /// The direct path's gain to microphone `k` (the first image).
    fn direct_gain(p: &Placement, k: u8) -> f32 {
        p.taps.iter().filter(|t| t.mic == k).min_by_key(|t| t.delay).map(|t| t.gain).unwrap_or(0.0)
    }

    #[test]
    fn a_cardioid_hears_what_it_faces_and_a_figure_8_nothing_at_its_side() {
        let room = hall();
        let (cx, cy) = room.tree;
        let at = |aim: f64, pattern: f64| Mic { name: "M".into(), x: cx, y: cy, height: PLAYER_HEIGHT, aim: aim.to_radians(), pattern, bus: 0 };
        let seat = (cx, cy - 5.0);
        let front = place(&with(&room, at(0.0, Mic::CARDIOID)), seat, 48_000.0);
        let facing = direct_gain(&front, 3);
        let when = front.taps.iter().filter(|t| t.mic == 3).map(|t| t.delay).min().unwrap();
        let back = place(&with(&room, at(180.0, Mic::CARDIOID)), seat, 48_000.0);
        let away = back.taps.iter().filter(|t| t.mic == 3 && t.delay == when).map(|t| t.gain).sum::<f32>();
        assert!(facing > 0.5 && away.abs() < 0.01 * facing, "{facing} {away}");
        // A figure-8 sideways: the player in its null, the path dropped.
        let side = place(&with(&room, at(90.0, Mic::FIGURE_8)), seat, 48_000.0);
        assert!(!side.taps.iter().any(|t| t.mic == 3 && t.delay == when));
        // An omni hears the same from everywhere.
        let omni = direct_gain(&place(&with(&room, at(180.0, Mic::OMNI)), seat, 48_000.0), 3);
        assert!((omni - facing / 1.0).abs() < 0.02 * omni);
    }

    #[test]
    fn a_hall_pair_is_wetter_than_the_tree_and_patterns_take_less_reverberation() {
        let room = hall();
        let (cx, cy) = room.tree;
        let far = Mic { name: "Hall".into(), x: cx, y: cy + 12.0, height: 4.5, aim: 0.0, pattern: Mic::OMNI, bus: 0 };
        let p = place(&with(&room, far.clone()), (cx, cy - 5.0), 48_000.0);
        // The direct sound falls with distance; the reverberation does not.
        assert!(direct_gain(&p, 3) < 0.6 * direct_gain(&p, 1));
        let mix = reverb_mix(&all(&with(&room, Mic { pattern: Mic::CARDIOID, ..far })));
        let e = |w: &[f32; 8]| w.iter().map(|x| x * x).sum::<f32>();
        assert!((e(&mix[0]) - e(&mix[1])).abs() < 1e-6, "the tree's three alike");
        assert!((e(&mix[3]) / e(&mix[0]) - 1.0 / 3.0).abs() < 0.01, "a cardioid takes a third");
    }

    #[test]
    fn coincident_pairs_place_players_by_level() {
        let room = hall();
        let (cx, cy) = room.tree;
        let mic = |aim: f64| Mic { name: "XY".into(), x: cx, y: cy, height: MIC_HEIGHT, aim: aim.to_radians(), pattern: Mic::CARDIOID, bus: 0 };
        let r = Room { extra: vec![mic(-45.0), mic(45.0)], ..room.clone() };
        let p = place(&r, (cx - 5.0, cy - 5.0), 48_000.0);
        let (l, rr) = (direct_gain(&p, 3), direct_gain(&p, 4));
        assert!(l > 1.5 * rr, "{l} {rr}");
        // Coincident: both at the same moment.
        let d = |k| p.taps.iter().filter(|t| t.mic == k).map(|t| t.delay).min().unwrap();
        assert_eq!(d(3), d(4));
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    /// The room at its busiest: a full orchestra (five string sections
    /// spread over their desks, 16 14 12 10 8, and 30 players more), every
    /// microphone of the room in use (32), a second of audio in 256-sample
    /// blocks, the reverberation included.
    /// `cargo test --release -p corinzia-audio full_orchestra -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn full_orchestra_every_microphone() {
        let sr = 48_000.0;
        let mut room = Room::of_kind(2);
        let (cx, cy) = room.tree;
        room.extra = (0..MAX_MICS - 3).map(|k| Mic { name: "M".into(), x: 2.0 + (k % 10) as f64 * 1.5, y: cy + (k / 10) as f64 * 3.0, height: 4.0, aim: 0.0, pattern: 0.5, bus: 0 }).collect();
        let mics_n = all(&room).len();
        let mut players: Vec<(Placement, usize)> = Vec::new();
        for (k, n) in [16usize, 14, 12, 10, 8].into_iter().enumerate() {
            let a = (-60.0 + 30.0 * k as f64).to_radians();
            players.push((place_section(&room, (cx + 7.0 * a.sin(), cy - 1.0 - 7.0 * a.cos()), n, sr), n));
        }
        for k in 0..30 {
            players.push((place(&room, (cx - 7.0 + (k % 10) as f64 * 1.5, cy - 10.0 - (k / 10) as f64 * 1.5), sr), 1));
        }
        let block = 256;
        let (l, r) = (vec![0.1f32; block], vec![0.1f32; block]);
        let src = vec![0.02f32; block];
        let srcs: Vec<&[f32]> = (0..corinzia_ensemble::SOURCES).map(|_| &src[..]).collect();
        let mut mics: Vec<Vec<f32>> = (0..mics_n).map(|_| vec![0.0; block]).collect();
        let mut rin = vec![0.0f32; block];
        let mut voices: Vec<Voice> = players.iter().map(|_| Voice::default()).collect();
        let mut rv = Reverb::default();
        rv.set(space(&room, sr), sr);
        let mut early = Early::new(block);
        let mut low = Early::accumulators(block);
        let mix = reverb_mix(&all(&room));
        let taps: usize = players.iter().map(|(p, _)| p.taps.len() + p.spread.iter().map(|s| s.len()).sum::<usize>()).sum();
        let mut run = |spread: bool| {
            let t = std::time::Instant::now();
            for _ in 0..(sr as usize / block) {
                for m in mics.iter_mut() {
                    m.fill(0.0);
                }
                rin.fill(0.0);
                early.begin(block);
                early.silence(&mut low);
                for ((p, _), v) in players.iter().zip(voices.iter_mut()) {
                    v.process(p, 1.0, &l, &r, if spread { &srcs } else { &[] }, &mut mics, &mut low, &early, &mut rin);
                }
                early.finish(&low, &mut mics, mics_n, block);
                rv.process(&rin, &mix, &mut mics);
            }
            t.elapsed().as_secs_f64() * 1000.0
        };
        let point = run(false);
        let spread = run(true);
        println!("{} players, {mics_n} mics, {taps} paths: {point:.1} ms a second as points, {spread:.1} ms with the sections spread ({:.1}% of a core)", players.iter().map(|p| p.1).sum::<usize>(), spread / 10.0);
    }
    /// `cargo test --release -p corinzia-audio bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn cost_per_microphone() {
        let room = Room::of_kind(2);
        let (cx, cy) = room.tree;
        let n = 48_000;
        let (l, r) = (vec![0.1f32; n], vec![0.1f32; n]);
        let mut rin = vec![0.0f32; n];
        for extra in [0usize, 4, 10, 29] {
            let mut rm = room.clone();
            rm.extra = (0..extra).map(|k| Mic { name: "M".into(), x: 2.0 + k as f64 * 0.8, y: cy + 3.0, height: 4.0, aim: 0.0, pattern: 0.5, bus: 0 }).collect();
            let p = place(&rm, (cx - 3.0, cy - 5.0), 48_000.0);
            let mut mics: Vec<Vec<f32>> = (0..MAX_MICS).map(|_| vec![0.0; n]).collect();
            let mut v = Voice::default();
            let t = std::time::Instant::now();
            for _ in 0..10 {
                let mut early = Early::new(n);
            let mut low = Early::accumulators(n);
            early.begin(n);
            v.process(&p, 1.0, &l, &r, &[], &mut mics, &mut low, &early, &mut rin);
            early.finish(&low, &mut mics, 3 + extra, n);
            }
            let us = t.elapsed().as_secs_f64() * 1e6 / 10.0;
            println!("{} mics, {} taps: {us:.0} µs per player per second of audio ({:.3}% of a core)", 3 + extra, p.taps.len(), us / 1e4);
        }
    }
}
