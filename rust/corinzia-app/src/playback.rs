//! Playback for the app: the engine handle, the audio output, plugin
//! instances, and the plan kept in step with the editor (rebuilt when the
//! music changes, mixer settings sent live otherwise).

use corinzia_audio::engine::{self, Command, Engine, EngineHandle};
use corinzia_audio::host::{self, PluginInfo};
use corinzia_audio::pool::PluginPool;
use corinzia_audio::snapshot::{self, Timeline};
use corinzia_model::{Id, Project};
use std::time::{Duration, Instant};


pub struct Playback {
    handle: EngineHandle,
    #[cfg(feature = "audio-out")]
    _output: Option<corinzia_audio::backend::Output>,
    /// Without an output (tests, no PipeWire), the engine stays here.
    #[cfg_attr(not(test), allow(dead_code))]
    pub offline: Option<Engine>,
    pub pool: PluginPool,
    pub timeline: Timeline,
    /// Track of each node of the current plan.
    node_tracks: Vec<Id>,
    built: Option<u64>,  // music revision of the plan
    routing: String,     // the routing the plan was built for (see `snapshot::routing`)
    /// Bus of each bus strip of the plan.
    plan_buses: Vec<Id>,
    mixed: Option<u64>,  // revision whose mixer settings were sent
    generation: u64,
    previews: Vec<(Instant, u32, i16)>,
    /// A chant's plan in place of the movements' (the music revision it
    /// was built for, and when it started), until it stops.
    chant: Option<(u64, Instant)>,
    /// Set when PipeWire is unavailable (the details go to stderr).
    pub problem: Option<String>,
    pub plugins: Vec<PluginInfo>,
    /// Clips whose files could not be read (shown in the Mix tab).
    pub clip_errors: Vec<String>,
    /// Late blocks counted so far, the highest load since playback started,
    /// and a report of new late blocks for the status bar.
    late_seen: u64,
    pub peak_load: f32,
    pub overload: Option<String>,
    /// Sung lines being rendered on a thread of their own: set when done
    /// (the plan is then built again, with them).
    singing: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    /// Something to tell the user (the singers being rendered, then ready).
    pub notice: Option<String>,
    /// The cycle: a movement's written stretch (quarters), and whether it is on.
    pub cycle: Option<(Id, f64, f64)>,
    pub cycling: bool,
    /// Peak levels shown (left, right; linear, held with a decay) per
    /// track, bus and master, and the strips that went over 0 dB.
    levels: std::collections::HashMap<Id, (f32, f32)>,
    clips: std::collections::HashSet<Id>,
    pub scan_errors: Vec<String>,
    pub sample_rate: f64,
    /// Where plugins are looked for (from the preferences).
    pub search_paths: Vec<std::path::PathBuf>,
    /// Playing the selection or a part only: the tracks that sound (the
    /// rest are silenced in the engine for this run, the project untouched).
    only: Option<std::collections::HashSet<Id>>,
    /// The plan's clips read from disk (start, frame offset, frames, the
    /// sound), read ahead of the playhead; and where that was last asked.
    reads: Vec<(i64, usize, usize, std::sync::Arc<corinzia_audio::media::AudioData>)>,
    read_ahead: corinzia_audio::media::ReadAhead,
    read_at: Option<i64>,
}

impl Playback {
    /// Starts audio output (PipeWire, or WASAPI on Windows) unless `live`
    /// is false, at the preferences' rate and buffer, on their device.
    pub fn new(live: bool, prefs: &crate::prefs::Prefs) -> Playback {
        let (rate, frames) = (prefs.sample_rate as f64, prefs.buffer);
        let (mut handle, eng) = engine::new(rate, frames);
        handle.metronome(prefs.metronome, prefs.count_in);
        let mut offline = Some(eng);
        let mut problem = None;
        #[cfg(feature = "audio-out")]
        let mut output = None;
        if live {
            #[cfg(feature = "audio-out")]
            match corinzia_audio::backend::start(offline.take().unwrap(), prefs.sample_rate, frames, &prefs.output_device) {
                Ok(o) => output = Some(o),
                Err(e) => {
                    eprintln!("corinzia: no audio output: {e}");
                    problem = Some(if cfg!(any(windows, target_os = "macos")) { "No audio output (no audio device)" } else { "No audio output (PipeWire unavailable)" }.into());
                }
            }
            #[cfg(not(feature = "audio-out"))]
            {
                problem = Some("Built without audio output".into());
            }
        }
        Playback {
            handle,
            #[cfg(feature = "audio-out")]
            _output: output,
            offline,
            pool: PluginPool::new(rate, frames),
            timeline: Timeline::default(),
            node_tracks: Vec::new(),
            built: None,
            routing: String::new(),
            plan_buses: Vec::new(),
            mixed: None,
            generation: 0,
            previews: Vec::new(),
            chant: None,
            problem,
            plugins: Vec::new(),
            clip_errors: Vec::new(),
            late_seen: 0,
            peak_load: 0.0,
            overload: None,
            cycle: None,
            cycling: false,
            levels: Default::default(),
            clips: Default::default(),
            scan_errors: Vec::new(),
            sample_rate: rate,
            search_paths: prefs.plugin_search_paths(),
            only: None,
            singing: None,
            notice: None,
            reads: Vec::new(),
            read_ahead: corinzia_audio::media::ReadAhead::new(),
            read_at: None,
        }
    }

    /// The clips' sound from timeline sample `at` on for some seconds: the
    /// first moment read here (`now`, before playing starts), the rest on
    /// the read-ahead thread.
    fn read_ahead_from(&mut self, at: i64, now: bool) {
        let ahead = |secs: f64| {
            let end = at + (secs * self.sample_rate) as i64;
            self.reads
                .iter()
                .filter(|(start, _, len, _)| *start < end && start + *len as i64 > at)
                .map(|(start, offset, len, d)| (d.clone(), offset + (at - start).max(0) as usize..offset + ((end - start) as usize).min(*len)))
                .collect::<Vec<_>>()
        };
        if self.reads.is_empty() {
            return;
        }
        if now {
            corinzia_audio::media::touch(&ahead(0.5));
        }
        self.read_ahead.request(ahead(8.0));
        self.read_at = Some(at);
    }

    /// Keeps the plan in step: rebuild on music changes, else send the mixer.
    /// `folder`: the project file's, where clips' relative paths start.
    pub fn sync(&mut self, project: &Project, music_revision: u64, revision: u64, folder: Option<&std::path::Path>) {
        if self.pool.media.base.as_deref() != folder {
            self.pool.media.base = folder.map(Into::into);
            self.built = None; // the same names may now be other files
        }
        // A chant playing keeps its plan; once it stops (or the music
        // changes) the movements' plan comes back.
        if let Some((rev, started)) = self.chant {
            let starting = started.elapsed() < Duration::from_millis(300);
            if rev == music_revision && (self.is_playing() || starting) {
                return;
            }
            self.chant = None;
            self.built = None;
        }
        let routing = snapshot::routing(project);
        if self.built != Some(music_revision) || routing != self.routing {
            self.built = Some(music_revision);
            self.routing = routing;
            self.mixed = Some(revision);
            self.generation += 1;
            self.pool.retain_tracks(project);
            let movements: Vec<usize> = (0..project.movements.len()).collect();
            let (snap, jobs) = snapshot::build_for_playback(project, self.sample_rate, self.generation, &movements, &mut self.pool);
            if !jobs.is_empty() && self.singing.is_none() {
                self.sing(jobs);
            }
            self.node_tracks = snap.nodes.iter().map(|n| n.track).collect();
            self.plan_buses = snap.buses.iter().map(|b| b.id).collect();
            self.timeline = snap.timeline();
            self.clip_errors = snap.clip_errors.clone();
            self.reads = snap.nodes.iter().flat_map(|n| &n.clips).filter(|c| c.data.on_disk()).map(|c| (c.start, c.offset, c.len, c.data.clone())).collect();
            self.read_at = None;
            self.handle.swap(snap);
            // Its samples move with the plan.
            self.send_cycle();
            if self.only.is_some() {
                self.send_mix(project);
            }
        } else if self.mixed != Some(revision) {
            self.mixed = Some(revision);
            self.send_mix(project);
            // Effects switched in or out: at once, playback goes on.
            self.pool.apply_bypass(project);
        }
    }

    /// Renders sung lines on a thread of their own (each line on one of
    /// its own), so the interface goes on; the plan is built again when
    /// they are done (see [`Playback::singers_ready`]).
    fn sing(&mut self, jobs: Vec<snapshot::SingJob>) {
        let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.singing = Some(done.clone());
        self.notice = Some(format!("Rendering the singers ({} line{}): they join the playback in a moment", jobs.len(), if jobs.len() == 1 { "" } else { "s" }));
        let spawned = std::thread::Builder::new().name("singers".into()).spawn(move || {
            std::thread::scope(|scope| {
                for j in &jobs {
                    scope.spawn(move || {
                        // Below the interface and the other work: rendering
                        // in the background never starves the app.
                        #[cfg(target_os = "linux")]
                        unsafe {
                            libc::setpriority(libc::PRIO_PROCESS, libc::gettid() as libc::id_t, 10);
                        }
                        j.sing()
                    });
                }
            });
            done.store(true, std::sync::atomic::Ordering::Release);
        });
        if spawned.is_err() {
            self.singing = None;
        }
    }

    /// Singers being rendered (the app checks a few times a second).
    pub fn singing(&self) -> bool {
        self.singing.is_some()
    }

    /// Whether sung lines rendered elsewhere are done: the plan is then
    /// built again at the next sync (finding them kept).
    pub fn singers_ready(&mut self) -> bool {
        let ready = self.singing.as_ref().is_some_and(|d| d.load(std::sync::atomic::Ordering::Acquire));
        if ready {
            self.singing = None;
            self.built = None;
            self.notice = Some("The singers are ready".into());
        }
        ready
    }

    /// Waits for the singers being rendered.
    #[cfg(test)]
    pub fn wait_for_singers(&mut self) {
        while self.singing.is_some() && !self.singers_ready() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// Every track's gain, pan and whether it sounds. While playing the
    /// selection or a part alone, that is a total solo over the mixer's
    /// own: its tracks sound (muted or soloed out there or not, their
    /// buses too) and nothing else does, in the room neither. The mixer's
    /// settings are left as they are and hold again after.
    fn send_mix(&mut self, project: &Project) {
        for (track, gain, pan, audible, direct) in snapshot::mix(project) {
            if let Some(node) = self.node_tracks.iter().position(|t| *t == track) {
                let (audible, direct, room) = heard(self.only.as_ref(), track, audible, direct);
                let _ = self.handle.send(Command::Mix { node: node as u32, gain, pan, audible, direct, room });
            }
        }
        self.send_levels(project);
    }

    /// Plays only these tracks from a written position (until stopped).
    pub fn play_only(&mut self, project: &Project, tracks: std::collections::HashSet<Id>, movement: Id, from: f64) {
        self.only = Some(tracks);
        self.send_mix(project);
        self.play_from(movement, from);
    }

    /// While playing: solo these tracks (none: lift the solo). Sends the
    /// mix only when the solo changes.
    pub fn follow_only(&mut self, project: &Project, tracks: std::collections::HashSet<Id>) {
        let next = (!tracks.is_empty()).then_some(tracks);
        if next != self.only {
            self.only = next;
            self.send_mix(project);
        }
    }

    /// After playing the selection or a part: every track sounds again.
    pub fn release_only(&mut self, project: &Project) {
        if self.only.take().is_some() {
            self.send_mix(project);
        }
    }

    /// Playing the selection or a part alone.
    pub fn playing_only(&self) -> bool {
        self.only.is_some()
    }

    /// Buses, sends and the master: their levels, live.
    fn send_levels(&mut self, project: &Project) {
        for (bus, gain, pan, audible) in snapshot::bus_mix(project) {
            // A soloed selection is heard through every bus.
            let audible = audible || self.only.is_some();
            if let Some(i) = self.plan_buses.iter().position(|b| *b == bus) {
                let _ = self.handle.send(Command::MixBus { bus: i as u32, gain, pan, audible });
            }
        }
        for (track, index, gain) in snapshot::send_mix(project) {
            if let Some(node) = self.node_tracks.iter().position(|t| *t == track) {
                let _ = self.handle.send(Command::Send { node: node as u32, index: index as u32, gain });
            }
        }
        let _ = self.handle.send(Command::Master { gain: snapshot::db_to_gain(project.master.gain_db) });
    }

    /// A bus's, a send's or the master's level while a control moves.
    pub fn live_levels(&mut self, project: &Project) {
        self.send_levels(project);
    }

    /// A live mixer value while a slider moves (committed separately).
    pub fn live_mix(&mut self, project: &Project, track: Id) {
        if self.only.is_some() {
            // Moving a control while a selection is soloed keeps the solo.
            self.send_mix(project);
        } else if let (Some(node), Some((_, gain, pan, audible, direct))) = (self.node_tracks.iter().position(|t| *t == track), snapshot::mix(project).into_iter().find(|m| m.0 == track)) {
            let _ = self.handle.send(Command::Mix { node: node as u32, gain, pan, audible, direct, room: true });
        }
    }

    /// Sets the cycle (and turns it on), or turns it off (`None`).
    pub fn set_cycle(&mut self, cycle: Option<(Id, f64, f64)>) {
        if let Some((m, a, b)) = cycle {
            self.cycle = Some((m, a.min(b), a.max(b)));
        }
        self.cycling = cycle.is_some();
        self.send_cycle();
    }

    /// The cycle on or off (on: the one set last).
    pub fn toggle_cycle(&mut self) {
        self.cycling = !self.cycling && self.cycle.is_some();
        self.send_cycle();
    }

    fn send_cycle(&mut self) {
        let samples = self.cycle.filter(|_| self.cycling).and_then(|(m, a, b)| Some((self.timeline.sample_of(m, a)?, self.timeline.sample_of(m, b)?)));
        let _ = self.handle.send(Command::Loop(samples));
    }

    /// The metronome on or off, and the bars counted in.
    pub fn set_metronome(&mut self, on: bool, count_in: u8) {
        self.handle.metronome(on, count_in);
    }

    /// Blocks the engine rendered too late (each a click or a gap).
    pub fn late_blocks(&self) -> u64 {
        self.handle.late()
    }

    /// The largest block the engine renders.
    pub fn max_frames(&self) -> u32 {
        self.pool.max_frames
    }

    pub fn is_playing(&self) -> bool {
        self.handle.is_playing()
    }

    /// Plays from a written position of a movement.
    pub fn play_from(&mut self, movement: Id, written_quarter: f64) {
        self.peak_load = 0.0;
        if let Some(s) = self.timeline.sample_of(movement, written_quarter) {
            self.handle.seek(s);
            self.read_ahead_from(s, true);
        }
        self.handle.play();
    }

    /// Plays tones (a chant's) on a track's instrument from `from` (beats),
    /// in place of the movements until they stop.
    #[allow(clippy::too_many_arguments)]
    pub fn play_tones(&mut self, project: &Project, music_revision: u64, section: Id, bpm: f64, length: f64, track: Id, tones: &[snapshot::Tone], from: f64) {
        self.generation += 1;
        self.pool.retain_tracks(project);
        let snap = snapshot::build_tones_from_pool(project, self.sample_rate, self.generation, section, bpm, length, track, tones, &mut self.pool);
        self.node_tracks = snap.nodes.iter().map(|n| n.track).collect();
        self.plan_buses = snap.buses.iter().map(|b| b.id).collect();
        self.timeline = snap.timeline();
        self.handle.swap(snap);
        self.chant = Some((music_revision, Instant::now()));
        if let Some(s) = self.timeline.sample_of(section, from) {
            self.handle.seek(s);
        }
        self.handle.play();
    }

    pub fn stop(&mut self) {
        self.handle.stop();
    }

    /// (movement, written quarter) under the playhead while playing.
    /// Where playback is, or would start from a written position: the
    /// movement, the written quarter, seconds into the movement, the tempo.
    pub fn clock(&self, at: Option<(Id, f64)>) -> Option<(Id, f64, f64, f64)> {
        let sample = if self.is_playing() { self.handle.position() } else { self.timeline.sample_of(at?.0, at?.1)? };
        self.timeline.clock(sample)
    }

    pub fn playhead(&self) -> Option<(Id, f64)> {
        self.is_playing().then(|| self.timeline.locate(self.handle.position())).flatten()
    }

    /// The engine's own clock (samples rendered, playing or not).
    pub fn engine_clock(&self) -> u64 {
        self.handle.clock()
    }

    /// How far ahead of the clock live notes are sent (samples): two
    /// blocks (the clock is read a block late, and the next is being
    /// rendered) and a little.
    pub fn live_ahead(&self) -> u64 {
        2 * self.pool.max_frames as u64 + (self.sample_rate * 0.01) as u64
    }

    /// A note on a track's instrument at a moment of the engine's clock
    /// (velocity 0..1; negative: its end). False if the track has no
    /// instrument in the plan.
    pub fn live(&mut self, track: Id, channel: i16, key: u8, velocity: f32, at: u64) -> bool {
        let Some(node) = self.node_tracks.iter().position(|t| *t == track) else { return false };
        self.handle.send(Command::Live { node: node as u32, key: key as i16, channel, velocity, at }).is_ok()
    }

    /// Live notes still waiting dropped, and these (track, channel, key)
    /// ended now.
    pub fn stop_live(&mut self, sounding: &[(Id, i16, u8)]) {
        let _ = self.handle.send(Command::ClearLive);
        for &(track, channel, key) in sounding {
            if let Some(node) = self.node_tracks.iter().position(|t| *t == track) {
                let _ = self.handle.send(Command::Preview { node: node as u32, key: key as i16, channel, velocity: -1.0 });
            }
        }
    }

    /// Auditions keys on a track's instrument for a moment.
    pub fn preview(&mut self, track: Id, channel: i16, keys: &[i32]) {
        let Some(node) = self.node_tracks.iter().position(|t| *t == track) else { return };
        for &k in keys {
            let key = k.clamp(0, 127) as i16;
            if self.handle.send(Command::Preview { node: node as u32, key, channel, velocity: 0.7 }).is_ok() {
                self.previews.push((Instant::now() + Duration::from_millis(400), node as u32, key));
            }
        }
    }

    /// A strip's level as shown (left, right; linear).
    pub fn level(&self, id: Id) -> (f32, f32) {
        self.levels.get(&id).copied().unwrap_or((0.0, 0.0))
    }

    pub fn clipped(&self, id: Id) -> bool {
        self.clips.contains(&id)
    }

    pub fn clear_clip(&mut self, id: Id) {
        self.clips.remove(&id);
    }

    /// Takes the engine's peaks into the levels shown: a new peak at once,
    /// falling back about 40 dB a second.
    fn meter(&mut self) {
        use corinzia_audio::engine::Meter;
        const FALL: f32 = 0.93; // per frame
        let take = |id: Id, m: Meter, levels: &mut std::collections::HashMap<Id, (f32, f32)>, clips: &mut std::collections::HashSet<Id>| {
            let (l, r) = self.handle.shared.take_peak(m);
            let old = levels.get(&id).copied().unwrap_or((0.0, 0.0));
            let shown = (l.max(old.0 * FALL), r.max(old.1 * FALL));
            if l > 1.0 || r > 1.0 {
                clips.insert(id);
            }
            if shown.0.max(shown.1) < 1e-4 {
                levels.remove(&id);
            } else {
                levels.insert(id, shown);
            }
        };
        let (mut levels, mut clips) = (std::mem::take(&mut self.levels), std::mem::take(&mut self.clips));
        for (i, &t) in self.node_tracks.iter().enumerate() {
            take(t, Meter::Node(i), &mut levels, &mut clips);
        }
        for (i, &b) in self.plan_buses.iter().enumerate() {
            take(b, Meter::Bus(i), &mut levels, &mut clips);
        }
        take(corinzia_model::MASTER, Meter::Master, &mut levels, &mut clips);
        (self.levels, self.clips) = (levels, clips);
    }

    /// Per frame (UI thread): end previews, drop retired plans, plugin idle.
    pub fn tick(&mut self) {
        self.meter();
        // The engine's load: blocks rendered too late are clicks or gaps.
        self.peak_load = self.peak_load.max(self.handle.take_load());
        let late = self.handle.late();
        if late > self.late_seen {
            self.overload = Some(format!(
                "Audio overload: {} block{} rendered too late (peak load {:.0} %) — a larger buffer (Preferences) gives more time",
                late,
                if late == 1 { "" } else { "s" },
                self.peak_load * 100.0
            ));
            self.late_seen = late;
        }
        let now = Instant::now();
        let mut i = 0;
        while i < self.previews.len() {
            if self.previews[i].0 <= now {
                let (_, node, key) = self.previews.swap_remove(i);
                let _ = self.handle.send(Command::Preview { node, key, channel: -1, velocity: -1.0 });
            } else {
                i += 1;
            }
        }
        self.handle.collect();
        self.pool.idle();
        // Clips on disk read a few seconds ahead (again each second played,
        // or after a jump).
        if self.is_playing() && !self.reads.is_empty() {
            let at = self.handle.position();
            if self.read_at.is_none_or(|r| at < r || at - r > self.sample_rate as i64) {
                self.read_ahead_from(at, false);
            }
        }
    }

    /// Plugin editors are open, or plugins have timers or descriptors to
    /// look after: the app keeps ticking.
    pub fn editors_busy(&self) -> bool {
        self.pool.any_editor_open() || corinzia_audio::gui::has_work()
    }

    /// Needs per-frame ticks (playing, or previews pending).
    pub fn busy(&self) -> bool {
        // Meters still falling keep the frames coming too.
        self.is_playing() || !self.previews.is_empty() || !self.levels.is_empty()
    }

    /// Scans again from scratch (the cache forgotten): a plugin that timed
    /// out or crashed gets another try.
    pub fn rescan(&mut self) {
        if let Some(c) = crate::prefs::folder().map(|d| d.join("plugins.json")).filter(|_| !cfg!(test)) {
            let _ = std::fs::remove_file(c);
        }
        self.scan();
    }

    pub fn scan(&mut self) {
        // Each bundle is opened by a child process (a crashing plugin takes
        // only that down), and remembered until it changes.
        let (infos, errors) = if cfg!(test) {
            corinzia_audio::scan::scan_with(&self.search_paths, None, |b| host::Library::load(b).map(|l| l.plugins()))
        } else {
            let exe = std::env::current_exe().unwrap_or_else(|_| "corinzia".into());
            let cache = crate::prefs::folder().map(|d| d.join("plugins.json"));
            corinzia_audio::scan::scan_with(&self.search_paths, cache.as_deref(), |b| corinzia_audio::scan::run_child(&exe, b, std::time::Duration::from_secs(30)))
        };
        self.plugins = infos;
        self.scan_errors = errors;
    }

    /// Output devices to choose from: (id, label).
    pub fn devices() -> Vec<(String, String)> {
        #[cfg(feature = "audio-out")]
        return corinzia_audio::backend::devices();
        #[cfg(not(feature = "audio-out"))]
        Vec::new()
    }

    /// The plugin name a track plays through.
    pub fn plugin_name(&self, track: Id) -> String {
        self.pool.plugin_of_track(track).map(|p| p.info.name.clone()).unwrap_or_else(|| "—".into())
    }
}

/// A track's (audible, direct, in the room) under the mixer's own mute
/// and solo, or under a soloed selection (`only`), which overrides them.
fn heard(only: Option<&std::collections::HashSet<Id>>, track: Id, audible: bool, direct: bool) -> (bool, bool, bool) {
    match only {
        Some(o) => (o.contains(&track), true, o.contains(&track)),
        None => (audible, direct, true),
    }
}

#[cfg(test)]
mod solo_tests {
    use super::heard;

    #[test]
    fn a_soloed_selection_overrides_the_mixer_and_empties_the_room() {
        let only: std::collections::HashSet<_> = [1].into_iter().collect();
        // Selected but muted (or soloed out) in the mixer: heard anyway.
        assert_eq!(heard(Some(&only), 1, false, false), (true, true, true));
        // Not selected, soloed in the mixer: silent, in the room too.
        assert_eq!(heard(Some(&only), 2, true, true), (false, true, false));
        // No selection: the mixer decides, and the room hears everyone.
        assert_eq!(heard(None, 2, false, true), (false, true, true));
    }
}
