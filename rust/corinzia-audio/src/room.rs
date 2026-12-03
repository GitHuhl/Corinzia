//! The virtual room: players placed on a floor plan, heard through a
//! three-microphone tree (left, centre, right omnis over the conductor).
//!
//! Each player is a point source. Its sound reaches each microphone along
//! the direct path and, mirrored in the four walls and the floor (first-
//! order image sources), as reflections: each path arrives after its
//! travel time, quieter with distance (1/r) and by the wall's absorption.
//! Each microphone is a channel of its own in the mixer (a bus, panned
//! left, centre and right by default): the ensemble is heard out of them,
//! so the stereo image comes from the arrival times and levels at the
//! microphones, as in a recording, not from a pan.
//! What follows the first reflections is a shared reverberation (a
//! feedback delay network) whose decay is the room's reverberation time;
//! each player feeds it so that its direct sound and the reverberation are
//! equally loud at the room's critical distance.

use corinzia_model::Room;

/// The speed of sound in air at 20 °C (m/s): 331.3 + 0.606·T.
pub const SPEED: f64 = 331.3 + 0.606 * 20.0;
/// Each player's delay line (samples; a power of two): the longest path
/// it can hold (0.34 s at 48 kHz, longer paths are cut to it).
pub const LINE: usize = 1 << 14;
/// The distance at which a player is heard at the fader's level (m).
const REFERENCE: f64 = 3.0;
/// Microphones and players above the floor (m).
const MIC_HEIGHT: f64 = 3.2;
const PLAYER_HEIGHT: f64 = 1.2;

/// One path from a player to a microphone (0 left, 1 centre, 2 right):
/// after `delay` samples, this much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub delay: u32,
    pub mic: u8,
    pub gain: f32,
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
    let mics = microphones(room);
    let r = reflection(room);
    // The images of the source: itself, mirrored in the four walls (x = 0,
    // x = width, y = 0, y = depth) and in the floor, with how many
    // reflections each took.
    let (sx, sy) = seat;
    let images = [
        (sx, sy, PLAYER_HEIGHT, 0),
        (-sx, sy, PLAYER_HEIGHT, 1),
        (2.0 * room.width - sx, sy, PLAYER_HEIGHT, 1),
        (sx, -sy, PLAYER_HEIGHT, 1),
        (sx, 2.0 * room.depth - sy, PLAYER_HEIGHT, 1),
        (sx, sy, -PLAYER_HEIGHT, 1),
    ];
    let mut taps = Vec::with_capacity(mics.len() * images.len());
    for (m, &(mx, my)) in mics.iter().enumerate() {
        for &(ix, iy, iz, bounces) in &images {
            let d = ((ix - mx).powi(2) + (iy - my).powi(2) + (iz - MIC_HEIGHT).powi(2)).sqrt().max(0.5);
            let g = ((REFERENCE / d).min(2.0) * r.powi(bounces)) as f32;
            let delay = ((d / SPEED * sample_rate).round() as u32).min(LINE as u32 - 1);
            taps.push(Tap { delay, mic: m as u8, gain: g });
        }
    }
    // The air takes the highs over distance: about 1 dB a metre at 10 kHz,
    // here a gentle low-pass falling from 20 kHz.
    let (cx, cy) = room.tree;
    let dist = ((sx - cx).powi(2) + (sy - cy).powi(2)).sqrt();
    let cutoff = (20_000.0 / (1.0 + dist / 15.0)).min(sample_rate * 0.45);
    let air = (-2.0 * std::f64::consts::PI * cutoff / sample_rate).exp() as f32;
    // Direct sound at the reference distance is 1; the reverberation
    // matches the direct sound at the critical distance.
    let reverb_send = (REFERENCE / critical_distance(room)).min(2.0) as f32 * 0.5;
    let direct = taps.iter().map(|t| t.delay).min().unwrap_or(0);
    Placement { taps, air, reverb_send, direct }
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

/// A player's state in the engine: its delay line and the air filter's.
pub struct Voice {
    line: Vec<f32>,
    at: usize,
    lp: f32,
}

impl Default for Voice {
    fn default() -> Self {
        Voice { line: vec![0.0; LINE], at: 0, lp: 0.0 }
    }
}

impl Voice {
    /// Silent again (playback stopped or moved).
    pub fn clear(&mut self) {
        self.line.fill(0.0);
        self.lp = 0.0;
    }

    /// Places the player's sound (its stereo output, summed to the point
    /// source it is, times `gain`: 0 when muted) in the room: what each
    /// microphone hears of it is added to `mics`; `reverb` gets its share
    /// for the reverberation (from when the sound reaches the tree).
    pub fn process(&mut self, p: &Placement, gain: f32, left: &[f32], right: &[f32], mics: &mut [Vec<f32>; 3], reverb: &mut [f32]) {
        let mask = LINE - 1;
        for f in 0..left.len() {
            let x = 0.5 * (left[f] + right[f]) * gain;
            self.lp = x + p.air * (self.lp - x);
            self.line[self.at] = self.lp;
            for t in &p.taps {
                mics[t.mic as usize][f] += self.line[(self.at + LINE - t.delay as usize) & mask] * t.gain;
            }
            reverb[f] += self.line[(self.at + LINE - p.direct as usize) & mask] * p.reverb_send;
            self.at = (self.at + 1) & mask;
        }
    }
}

/// The shared reverberation: eight delay lines feeding back through a
/// Householder matrix, each line losing what the reverberation time asks
/// for its length, its highs damped by the walls' dullness.
pub struct Reverb {
    lines: [Vec<f32>; 8],
    at: [usize; 8],
    len: [usize; 8],
    gain: [f32; 8],
    lp: [f32; 8],
    damp: f32,
    pre: Vec<f32>,
    pre_at: usize,
    pre_len: usize,
    set: Option<Space>,
}

/// The lines' lengths at size 1 (samples at 48 kHz; mutually prime).
const LENGTHS: [usize; 8] = [1543, 1747, 1907, 2111, 2311, 2531, 2713, 2939];

impl Default for Reverb {
    fn default() -> Self {
        Reverb { lines: std::array::from_fn(|_| vec![0.0; 2939 * 4 + 1]), at: [0; 8], len: LENGTHS, gain: [0.0; 8], lp: [0.0; 8], damp: 0.0, pre: vec![0.0; LINE], pre_at: 0, pre_len: 1, set: None }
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
            self.gain[i] = 10f64.powf(-3.0 * self.len[i] as f64 / (s.reverb_time as f64 * sample_rate)) as f32;
            self.at[i] %= self.len[i];
        }
        self.damp = 0.15 + 0.6 * (1.0 - s.brightness);
        self.pre_len = (s.predelay as usize).clamp(1, LINE - 1);
        self.pre_at %= self.pre_len;
    }

    // (Eight parallel lines, walked together by index.)
    #[allow(clippy::needless_range_loop)]
    /// The reverberation of `input` (mono) as each microphone hears it
    /// (differently mixed lines: uncorrelated), added to `mics`.
    pub fn process(&mut self, input: &[f32], mics: &mut [Vec<f32>; 3]) {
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
                self.lp[i] = y + self.damp * (self.lp[i] - y);
                out[i] = self.lp[i] * self.gain[i];
            }
            // Householder feedback: y − (2/8)·Σy keeps the energy.
            let sum: f32 = out.iter().sum::<f32>() * 0.25;
            for i in 0..8 {
                let v = out[i] - sum + x * 0.35;
                self.lines[i][self.at[i]] = v;
                self.at[i] = (self.at[i] + 1) % self.len[i];
            }
            mics[0][f] += (out[0] - out[2] + out[4] - out[6]) * 0.5;
            mics[1][f] += (out[0] + out[1] - out[4] - out[5]) * 0.5;
            mics[2][f] += (out[1] - out[3] + out[5] - out[7]) * 0.5;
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

    #[test]
    fn a_player_on_the_left_is_heard_on_the_left_and_sooner_there() {
        let room = hall();
        let (cx, cy) = room.tree;
        let p = place(&room, (cx - 6.0, cy - 4.0), 48_000.0);
        let (l, r) = energy(&p.taps);
        assert!(l > 1.3 * r, "{l} {r}");
        // The direct path to the left microphone comes before the right's.
        let direct = |m: usize| p.taps[m * 6].delay;
        assert!(direct(0) < direct(2));
        // In the middle: as loud on both sides.
        let (l, r) = energy(&place(&room, (cx, cy - 4.0), 48_000.0).taps);
        assert!((l - r).abs() < 0.01 * l);
    }

    #[test]
    fn farther_players_are_quieter_later_duller_and_more_reverberant() {
        let room = hall();
        let (cx, cy) = room.tree;
        let near = place(&room, (cx, cy - 2.0), 48_000.0);
        let far = place(&room, (cx, cy - 14.0), 48_000.0);
        assert!(far.taps[6].gain < near.taps[6].gain / 3.0, "the direct sound falls with distance");
        assert!(far.taps[6].delay > near.taps[6].delay + 1000);
        assert!(far.air > near.air, "the air takes more highs");
        // The direct sound against the (equal) reverberation send.
        assert!(far.taps[6].gain / far.reverb_send < near.taps[6].gain / near.reverb_send);
        // Sound takes 2.91 ms a metre (at 20 °C), along the true path from
        // the middle microphone (above the players) to each.
        let [_, (mx, my), _] = microphones(&room);
        let path = |y: f64| ((cx - mx).powi(2) + (y - my).powi(2) + (MIC_HEIGHT - PLAYER_HEIGHT).powi(2)).sqrt();
        let ms = (far.taps[6].delay - near.taps[6].delay) as f64 / 48.0;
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
            rv.process(&input, &mut mics);
            let l = &mics[0];
            let rms = |a: &[f32]| (a.iter().map(|x| x * x).sum::<f32>() / a.len() as f32).sqrt();
            let early = rms(&l[..9600]);
            let at_rt = (room.reverb_time * sr) as usize;
            let late = rms(&l[at_rt..at_rt + 9600]);
            let db = 20.0 * (late / early).log10();
            assert!((-75.0..-40.0).contains(&db), "{db} dB after the reverberation time");
        }
    }
}
