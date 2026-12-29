//! `.project` files: SQLite with the schema in schema/project.sql.

use crate::model::*;
use corinzia_score::Frac;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

pub const SCHEMA: &str = include_str!("../../../schema/project.sql");
/// The file format this version writes (`PRAGMA user_version`). Older
/// formats down to [`OLDEST_FORMAT`] are read and upgraded (see
/// [`upgrade`]); a newer one is refused, not guessed at.
///
/// * 2: Byzantine chants (the first versioned format).
/// * 3: notes' span marks in 16 bits (let-ring ties, text-style hairpins
///   and room for more); tempo marks hidden by hand. Format 2's values
///   read as they are.
pub const FORMAT_VERSION: i64 = 3;
/// The oldest format this version reads.
pub const OLDEST_FORMAT: i64 = 2;
/// `PRAGMA application_id` of a .project file: "CORZ".
const APPLICATION_ID: i64 = 1129271898;
/// Voice content is stored in chunks of this many whole notes.
const CHUNK_WHOLE_NOTES: i64 = 4;

#[derive(Debug)]
pub struct Error(pub String);
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error(format!("sqlite: {e}"))
    }
}
impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error(format!("json: {e}"))
    }
}
pub type Result<T> = std::result::Result<T, Error>;

fn frac(v: &Value) -> Frac {
    match v.as_array() {
        Some(a) if a.len() == 2 => Frac::new(a[0].as_i64().unwrap_or(0), a[1].as_i64().unwrap_or(1).max(1)),
        _ => Frac::ZERO,
    }
}
fn jfrac(f: Frac) -> Value {
    json!([f.num, f.den])
}
fn chunk_of(start: Frac) -> i64 {
    start.num.div_euclid(start.den * CHUNK_WHOLE_NOTES)
}

/// Brings a database of format `from` up to [`FORMAT_VERSION`], step by
/// step: each step does what its format changed (tables, columns, stored
/// values); new JSON keys need no step, as readers default them.
fn upgrade(db: &Connection, from: i64) -> Result<()> {
    for to in from + 1..=FORMAT_VERSION {
        // 3: span marks widened and a tempo mark's own hidden flag: the
        // stored numbers and keys of format 2 read unchanged.
        let _ = to;
    }
    db.execute_batch(SCHEMA)?;
    db.pragma_update(None, "user_version", FORMAT_VERSION)?;
    Ok(())
}

/// The format version of a project database (0: an empty, new file). One
/// that is not a Corinzia project, or of a format this version does not
/// read, is refused.
fn version_of(db: &Connection, path: &Path) -> Result<i64> {
    let not_a_project = || Error(format!("{} is not a Corinzia project", path.display()));
    let tables: i64 = db.query_row("SELECT count(*) FROM sqlite_schema", [], |r| r.get(0)).map_err(|_| not_a_project())?;
    if tables == 0 {
        return Ok(0);
    }
    let app: i64 = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
    if app != APPLICATION_ID {
        return Err(not_a_project());
    }
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version > FORMAT_VERSION {
        return Err(Error(format!(
            "{} was saved by a newer Corinzia (file format {version}; this version reads formats {OLDEST_FORMAT} to {FORMAT_VERSION}): open it there, or export MusicXML from it",
            path.display()
        )));
    }
    if version < OLDEST_FORMAT {
        return Err(Error(format!(
            "{} was saved by an early Corinzia preview (file format {version}; this version reads formats {OLDEST_FORMAT} to {FORMAT_VERSION}): open it in that version and export MusicXML",
            path.display()
        )));
    }
    Ok(version)
}

/// Opens a project to read it. A file of an older format is read through a
/// copy brought up to date, so opening it never changes it (saving writes
/// the current format).
fn open_for_reading(path: &Path) -> Result<(Connection, Option<std::path::PathBuf>)> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let version = version_of(&db, path)?;
    if version == FORMAT_VERSION {
        return Ok((db, None));
    }
    drop(db);
    static COPIES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COPIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let copy = std::env::temp_dir().join(format!("corinzia-upgrade-{}-{n}.project", std::process::id()));
    std::fs::copy(path, &copy).map_err(|e| Error(format!("{}: {e}", path.display())))?;
    let db = Connection::open(&copy)?;
    upgrade(&db, version)?;
    Ok((db, Some(copy)))
}

/// Opens a project database to write it, creating it if the file is new or
/// empty and bringing an older format up to date. A file that is not a
/// Corinzia project, or of a format this version does not read, is refused
/// and left untouched.
fn open_db(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    let version = version_of(&db, path)?;
    if version > 0 && version < FORMAT_VERSION {
        upgrade(&db, version)?;
    }
    db.execute_batch(SCHEMA)?;
    db.pragma_update(None, "user_version", FORMAT_VERSION)?;
    Ok(db)
}

/// The format version of a project file (`None`: not a Corinzia project).
pub fn format_version(path: &Path) -> Option<i64> {
    let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let app: i64 = db.pragma_query_value(None, "application_id", |r| r.get(0)).ok()?;
    (app == APPLICATION_ID).then(|| db.pragma_query_value(None, "user_version", |r| r.get(0)).ok()).flatten()
}

pub fn load(path: &Path) -> Result<Project> {
    if !path.exists() {
        return Err(Error(format!("{} does not exist", path.display())));
    }
    let (db, copy) = open_for_reading(path)?;
    let p = read_project(&db);
    drop(db);
    if let Some(c) = copy {
        let _ = std::fs::remove_file(c);
    }
    p
}

fn read_project(db: &Connection) -> Result<Project> {
    let mut p = Project { sample_rate: 48000.0, next_id: 1, ..Default::default() };
    load_header(db, &mut p)?;
    load_settings(db, &mut p)?;
    load_graph(db, &mut p)?;
    load_tracks(db, &mut p)?;
    load_players(db, &mut p)?;
    load_instrument_settings(db, &mut p)?;
    load_movements(db, &mut p)?;
    Ok(p)
}

/// A `setting` row's JSON.
fn setting(db: &Connection, key: &str) -> Result<Option<Value>> {
    let v: Option<String> = db.query_row("SELECT json(value) FROM setting WHERE key = ?", [key], |r| r.get(0)).optional()?;
    Ok(match v {
        Some(v) => Some(serde_json::from_str(&v)?),
        None => None,
    })
}

/// The `project` row: title, composer, sample rate, the next id.
fn load_header(db: &Connection, p: &mut Project) -> Result<()> {
    if let Some((title, composer, sr, next)) = db
        .query_row("SELECT title, composer, sample_rate, next_id FROM project WHERE id = 1", [], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?, r.get::<_, i64>(3)?))
        })
        .optional()?
    {
        p.title = title;
        p.composer = composer;
        p.sample_rate = sr;
        p.next_id = next as u64;
    }
    Ok(())
}

/// Layouts, page texts, the motif bank, chants and the performance switches.
fn load_settings(db: &Connection, p: &mut Project) -> Result<()> {
    if let Some(v) = setting(db, "layout")? {
        p.layout = layout_from(&v, Layout::default());
    }
    p.part_layout = match setting(db, "part_layout")? {
        Some(v) => layout_from(&v, Layout::parts()),
        None => Layout::parts(),
    };
    if let Some(m) = setting(db, "motifs")? {
        p.motifs = serde_json::from_value(m)?;
    }
    if let Some(c) = setting(db, "chants")? {
        p.chants = serde_json::from_value(c)?;
    }
    if let Some(v) = setting(db, "performance")? {
        p.phrasing = v["phrasing"].as_bool().unwrap_or(false);
    }
    if let Some(t) = setting(db, "texts")? {
        let s = |k: &str| t[k].as_str().unwrap_or("").to_string();
        (p.subtitle, p.lyricist, p.arranger, p.copyright) = (s("subtitle"), s("lyricist"), s("arranger"), s("copyright"));
    }
    Ok(())
}

/// The audio graph: nodes, edges and plugin state.
fn load_graph(db: &Connection, p: &mut Project) -> Result<()> {
    let mut s = db.prepare("SELECT id, kind, name, clap_bundle, clap_plugin_id, bypassed FROM audio_node ORDER BY id")?;
    let rows = s.query_map([], |r| {
        Ok(AudioNode {
            id: r.get::<_, i64>(0)? as u64,
            kind: match r.get::<_, String>(1)?.as_str() {
                "bus" => NodeKind::Bus,
                "master" => NodeKind::Master,
                _ => NodeKind::Plugin,
            },
            name: r.get(2)?,
            bundle: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
            plugin_id: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
            bypassed: r.get::<_, i64>(5)? != 0,
        })
    })?;
    for n in rows {
        p.nodes.push(n?);
    }
    let mut s = db.prepare("SELECT from_node, from_port, to_node, to_port, gain FROM audio_edge ORDER BY from_node, to_node")?;
    let rows = s.query_map([], |r| {
        Ok(AudioEdge { from: r.get::<_, i64>(0)? as u64, from_port: r.get::<_, i64>(1)? as u32, to: r.get::<_, i64>(2)? as u64, to_port: r.get::<_, i64>(3)? as u32, gain: r.get(4)? })
    })?;
    for e in rows {
        p.edges.push(e?);
    }
    let mut s = db.prepare("SELECT node_id, state FROM plugin_state")?;
    let rows = s.query_map([], |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, Vec<u8>>(1)?)))?;
    for row in rows {
        let (id, state) = row?;
        p.plugin_state.insert(id, Arc::new(state));
    }
    Ok(())
}

/// The tracks (their mixer settings come with the `mixer` setting).
fn load_tracks(db: &Connection, p: &mut Project) -> Result<()> {
    let mut s = db.prepare("SELECT id, name, instrument_node_id, note_port, output_bus_id, midi_channel, gain_db, pan, mute, solo FROM track ORDER BY ordinal")?;
    let rows = s.query_map([], |r| {
        Ok(Track {
            id: r.get::<_, i64>(0)? as u64,
            name: r.get(1)?,
            instrument_node: r.get::<_, Option<i64>>(2)?.map(|v| v as u64),
            note_port: r.get::<_, i64>(3)? as u16,
            output_bus: r.get::<_, Option<i64>>(4)?.map(|v| v as u64),
            midi_channel: r.get::<_, i64>(5)? as u8,
            gain_db: r.get(6)?,
            pan: r.get(7)?,
            mute: r.get::<_, i64>(8)? != 0,
            solo: r.get::<_, i64>(9)? != 0,
            inserts: vec![],
            sends: vec![],
            dynamics_cc: None,
            program: None,
            bank: None,
            techniques: vec![],
            color: None,
            folder: String::new(),
            audio: false,
            clips: vec![],
        })
    })?;
    for t in rows {
        p.tracks.push(t?);
    }
    Ok(())
}

/// Players and their instruments.
fn load_players(db: &Connection, p: &mut Project) -> Result<()> {
    let mut s = db.prepare("SELECT id, name FROM player ORDER BY ordinal")?;
    let rows = s.query_map([], |r| Ok((r.get::<_, i64>(0)? as u64, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (id, name) = row?;
        p.players.push(Player { id, name, instruments: vec![] });
    }
    let mut s = db.prepare("SELECT id, player_id, name, engraver_name, transposition_steps, transposition_semitones, clef, track_id FROM instrument ORDER BY player_id, ordinal")?;
    let rows = s.query_map([], |r| {
        Ok(Instrument { capo: 0,
            id: r.get::<_, i64>(0)? as u64,
            player: r.get::<_, i64>(1)? as u64,
            name: r.get(2)?,
            engraver_name: r.get(3)?,
            transposition: Interval::new(r.get::<_, i64>(4)? as i32, r.get::<_, i64>(5)? as i32),
            clef: r.get(6)?,
            track: r.get::<_, Option<i64>>(7)?.map(|v| v as u64),
            drums: vec![],
            tuning: vec![],
            kind: None,
            players: None,
            lyrics: Default::default(),
        })
    })?;
    for i in rows {
        let i = i?;
        if let Some(pl) = p.players.iter_mut().find(|pl| pl.id == i.player) {
            pl.instruments.push(i.id);
        }
        p.instruments.push(i);
    }
    Ok(())
}

/// What each instrument is, its percussion map and tuning, and the mixer
/// (effects, sends, buses and the master).
fn load_instrument_settings(db: &Connection, p: &mut Project) -> Result<()> {
    // What each instrument is (see `catalog`); projects saved before kinds
    // find theirs from the names, once.
    let kinds = setting(db, "kinds")?;
    for i in p.instruments.iter_mut() {
        match kinds.as_ref().map(|k| &k[i.id.to_string()]).filter(|v| v.is_object()) {
            Some(v) => {
                i.kind = v["kind"].as_str().and_then(crate::catalog::kind);
                // Projects saved before section sizes: a section of the usual size.
                i.players = match (v["players"].as_u64(), v["section"].as_bool()) {
                    (Some(n), _) => Some(n.clamp(1, Instrument::MAX_PLAYERS as u64) as u8),
                    (None, Some(true)) => Some(crate::catalog::section_size(i.kind)),
                    (None, Some(false)) => Some(1),
                    (None, None) => None,
                };
                // The lyrics' language (projects saved before it: English).
                i.lyrics = v["lyrics"].as_str().and_then(crate::LyricLanguage::parse).unwrap_or_default();
            }
            None => (i.kind, i.players) = Instrument::kind_from_name(&i.name),
        }
    }
    // Percussion maps, by instrument.
    if let Some(d) = setting(db, "drums")? {
        for i in p.instruments.iter_mut() {
            for s in d[i.id.to_string()].as_array().into_iter().flatten() {
                i.drums.push(DrumSound {
                    name: s["name"].as_str().unwrap_or("").to_string(),
                    position: Pitch { step: s["step"].as_i64().unwrap_or(0) as i8, alter: 0, octave: s["octave"].as_i64().unwrap_or(5) as i8 },
                    key: s["key"].as_u64().unwrap_or(38).min(127) as u8,
                    head: Notehead::from_code(s["head"].as_str().unwrap_or("normal")),
                });
            }
        }
    }
    if let Some(m) = setting(db, "mixer")? {
        load_mixer(&m, p);
    }
    // Fretted instruments' tunings, by instrument.
    if let Some(t) = setting(db, "tunings")? {
        for i in p.instruments.iter_mut() {
            i.tuning = t[i.id.to_string()].as_array().into_iter().flatten().filter_map(|k| k.as_u64()).map(|k| k.min(127) as u8).collect();
        }
    }
    if let Some(c) = setting(db, "capos")? {
        for i in p.instruments.iter_mut() {
            i.capo = c[i.id.to_string()].as_u64().unwrap_or(0).min(24) as u8;
        }
    }
    Ok(())
}

/// The `mixer` setting: each track's effects, sends, technique switches,
/// colour, folder and clips; the buses and the master.
fn load_mixer(m: &Value, p: &mut Project) {
    let ids = |v: &Value| -> Vec<Id> { v.as_array().into_iter().flatten().filter_map(|x| x.as_u64()).collect() };
    for t in p.tracks.iter_mut() {
        let tv = &m["tracks"][t.id.to_string()];
        t.inserts = ids(&tv["inserts"]);
        t.techniques = tv["tech"].as_array().into_iter().flatten().filter_map(technique_from).collect();
        t.dynamics_cc = tv["dyn_cc"].as_u64().map(|v| v.min(127) as u8);
        t.program = tv["program"].as_u64().map(|v| v.min(127) as u8);
        t.bank = tv["bank"].as_u64().map(|v| v.min(16383) as u16);
        t.sends = tv["sends"].as_array().into_iter().flatten().filter_map(|s| Some(SendLevel { bus: s["bus"].as_u64()?, gain_db: s["db"].as_f64().unwrap_or(0.0), pre: s["pre"].as_bool().unwrap_or(false) })).collect();
        t.audio = tv["audio"].as_bool().unwrap_or(false);
        t.color = tv["color"].as_u64().map(|c| c as u32 & 0xff_ffff);
        t.folder = tv["folder"].as_str().unwrap_or("").to_string();
        // A bus output (buses live here, not in the audio graph).
        if let Some(b) = tv["out"].as_u64() {
            t.output_bus = Some(b);
        }
        t.clips = tv["clips"].as_array().into_iter().flatten().filter_map(clip_from).collect();
    }
    p.room = m["room"].as_object().map(|r| {
        let f = |k: &str, d: f64| r.get(k).and_then(|v| v.as_f64()).unwrap_or(d);
        Room {
            on: r.get("on").and_then(|v| v.as_bool()).unwrap_or(true),
            width: f("width", 20.0),
            depth: f("depth", 26.0),
            height: f("height", 10.0),
            reverb_time: f("rt", 1.4),
            brightness: f("bright", 0.5),
            tree: (f("tree_x", 10.0), f("tree_y", 4.0)),
            tree_width: f("tree_w", 2.0),
            mics: std::array::from_fn(|i| r.get("mics").and_then(|m| m.get(i)).and_then(|v| v.as_u64()).unwrap_or(0)),
            extra: r.get("extra").and_then(|v| v.as_array()).into_iter().flatten().filter_map(mic_from).collect(),
            seats: r.get("seats").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|s| Some(Seat { track: s["t"].as_u64()?, x: s["x"].as_f64()?, y: s["y"].as_f64()? })).collect(),
        }
    });
    p.drum_room = m["drum_room"].as_object().map(|r| {
        let f = |k: &str, d: f64| r.get(k).and_then(|v| v.as_f64()).unwrap_or(d);
        DrumRoom {
            on: r.get("on").and_then(|v| v.as_bool()).unwrap_or(true),
            width: f("width", 8.0),
            depth: f("depth", 7.0),
            height: f("height", 3.6),
            reverb_time: f("rt", 0.6),
            brightness: f("bright", 0.5),
            kit: (f("kit_x", 4.0), f("kit_y", 2.8)),
            mics: r.get("mics").and_then(|v| v.as_array()).into_iter().flatten().filter_map(mic_from).collect(),
        }
    });
    p.buses = m["buses"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| {
            Some(Bus {
                id: b["id"].as_u64()?,
                name: b["name"].as_str().unwrap_or("Bus").to_string(),
                inserts: ids(&b["inserts"]),
                gain_db: b["db"].as_f64().unwrap_or(0.0),
                pan: b["pan"].as_f64().unwrap_or(0.0),
                mute: b["mute"].as_bool().unwrap_or(false),
                solo: b["solo"].as_bool().unwrap_or(false),
                output: b["out"].as_u64(),
            })
        })
        .collect();
    p.master = Master { inserts: ids(&m["master"]["inserts"]), gain_db: m["master"]["db"].as_f64().unwrap_or(0.0) };
}

/// A technique switch: the technique and how the track's instrument is told.
fn technique_from(x: &Value) -> Option<TechniqueSwitch> {
    let v = x["v"].as_u64().unwrap_or(0).min(127) as u8;
    let action = match x["a"].as_str()? {
        "key" => SwitchAction::Keyswitch(v),
        "prog" => SwitchAction::Program(v),
        "cc" => SwitchAction::Cc(v, x["w"].as_u64().unwrap_or(0).min(127) as u8),
        "ch" => SwitchAction::Channel(v.min(15)),
        _ => return None,
    };
    Some(TechniqueSwitch { technique: x["t"].as_str()?.to_string(), action })
}

fn technique_json(x: &TechniqueSwitch) -> Value {
    match x.action {
        SwitchAction::Keyswitch(k) => json!({"t": x.technique, "a": "key", "v": k}),
        SwitchAction::Program(p) => json!({"t": x.technique, "a": "prog", "v": p}),
        SwitchAction::Cc(c, v) => json!({"t": x.technique, "a": "cc", "v": c, "w": v}),
        SwitchAction::Channel(c) => json!({"t": x.technique, "a": "ch", "v": c}),
    }
}

/// A `movement` row: id, ordinal, title, length (numerator, denominator),
/// revision, and tempo, meter, keys and notation as JSON.
type MovementRow = (i64, i64, String, i64, i64, i64, String, String, String, Option<String>);

/// The movements, in order.
fn load_movements(db: &Connection, p: &mut Project) -> Result<()> {
    let mut sm = db.prepare(
        "SELECT id, ordinal, title, length_num, length_den, revision, json(tempo), json(meter), json(keys), json(notation) \
         FROM movement ORDER BY ordinal",
    )?;
    let movements: Vec<MovementRow> = sm
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?))
        })?
        .collect::<std::result::Result<_, _>>()?;
    for (id, ordinal, title, ln, ld, rev, tempo, meter, keys, notation) in movements {
        let mut m = Movement {
            id: id as u64,
            ordinal,
            title,
            length: Frac::new(ln, ld.max(1)).max(Frac::new(1, 64)).min(Frac::int(MAX_MOVEMENT_WHOLE_NOTES)),
            revision: rev as u64,
            tempo: vec![],
            meter: vec![],
            keys: vec![],
            barlines: vec![],
            rehearsal: vec![],
            navigation: vec![],
            slurs: vec![],
            endings: vec![],
            lanes: vec![], breaks: vec![], cross: vec![], automation: vec![], tweaks: vec![], frames: vec![], annotations: vec![],
        };
        for t in serde_json::from_str::<Vec<Value>>(&tempo)? {
            m.tempo.push(Tempo {
                at: frac(&t["at"]),
                bpm: bounded_bpm(t["bpm"].as_f64().unwrap_or(120.0)),
                ramp: t["ramp"].as_bool().unwrap_or(false),
                text: t["text"].as_str().unwrap_or("").to_string(),
                hidden: t["hidden"].as_bool().unwrap_or(false),
                mark_hidden: t["mark_hidden"].as_bool().unwrap_or(false),
            });
        }
        for t in serde_json::from_str::<Vec<Value>>(&meter)? {
            let mut beams = [0u8; 8];
            for (d, v) in beams.iter_mut().zip(t["beams"].as_array().into_iter().flatten()) {
                *d = v.as_u64().unwrap_or(0).min(64) as u8;
            }
            let (num, den) = bounded_meter(t["num"].as_i64().unwrap_or(4), t["den"].as_i64().unwrap_or(4));
            m.meter.push(Meter { at: frac(&t["at"]), num, den, pickup: t["pickup"].as_bool().unwrap_or(false), beams, hidden: t["hidden"].as_bool().unwrap_or(false), common: t["common"].as_bool().unwrap_or(false) });
        }
        for t in serde_json::from_str::<Vec<Value>>(&keys)? {
            m.keys.push(Key { at: frac(&t["at"]), fifths: t["fifths"].as_i64().unwrap_or(0).clamp(-7, 7) as i32, minor: t["minor"].as_bool().unwrap_or(false) });
        }
        m.lanes = load_lanes(db, id)?;
        if let Some(n) = notation {
            load_notation(&serde_json::from_str(&n)?, &mut m);
        }
        p.movements.push(m);
    }
    Ok(())
}

/// A movement's lanes: instrument changes and voices (their events in chunks).
fn load_lanes(db: &Connection, movement: i64) -> Result<Vec<Lane>> {
    let mut out = Vec::new();
    let mut sl = db.prepare("SELECT lane_index, player_id FROM lane WHERE movement_id = ? ORDER BY lane_index")?;
    let lanes: Vec<(i64, i64)> = sl.query_map([movement], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
    for (li, pid) in lanes {
        let mut lane = Lane { player: pid as u64, changes: vec![], clefs: vec![], texts: vec![], chords: vec![], lines: vec![], voices: vec![], size: 1.0, ossia: false, division: 0, divisi: vec![] };
        let mut sc = db.prepare(
            "SELECT id, at_num, at_den, instrument_id FROM instrument_change WHERE movement_id = ? AND lane_index = ? \
             ORDER BY at_num * 1.0 / at_den",
        )?;
        for c in sc.query_map(params![movement, li], |r| {
            Ok(InstrumentChange { id: r.get::<_, i64>(0)? as u64, at: Frac::new(r.get(1)?, r.get::<_, i64>(2)?.max(1)), instrument: r.get::<_, i64>(3)? as u64 })
        })? {
            lane.changes.push(c?);
        }
        let mut sv = db.prepare("SELECT id, voice_index, json(tuplets) FROM voice WHERE movement_id = ? AND lane_index = ? ORDER BY voice_index")?;
        let voices: Vec<(i64, i64, String)> = sv.query_map(params![movement, li], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?;
        for (vid, index, tuplets) in voices {
            let tuplets: Vec<Tuplet> = serde_json::from_str::<Vec<Value>>(&tuplets)?
                .iter()
                .map(|t| Tuplet { start: frac(&t["s"]), length: frac(&t["l"]), actual: t["a"].as_i64().unwrap_or(3), normal: t["n"].as_i64().unwrap_or(2) })
                .collect();
            let mut sch = db.prepare("SELECT json(events) FROM voice_chunk WHERE voice_id = ? ORDER BY chunk_index")?;
            let chunks: Vec<String> = sch.query_map([vid], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
            let mut events = Vec::new();
            for c in chunks {
                for e in serde_json::from_str::<Vec<StoredEvent>>(&c)? {
                    events.push(e.into_event());
                }
            }
            lane.voices.push(Voice { id: vid as u64, index: index as u8, events: Arc::new(events), tuplets });
        }
        out.push(lane);
    }
    Ok(out)
}

/// A movement's `notation` JSON: structure marks, slurs, breaks,
/// automation, tweaks, cross-staff notes, endings; and per lane clefs,
/// texts, chord symbols and lines.
fn load_notation(n: &Value, m: &mut Movement) {
    for b in n["barlines"].as_array().into_iter().flatten() {
        m.barlines.push(Barline { id: b["id"].as_u64().unwrap_or(0), at: frac(&b["at"]), kind: BarKind::from_code(b["k"].as_str().unwrap_or("||")) });
    }
    for r in n["marks"].as_array().into_iter().flatten() {
        m.rehearsal.push(RehearsalMark { id: r["id"].as_u64().unwrap_or(0), at: frac(&r["at"]) });
    }
    for r in n["nav"].as_array().into_iter().flatten() {
        if let Some(kind) = r["k"].as_str().and_then(Nav::from_code) {
            m.navigation.push(NavMark { id: r["id"].as_u64().unwrap_or(0), at: frac(&r["at"]), kind });
        }
    }
    for s in n["slurs"].as_array().into_iter().flatten() {
        let id = |k: &str| s[k].as_u64().unwrap_or(0);
        m.slurs.push(Slur { id: id("id"), from: id("from"), to: id("to"), dir: s["dir"].as_i64().unwrap_or(0) as i8 });
    }
    for b in n["breaks"].as_array().into_iter().flatten() {
        m.breaks.push(Break { id: b["id"].as_u64().unwrap_or(0), at: frac(&b["at"]), page: b["page"].as_bool().unwrap_or(false), part: b["part"].as_u64() });
    }
    m.automation.extend(n["automation"].as_array().into_iter().flatten().map(automation_from));
    for f in n["frames"].as_array().into_iter().flatten() {
        let kind = match f["kind"].as_str() {
            Some("text") => FrameKind::Text { text: f["text"].as_str().unwrap_or("").to_string(), size: f["size"].as_f64().unwrap_or(2.2) },
            Some("picture") => FrameKind::Picture { data: Arc::new(unbase64(f["data"].as_str().unwrap_or(""))), height_mm: f["height_mm"].as_f64().unwrap_or(40.0) },
            Some("blank") => FrameKind::Blank,
            _ => continue,
        };
        m.frames.push(Frame { id: f["id"].as_u64().unwrap_or(0), at: frac(&f["at"]), kind });
    }
    for a in n["annotations"].as_array().into_iter().flatten() {
        m.annotations.push(Annotation {
            id: a["id"].as_u64().unwrap_or(0),
            page: a["page"].as_u64().unwrap_or(0) as usize,
            x: a["x"].as_f64().unwrap_or(0.0),
            y: a["y"].as_f64().unwrap_or(0.0),
            width: a["w"].as_f64().unwrap_or(30.0),
            size: a["size"].as_f64().unwrap_or(2.2),
            text: a["text"].as_str().unwrap_or("").to_string(),
        });
    }
    for t in n["tweaks"].as_array().into_iter().flatten() {
        let Some(head) = t["h"].as_u64() else { continue };
        m.tweaks.push(Tweak { head, velocity: t["v"].as_f64(), shift: t["s"].as_f64().unwrap_or(0.0), length: t["l"].as_f64() });
    }
    m.tweaks.sort_by_key(|t| t.head);
    for c in n["cross"].as_array().into_iter().flatten() {
        m.cross.push((c["e"].as_u64().unwrap_or(0), c["d"].as_i64().unwrap_or(0) as i8));
    }
    for e in n["endings"].as_array().into_iter().flatten() {
        m.endings.push(Ending { id: e["id"].as_u64().unwrap_or(0), from: frac(&e["from"]), to: frac(&e["to"]), passes: e["n"].as_u64().unwrap_or(1) as u8 });
    }
    // Per-lane items name their lane by index (a player's staves
    // share the player id).
    fn lane_of<'a>(lanes: &'a mut [Lane], v: &Value) -> Option<&'a mut Lane> {
        match v["li"].as_u64() {
            Some(i) => lanes.get_mut(i as usize),
            None => {
                let pid = v["p"].as_u64().unwrap_or(0);
                lanes.iter_mut().find(|l| l.player == pid)
            }
        }
    }
    for c in n["clefs"].as_array().into_iter().flatten() {
        if let Some(l) = lane_of(&mut m.lanes, c) {
            l.clefs.push(ClefChange { id: c["id"].as_u64().unwrap_or(0), at: frac(&c["at"]), clef: c["c"].as_str().unwrap_or("treble").into() });
        }
    }
    for t in n["texts"].as_array().into_iter().flatten() {
        if let Some(l) = lane_of(&mut m.lanes, t) {
            l.texts.push(TextItem {
                id: t["id"].as_u64().unwrap_or(0),
                at: frac(&t["at"]),
                text: t["t"].as_str().unwrap_or("").into(),
                kind: if t["k"].as_str() == Some("t") { TextKind::Technique } else { TextKind::Expression },
                shown: match t["s"].as_str() {
                    Some("s") => Shown::Score,
                    Some("p") => Shown::Parts,
                    _ => Shown::Both,
                },
            });
        }
    }
    // Small staves and ossias (only the lanes that are either).
    for st in n["staves"].as_array().into_iter().flatten() {
        if let Some(l) = lane_of(&mut m.lanes, st) {
            l.size = st["size"].as_f64().unwrap_or(1.0).clamp(0.4, 1.0) as f32;
            l.ossia = st["ossia"].as_bool().unwrap_or(false);
            l.division = st["division"].as_u64().unwrap_or(0).min(8) as u8;
            for d in st["divisi"].as_array().into_iter().flatten() {
                let (from, to) = (frac(&d["from"]), frac(&d["to"]));
                if from < to && l.divisi.last().is_none_or(|p| p.to <= from) {
                    l.divisi.push(DivisiSpan { id: d["id"].as_u64().unwrap_or(0), from, to, parts: d["parts"].as_u64().unwrap_or(2).clamp(2, 8) as u8, one_staff: d["one"].as_bool().unwrap_or(false) });
                }
            }
        }
    }
    for c in n["chords"].as_array().into_iter().flatten() {
        if let Some(l) = lane_of(&mut m.lanes, c) {
            l.chords.push(ChordSymbol { id: c["id"].as_u64().unwrap_or(0), at: frac(&c["at"]), text: c["c"].as_str().unwrap_or("").into(), kind: SymbolKind::from_code(c["k"].as_str().unwrap_or("chord")) });
        }
    }
    for c in n["lines"].as_array().into_iter().flatten() {
        if let (Some(l), Some(kind)) = (lane_of(&mut m.lanes, c), c["k"].as_str().and_then(LineKind::from_code)) {
            l.lines.push(LineSpan { id: c["id"].as_u64().unwrap_or(0), from: frac(&c["from"]), to: frac(&c["to"]), kind });
        }
    }
}

/// An automation lane: its target and points (time, value, held?).
fn automation_from(a: &Value) -> AutoLane {
    let id = |k: &str| a[k].as_u64().unwrap_or(0);
    let target = match a["t"].as_str() {
        Some("gain") => AutoTarget::Gain(id("track")),
        Some("pan") => AutoTarget::Pan(id("track")),
        Some("send") => AutoTarget::Send { track: id("track"), bus: id("bus") },
        Some("cc") => AutoTarget::Cc { track: id("track"), cc: id("cc").min(127) as u8 },
        Some("bend") => AutoTarget::PitchBend(id("track")),
        _ => AutoTarget::Param { node: id("node"), param: id("param") as u32 },
    };
    let points = a["points"].as_array().into_iter().flatten().filter_map(|p| Some(AutoPoint { at: corinzia_score::Frac::new(p[0].as_i64()?, p[1].as_i64()?.max(1)), value: p[2].as_f64()?, hold: p[3].as_bool().unwrap_or(false) })).collect();
    AutoLane { id: id("id"), target, points }
}

fn automation_json(a: &AutoLane) -> Value {
    let points: Vec<Value> = a.points.iter().map(|p| if p.hold { json!([p.at.num, p.at.den, p.value, true]) } else { json!([p.at.num, p.at.den, p.value]) }).collect();
    match a.target {
        AutoTarget::Gain(t) => json!({"id": a.id, "t": "gain", "track": t, "points": points}),
        AutoTarget::Pan(t) => json!({"id": a.id, "t": "pan", "track": t, "points": points}),
        AutoTarget::Param { node, param } => json!({"id": a.id, "t": "param", "node": node, "param": param, "points": points}),
        AutoTarget::Send { track, bus } => json!({"id": a.id, "t": "send", "track": track, "bus": bus, "points": points}),
        AutoTarget::Cc { track, cc } => json!({"id": a.id, "t": "cc", "track": track, "cc": cc, "points": points}),
        AutoTarget::PitchBend(t) => json!({"id": a.id, "t": "bend", "track": t, "points": points}),
    }
}

#[derive(Deserialize)]
struct StoredHead {
    id: u64,
    p: [i64; 3],
    #[serde(default)]
    t: i64,
    #[serde(default)]
    v: i64,
}
#[derive(Deserialize)]
struct StoredEvent {
    id: u64,
    k: String,
    s: [i64; 2],
    d: [i64; 2],
    #[serde(default)]
    a: u32,
    #[serde(default, rename = "dyn")]
    dynamic: Option<u8>,
    #[serde(default)]
    sp: u16,
    #[serde(default)]
    h: Vec<StoredHead>,
    #[serde(default)]
    ly: Vec<StoredLyric>,
    #[serde(default)]
    g: Vec<StoredGrace>,
    #[serde(default)]
    fg: Vec<u8>,
    #[serde(default)]
    st: Vec<u8>,
}
#[derive(Deserialize)]
struct StoredGrace {
    id: u64,
    #[serde(default)]
    h: Vec<StoredHead>,
    #[serde(default)]
    b: u8,
    #[serde(default)]
    sl: bool,
    #[serde(default)]
    su: bool,
}
impl StoredHead {
    fn head(&self) -> Head {
        Head { id: self.id, pitch: Pitch { step: self.p[0] as i8, alter: self.p[1] as i8, octave: self.p[2] as i8 }, tie: self.t != 0, velocity: self.v as u8 }
    }
}
fn head_json(h: &Head) -> Value {
    json!({"id": h.id, "p": [h.pitch.step, h.pitch.alter, h.pitch.octave], "t": h.tie as i32, "v": h.velocity})
}
#[derive(Deserialize)]
struct StoredLyric {
    #[serde(default)]
    v: u8,
    t: String,
    #[serde(default)]
    h: bool,
    #[serde(default)]
    x: bool,
}
impl StoredEvent {
    fn into_event(self) -> Event {
        Event {
            strings: self.st,
            id: self.id,
            kind: match self.k.as_str() {
                "r" => EventKind::Rest,
                "c" => EventKind::Chord,
                _ => EventKind::Note,
            },
            start: Frac::new(self.s[0], self.s[1].max(1)),
            duration: Frac::new(self.d[0], self.d[1].max(1)),
            heads: self.h.iter().map(StoredHead::head).collect(),
            articulations: self.a,
            dynamic: self.dynamic,
            spans: self.sp,
            lyrics: self.ly.into_iter().map(|l| Lyric { verse: l.v.max(1), text: l.t, hyphen: l.h, extend: l.x }).collect(),
            fingering: self.fg,
            graces: self.g.iter().map(|g| Grace { id: g.id, heads: g.h.iter().map(StoredHead::head).collect(), base: if g.b == 0 { 8 } else { g.b }, slash: g.sl, slur: g.su }).collect(),
        }
    }
}

fn event_json(e: &Event) -> Value {
    let mut o = json!({
        "id": e.id,
        "k": match e.kind { EventKind::Rest => "r", EventKind::Chord => "c", EventKind::Note => "n" },
        "s": jfrac(e.start),
        "d": jfrac(e.duration),
        "a": e.articulations,
        "h": e.heads.iter().map(head_json).collect::<Vec<_>>(),
    });
    if !e.fingering.is_empty() {
        o["fg"] = json!(e.fingering);
    }
    if e.strings.iter().any(|s| *s > 0) {
        o["st"] = json!(e.strings);
    }
    if !e.graces.is_empty() {
        o["g"] = Value::Array(e.graces.iter().map(|g| json!({"id": g.id, "h": g.heads.iter().map(head_json).collect::<Vec<_>>(), "b": g.base, "sl": g.slash, "su": g.slur})).collect());
    }
    if let Some(d) = e.dynamic {
        o["dyn"] = json!(d);
    }
    if e.spans != 0 {
        o["sp"] = json!(e.spans);
    }
    if !e.lyrics.is_empty() {
        o["ly"] = Value::Array(
            e.lyrics
                .iter()
                .map(|l| {
                    let mut x = json!({"v": l.verse, "t": l.text});
                    if l.hyphen {
                        x["h"] = json!(true);
                    }
                    if l.extend {
                        x["x"] = json!(true);
                    }
                    x
                })
                .collect(),
        );
    }
    o
}

fn layout_from(v: &Value, d: Layout) -> Layout {
    let f = |k: &str, d: f64| v[k].as_f64().unwrap_or(d);
    Layout {
        page_width_mm: f("page_width_mm", d.page_width_mm),
        page_height_mm: f("page_height_mm", d.page_height_mm),
        landscape: v["landscape"].as_bool().unwrap_or(d.landscape),
        staff_mm: f("staff_mm", d.staff_mm),
        margin_y_mm: f("margin_y_mm", d.margin_y_mm),
        margin_x_mm: f("margin_x_mm", d.margin_x_mm),
        spacing: f("spacing", d.spacing),
        staff_distance: f("staff_distance", d.staff_distance),
        system_gap: f("system_gap", d.system_gap),
        bars_per_system: v["bars_per_system"].as_u64().unwrap_or(d.bars_per_system as u64) as u32,
        page_numbers: v["page_numbers"].as_bool().unwrap_or(d.page_numbers),
        condense: v["condense"].as_bool().unwrap_or(d.condense),
        hide_empty: v["hide_empty"].as_bool().unwrap_or(d.hide_empty),
        bar_numbers: v["bar_numbers"].as_str().and_then(BarNumbering::from_code).unwrap_or(d.bar_numbers),
        bar_numbers_boxed: v["bar_numbers_boxed"].as_bool().unwrap_or(d.bar_numbers_boxed),
        bar_numbers_below: v["bar_numbers_below"].as_bool().unwrap_or(d.bar_numbers_below),
        header: v["header"].as_str().map(String::from).unwrap_or(d.header),
        footer: v["footer"].as_str().map(String::from).unwrap_or(d.footer),
        title_page: v["title_page"].as_bool().unwrap_or(d.title_page),
        music_font: v["music_font"].as_str().map(String::from).unwrap_or(d.music_font),
        text_font: v["text_font"].as_str().map(String::from).unwrap_or(d.text_font),
        text: {
            let mut t = d.text;
            for (k, st) in t.0.iter_mut().enumerate() {
                let s = &v["text"][TEXT_KINDS[k]];
                st.scale = s["scale"].as_f64().unwrap_or(st.scale);
                st.italic = s["italic"].as_bool().unwrap_or(st.italic);
                st.bold = s["bold"].as_bool().unwrap_or(st.bold);
            }
            t
        },
    }
}

fn layout_json(l: &Layout) -> Value {
    json!({
        "page_width_mm": l.page_width_mm, "page_height_mm": l.page_height_mm, "landscape": l.landscape,
        "staff_mm": l.staff_mm, "margin_y_mm": l.margin_y_mm, "margin_x_mm": l.margin_x_mm,
        "spacing": l.spacing, "staff_distance": l.staff_distance, "system_gap": l.system_gap,
        "bars_per_system": l.bars_per_system, "page_numbers": l.page_numbers, "condense": l.condense, "hide_empty": l.hide_empty,
        "bar_numbers": l.bar_numbers.code(), "bar_numbers_boxed": l.bar_numbers_boxed, "bar_numbers_below": l.bar_numbers_below,
        "header": l.header, "footer": l.footer, "title_page": l.title_page,
        "music_font": l.music_font, "text_font": l.text_font,
        "text": TEXT_KINDS.iter().zip(l.text.0.iter()).map(|(k, s)| (k.to_string(), json!({"scale": s.scale, "italic": s.italic, "bold": s.bold}))).collect::<serde_json::Map<_, _>>(),
    })
}

/// Writes the whole project. Rows that no longer exist are removed.
fn clip_from(c: &Value) -> Option<AudioClip> {
    let f = |k: &str| c[k].as_f64().unwrap_or(0.0);
    Some(AudioClip {
        id: c["id"].as_u64()?,
        name: c["name"].as_str().unwrap_or("").to_string(),
        file: c["file"].as_str()?.to_string(),
        movement: c["movement"].as_u64()?,
        at: f("at"),
        offset: f("offset"),
        length: f("length"),
        fade_in: f("fade_in"),
        fade_out: f("fade_out"),
        gain_db: f("db"),
        mute: c["mute"].as_bool().unwrap_or(false),
        cue: c["cue"].as_u64(),
        cue_line: c["cue_line"].as_bool().unwrap_or(false),
        fade_in_shape: FadeShape::from_code(c["fade_in_shape"].as_u64().unwrap_or(0)),
        fade_out_shape: FadeShape::from_code(c["fade_out_shape"].as_u64().unwrap_or(0)),
        warp: c["warp"].as_array().map(|a| a.iter().filter_map(|m| Some(WarpMarker { file: m[0].as_f64()?, played: m[1].as_f64()? })).collect()).unwrap_or_default(),
        warp_mode: if c["warp_mode"].as_u64() == Some(1) { WarpMode::Varispeed } else { WarpMode::KeepPitch },
    })
}

fn clip_json(c: &AudioClip) -> Value {
    let mut v = json!({"id": c.id, "name": c.name, "file": c.file, "movement": c.movement, "at": c.at, "offset": c.offset, "length": c.length,
           "fade_in": c.fade_in, "fade_out": c.fade_out, "db": c.gain_db, "mute": c.mute, "cue": c.cue, "cue_line": c.cue_line});
    if c.fade_in_shape != FadeShape::Linear {
        v["fade_in_shape"] = json!(c.fade_in_shape.code());
    }
    if c.fade_out_shape != FadeShape::Linear {
        v["fade_out_shape"] = json!(c.fade_out_shape.code());
    }
    if !c.warp.is_empty() {
        v["warp"] = json!(c.warp.iter().map(|m| [m.file, m.played]).collect::<Vec<_>>());
    }
    if c.warp_mode == WarpMode::Varispeed {
        v["warp_mode"] = json!(1);
    }
    v
}

pub fn save(project: &Project, path: &Path) -> Result<()> {
    let mut db = open_db(path)?;
    let tx = db.transaction()?;
    tx.execute(
        "INSERT INTO project(id, title, composer, sample_rate, next_id) VALUES (1, ?, ?, ?, ?) \
         ON CONFLICT(id) DO UPDATE SET title=excluded.title, composer=excluded.composer, \
         sample_rate=excluded.sample_rate, next_id=excluded.next_id",
        params![project.title, project.composer, project.sample_rate, project.next_id as i64],
    )?;
    save_settings(&tx, project)?;
    save_graph(&tx, project)?;
    save_tracks(&tx, project)?;
    save_players(&tx, project)?;
    for m in &project.movements {
        save_movement(&tx, m)?;
    }
    tx.execute("DELETE FROM movement WHERE id NOT IN (SELECT value FROM json_each(?))", [id_list(project.movements.iter().map(|m| m.id))])?;
    tx.commit()?;
    Ok(())
}

/// Ids as a JSON array, for `json_each`.
fn id_list(ids: impl Iterator<Item = u64>) -> String {
    Value::Array(ids.map(|i| json!(i)).collect()).to_string()
}

/// The `setting` rows: layouts, page texts, instruments' kinds, drums and
/// tunings, the mixer, chants, motifs and the performance switches.
fn save_settings(tx: &rusqlite::Transaction, project: &Project) -> Result<()> {
    let texts = json!({"subtitle": project.subtitle, "lyricist": project.lyricist, "arranger": project.arranger, "copyright": project.copyright});
    let drums: serde_json::Map<String, Value> = project
        .instruments
        .iter()
        .filter(|i| !i.drums.is_empty())
        .map(|i| (i.id.to_string(), json!(i.drums.iter().map(|d| json!({"name": d.name, "step": d.position.step, "octave": d.position.octave, "key": d.key, "head": d.head.code()})).collect::<Vec<_>>())))
        .collect();
    let tunings: serde_json::Map<String, Value> = project.instruments.iter().filter(|i| !i.tuning.is_empty()).map(|i| (i.id.to_string(), json!(i.tuning))).collect();
    let capos: serde_json::Map<String, Value> = project.instruments.iter().filter(|i| i.capo > 0).map(|i| (i.id.to_string(), json!(i.capo))).collect();
    let kinds: serde_json::Map<String, Value> = project
        .instruments
        .iter()
        .map(|i| {
            let mut v = json!({"kind": i.kind.map(|k| k.id), "players": i.players});
            if i.lyrics != crate::LyricLanguage::English {
                v["lyrics"] = json!(i.lyrics.code());
            }
            (i.id.to_string(), v)
        })
        .collect();
    for (key, value) in [
        ("layout", layout_json(&project.layout)),
        ("part_layout", layout_json(&project.part_layout)),
        ("texts", texts),
        ("drums", Value::Object(drums)),
        ("tunings", Value::Object(tunings)),
        ("capos", Value::Object(capos)),
        ("kinds", Value::Object(kinds)),
        ("mixer", mixer_json(project)),
        ("chants", serde_json::to_value(&project.chants)?),
        ("motifs", serde_json::to_value(&project.motifs)?),
        ("performance", json!({"phrasing": project.phrasing})),
    ] {
        tx.execute("INSERT INTO setting(key, value) VALUES (?, jsonb(?)) ON CONFLICT(key) DO UPDATE SET value = excluded.value", params![key, value.to_string()])?;
    }
    Ok(())
}

/// The `mixer` setting (see `load_mixer`); tracks with nothing to say are left out.
fn mixer_json(project: &Project) -> Value {
    let tracks: serde_json::Map<String, Value> = project
        .tracks
        .iter()
        .filter(|t| !t.inserts.is_empty() || !t.sends.is_empty() || t.program.is_some() || t.dynamics_cc.is_some() || !t.techniques.is_empty() || t.audio || t.color.is_some() || !t.folder.is_empty() || t.output_bus.is_some())
        .map(|t| {
            (
                t.id.to_string(),
                json!({
                    "tech": t.techniques.iter().map(technique_json).collect::<Vec<_>>(),
                    "dyn_cc": t.dynamics_cc,
                    "inserts": t.inserts,
                    "sends": t.sends.iter().map(|s| json!({"bus": s.bus, "db": s.gain_db, "pre": s.pre})).collect::<Vec<_>>(),
                    "program": t.program,
                    "bank": t.bank,
                    "color": t.color,
                    "folder": t.folder,
                    "out": t.output_bus.filter(|b| project.bus(*b).is_some()),
                    "audio": t.audio,
                    "clips": t.clips.iter().map(clip_json).collect::<Vec<_>>(),
                }),
            )
        })
        .collect();
    json!({
        "tracks": tracks,
        "room": project.room.as_ref().map(|r| json!({"on": r.on, "width": r.width, "depth": r.depth, "height": r.height, "rt": r.reverb_time, "bright": r.brightness, "tree_x": r.tree.0, "tree_y": r.tree.1, "tree_w": r.tree_width, "mics": r.mics, "extra": r.extra.iter().map(mic_json).collect::<Vec<_>>(), "seats": r.seats.iter().map(|s| json!({"t": s.track, "x": s.x, "y": s.y})).collect::<Vec<_>>()})),
        "drum_room": project.drum_room.as_ref().map(|r| json!({"on": r.on, "width": r.width, "depth": r.depth, "height": r.height, "rt": r.reverb_time, "bright": r.brightness, "kit_x": r.kit.0, "kit_y": r.kit.1, "mics": r.mics.iter().map(mic_json).collect::<Vec<_>>()})),
        "buses": project.buses.iter().map(|b| json!({"id": b.id, "name": b.name, "inserts": b.inserts, "db": b.gain_db, "pan": b.pan, "mute": b.mute, "solo": b.solo, "out": b.output})).collect::<Vec<_>>(),
        "master": {"inserts": project.master.inserts, "db": project.master.gain_db},
    })
}

/// The audio graph. Upserts, not REPLACE: replacing a node row would
/// delete it first and cascade to its state and edges.
fn save_graph(tx: &rusqlite::Transaction, project: &Project) -> Result<()> {
    for n in &project.nodes {
        let kind = match n.kind {
            NodeKind::Plugin => "clap",
            NodeKind::Bus => "bus",
            NodeKind::Master => "master",
        };
        let opt = |s: &str| (!s.is_empty()).then(|| s.to_string());
        tx.execute(
            "INSERT INTO audio_node(id, kind, name, clap_bundle, clap_plugin_id, bypassed) VALUES (?,?,?,?,?,?) \
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind, name=excluded.name, clap_bundle=excluded.clap_bundle, \
             clap_plugin_id=excluded.clap_plugin_id, bypassed=excluded.bypassed",
            params![n.id as i64, kind, n.name, opt(&n.bundle), opt(&n.plugin_id), n.bypassed as i64],
        )?;
    }
    tx.execute("DELETE FROM audio_node WHERE id NOT IN (SELECT value FROM json_each(?))", [id_list(project.nodes.iter().map(|n| n.id))])?;
    tx.execute("DELETE FROM audio_edge", [])?;
    for e in &project.edges {
        tx.execute("INSERT OR IGNORE INTO audio_edge(from_node, from_port, to_node, to_port, gain) VALUES (?,?,?,?,?)", params![e.from as i64, e.from_port, e.to as i64, e.to_port, e.gain])?;
    }
    for (id, state) in &project.plugin_state {
        if project.node(*id).is_none() {
            continue;
        }
        let hash = fnv1a(state).to_le_bytes().to_vec();
        tx.execute(
            "INSERT INTO plugin_state(node_id, state, state_hash) VALUES (?,?,?) ON CONFLICT(node_id) DO UPDATE SET \
             state=excluded.state, state_hash=excluded.state_hash, saved_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') \
             WHERE plugin_state.state_hash IS NOT excluded.state_hash",
            params![*id as i64, state.as_slice(), hash],
        )?;
    }
    tx.execute("DELETE FROM plugin_state WHERE node_id NOT IN (SELECT value FROM json_each(?))", [id_list(project.plugin_state.keys().copied())])?;
    Ok(())
}

fn save_tracks(tx: &rusqlite::Transaction, project: &Project) -> Result<()> {
    for (ord, t) in project.tracks.iter().enumerate() {
        let node = t.instrument_node.filter(|n| node_exists(tx, *n));
        let bus = t.output_bus.filter(|n| node_exists(tx, *n));
        tx.execute(
            "INSERT INTO track(id, ordinal, name, instrument_node_id, note_port, midi_channel, gain_db, pan, mute, solo, output_bus_id) \
             VALUES (?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET ordinal=excluded.ordinal, name=excluded.name, \
             instrument_node_id=excluded.instrument_node_id, note_port=excluded.note_port, midi_channel=excluded.midi_channel, \
             gain_db=excluded.gain_db, pan=excluded.pan, mute=excluded.mute, solo=excluded.solo, output_bus_id=excluded.output_bus_id",
            params![t.id as i64, ord as i64, t.name, node.map(|v| v as i64), t.note_port, t.midi_channel, t.gain_db, t.pan, t.mute as i64, t.solo as i64, bus.map(|v| v as i64)],
        )?;
    }
    tx.execute("DELETE FROM track WHERE id NOT IN (SELECT value FROM json_each(?))", [id_list(project.tracks.iter().map(|t| t.id))])?;
    Ok(())
}

fn save_players(tx: &rusqlite::Transaction, project: &Project) -> Result<()> {
    for (ord, pl) in project.players.iter().enumerate() {
        tx.execute("INSERT INTO player(id, ordinal, name) VALUES (?,?,?) ON CONFLICT(id) DO UPDATE SET ordinal=excluded.ordinal, name=excluded.name", params![pl.id as i64, ord as i64, pl.name])?;
        for (iord, iid) in pl.instruments.iter().enumerate() {
            let Some(i) = project.instrument(*iid) else { continue };
            tx.execute(
                "INSERT INTO instrument(id, player_id, ordinal, name, engraver_name, transposition_steps, transposition_semitones, clef, track_id) \
                 VALUES (?,?,?,?,?,?,?,?,?) \
                 ON CONFLICT(id) DO UPDATE SET player_id=excluded.player_id, ordinal=excluded.ordinal, name=excluded.name, \
                 engraver_name=excluded.engraver_name, transposition_steps=excluded.transposition_steps, \
                 transposition_semitones=excluded.transposition_semitones, clef=excluded.clef, track_id=excluded.track_id",
                params![i.id as i64, pl.id as i64, iord as i64, i.name, i.engraver_name, i.transposition.steps, i.transposition.semitones, i.clef, i.track.map(|v| v as i64)],
            )?;
        }
    }
    tx.execute("DELETE FROM instrument WHERE id NOT IN (SELECT value FROM json_each(?))", [id_list(project.instruments.iter().map(|i| i.id))])?;
    tx.execute("DELETE FROM player WHERE id NOT IN (SELECT value FROM json_each(?))", [id_list(project.players.iter().map(|p| p.id))])?;
    Ok(())
}

/// A movement's row (tempo, meter, keys and the notation as JSON) and its lanes.
fn save_movement(tx: &rusqlite::Transaction, m: &Movement) -> Result<()> {
    let arr = |items: Vec<Value>| Value::Array(items).to_string();
    let tempo = arr(m
        .tempo
        .iter()
        .map(|t| {
            let mut o = json!({"at": jfrac(t.at), "bpm": t.bpm, "ramp": t.ramp});
            if !t.text.is_empty() {
                o["text"] = json!(t.text);
            }
            if t.hidden {
                o["hidden"] = json!(true);
            }
            if t.mark_hidden {
                o["mark_hidden"] = json!(true);
            }
            o
        })
        .collect());
    let meter = arr(m
        .meter
        .iter()
        .map(|t| {
            let mut j = json!({"at": jfrac(t.at), "num": t.num, "den": t.den, "pickup": t.pickup});
            if t.beams[0] > 0 {
                j["beams"] = json!(t.beams.iter().take_while(|b| **b > 0).collect::<Vec<_>>());
            }
            if t.hidden {
                j["hidden"] = json!(true);
            }
            if t.common {
                j["common"] = json!(true);
            }
            j
        })
        .collect());
    let keys = arr(m.keys.iter().map(|k| json!({"at": jfrac(k.at), "fifths": k.fifths, "minor": k.minor})).collect());
    tx.execute(
        "INSERT INTO movement(id, ordinal, title, length_num, length_den, revision, tempo, meter, keys, notation) \
         VALUES (?,?,?,?,?,?,jsonb(?),jsonb(?),jsonb(?),jsonb(?)) ON CONFLICT(id) DO UPDATE SET ordinal=excluded.ordinal, \
         title=excluded.title, length_num=excluded.length_num, length_den=excluded.length_den, revision=excluded.revision, \
         tempo=excluded.tempo, meter=excluded.meter, keys=excluded.keys, notation=excluded.notation",
        params![m.id as i64, m.ordinal, m.title, m.length.num, m.length.den, m.revision as i64, tempo, meter, keys, notation_json(m)],
    )?;
    save_lanes(tx, m)
}

/// A movement's `notation` JSON (see `load_notation`).
fn notation_json(m: &Movement) -> String {
    let mut clefs = Vec::new();
    let mut texts = Vec::new();
    let mut chords = Vec::new();
    let mut lines = Vec::new();
    for (li, l) in m.lanes.iter().enumerate() {
        chords.extend(l.chords.iter().map(|c| json!({"id": c.id, "li": li, "at": jfrac(c.at), "c": c.text, "k": c.kind.code()})));
        clefs.extend(l.clefs.iter().map(|c| json!({"id": c.id, "li": li, "at": jfrac(c.at), "c": c.clef})));
        texts.extend(l.texts.iter().map(|t| {
            json!({
                "id": t.id, "li": li, "at": jfrac(t.at), "t": t.text,
                "k": if t.kind == TextKind::Technique { "t" } else { "x" },
                "s": match t.shown { Shown::Both => "", Shown::Score => "s", Shown::Parts => "p" }
            })
        }));
        lines.extend(l.lines.iter().map(|x| json!({"id": x.id, "li": li, "from": jfrac(x.from), "to": jfrac(x.to), "k": x.kind.code()})));
    }
    json!({
        "barlines": m.barlines.iter().map(|b| json!({"id": b.id, "at": jfrac(b.at), "k": b.kind.code()})).collect::<Vec<_>>(),
        "marks": m.rehearsal.iter().map(|r| json!({"id": r.id, "at": jfrac(r.at)})).collect::<Vec<_>>(),
        "nav": m.navigation.iter().map(|r| json!({"id": r.id, "at": jfrac(r.at), "k": r.kind.code()})).collect::<Vec<_>>(),
        "endings": m.endings.iter().map(|e| json!({"id": e.id, "from": jfrac(e.from), "to": jfrac(e.to), "n": e.passes})).collect::<Vec<_>>(),
        "slurs": m.slurs.iter().map(|s| json!({"id": s.id, "from": s.from, "to": s.to, "dir": s.dir})).collect::<Vec<_>>(),
        "automation": m.automation.iter().map(automation_json).collect::<Vec<_>>(),
        "cross": m.cross.iter().map(|c| json!({"e": c.0, "d": c.1})).collect::<Vec<_>>(),
        "frames": m.frames.iter().map(|f| match &f.kind {
            FrameKind::Text { text, size } => json!({"id": f.id, "at": jfrac(f.at), "kind": "text", "text": text, "size": size}),
            FrameKind::Picture { data, height_mm } => json!({"id": f.id, "at": jfrac(f.at), "kind": "picture", "data": base64(data), "height_mm": height_mm}),
            FrameKind::Blank => json!({"id": f.id, "at": jfrac(f.at), "kind": "blank"}),
        }).collect::<Vec<_>>(),
        "annotations": m.annotations.iter().map(|a| json!({"id": a.id, "page": a.page, "x": a.x, "y": a.y, "w": a.width, "size": a.size, "text": a.text})).collect::<Vec<_>>(),
        "tweaks": m.tweaks.iter().filter(|t| !t.is_empty()).map(|t| json!({"h": t.head, "v": t.velocity, "s": t.shift, "l": t.length})).collect::<Vec<_>>(),
        "breaks": m.breaks.iter().map(|b| json!({"id": b.id, "at": jfrac(b.at), "page": b.page, "part": b.part})).collect::<Vec<_>>(),
        "clefs": clefs,
        "texts": texts,
        "chords": chords,
        "staves": m.lanes.iter().enumerate().filter(|(_, l)| l.size != 1.0 || l.ossia || l.division != 0 || !l.divisi.is_empty()).map(|(li, l)| json!({"li": li, "size": l.size, "ossia": l.ossia, "division": l.division, "divisi": l.divisi.iter().map(|d| json!({"id": d.id, "from": jfrac(d.from), "to": jfrac(d.to), "parts": d.parts, "one": d.one_staff})).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "lines": lines,
    })
    .to_string()
}

/// A movement's lanes, instrument changes and voices (events in chunks of
/// `CHUNK_WHOLE_NOTES`). Voices that are gone (or moved lanes) go first,
/// then the lanes past the end.
fn save_lanes(tx: &rusqlite::Transaction, m: &Movement) -> Result<()> {
    let all_voices = id_list(m.lanes.iter().flat_map(|l| l.voices.iter().map(|v| v.id)));
    tx.execute("DELETE FROM voice WHERE movement_id = ? AND id NOT IN (SELECT value FROM json_each(?))", params![m.id as i64, all_voices])?;
    tx.execute("DELETE FROM lane WHERE movement_id = ? AND lane_index >= ?", params![m.id as i64, m.lanes.len() as i64])?;
    for (li, l) in m.lanes.iter().enumerate() {
        tx.execute(
            "INSERT INTO lane(movement_id, lane_index, player_id) VALUES (?,?,?) ON CONFLICT(movement_id, lane_index) DO UPDATE SET player_id=excluded.player_id",
            params![m.id as i64, li as i64, l.player as i64],
        )?;
        tx.execute("DELETE FROM instrument_change WHERE movement_id = ? AND lane_index = ?", params![m.id as i64, li as i64])?;
        for c in &l.changes {
            tx.execute(
                "INSERT INTO instrument_change(id, movement_id, lane_index, at_num, at_den, instrument_id) VALUES (?,?,?,?,?,?)",
                params![c.id as i64, m.id as i64, li as i64, c.at.num, c.at.den, c.instrument as i64],
            )?;
        }
        for v in &l.voices {
            let tuplets = Value::Array(v.tuplets.iter().map(|t| json!({"s": jfrac(t.start), "l": jfrac(t.length), "a": t.actual, "n": t.normal})).collect()).to_string();
            tx.execute(
                "INSERT INTO voice(id, movement_id, lane_index, voice_index, tuplets) VALUES (?,?,?,?,jsonb(?)) \
                 ON CONFLICT(id) DO UPDATE SET lane_index=excluded.lane_index, voice_index=excluded.voice_index, tuplets=excluded.tuplets",
                params![v.id as i64, m.id as i64, li as i64, v.index, tuplets],
            )?;
            tx.execute("DELETE FROM voice_chunk WHERE voice_id = ?", [v.id as i64])?;
            let mut i = 0;
            while i < v.events.len() {
                let ci = chunk_of(v.events[i].start);
                let mut j = i;
                while j < v.events.len() && chunk_of(v.events[j].start) == ci {
                    j += 1;
                }
                let chunk = Value::Array(v.events[i..j].iter().map(event_json).collect()).to_string();
                tx.execute("INSERT INTO voice_chunk(voice_id, chunk_index, events) VALUES (?,?,jsonb(?))", params![v.id as i64, ci, chunk])?;
                i = j;
            }
        }
    }
    Ok(())
}

/// 64-bit FNV-1a, for plugin_state.state_hash (skip rewriting unchanged state).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn node_exists(tx: &rusqlite::Transaction, id: u64) -> bool {
    tx.query_row("SELECT 1 FROM audio_node WHERE id = ?", [id as i64], |_| Ok(())).optional().ok().flatten().is_some()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Bytes as base64 (a picture in the project's JSON).
fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for k in 0..4 {
            out.push(if k <= c.len() { B64[(n >> (18 - 6 * k) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

/// Base64 back to bytes (what is not base64 is skipped).
fn unbase64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let Some(v) = B64.iter().position(|&b| b == c) else { continue };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// A room's microphone, as saved.
fn mic_json(m: &Mic) -> Value {
    json!({"name": m.name, "x": m.x, "y": m.y, "h": m.height, "aim": m.aim, "p": m.pattern, "bus": m.bus})
}

fn mic_from(m: &Value) -> Option<Mic> {
    Some(Mic { name: m["name"].as_str().unwrap_or("Mic").to_string(), x: m["x"].as_f64()?, y: m["y"].as_f64()?, height: m["h"].as_f64().unwrap_or(3.2), aim: m["aim"].as_f64().unwrap_or(0.0), pattern: m["p"].as_f64().unwrap_or(1.0), bus: m["bus"].as_u64().unwrap_or(0) })
}

#[cfg(test)]
mod base64_tests {
    #[test]
    fn round_trips() {
        for data in [&b""[..], b"a", b"ab", b"abc", b"abcd", &[0, 255, 7, 128, 64]] {
            assert_eq!(super::unbase64(&super::base64(data)), data);
        }
        assert_eq!(super::base64(b"Man"), "TWFu");
        assert_eq!(super::base64(b"Ma"), "TWE=");
    }
}

