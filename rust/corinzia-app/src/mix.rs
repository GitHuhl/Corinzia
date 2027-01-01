//! The Mix tab: a strip per track (instrument plugin, effects, output,
//! sends, gain fader, pan, mute, solo), then the buses and the master, and
//! beside them the plugin browser for the selected strip or the selected
//! effect's parameters. A click on a strip's instrument shows its editor.

use crate::editor::MASTER;
use crate::fader::{Fader, Meter, PanKnob, MIN_DB};
use crate::playback::Playback;
use corinzia_model::{Id, Project};
use iced::widget::{button, canvas, column, container, pick_list, row, scrollable, slider, text, Space};
use iced::{Alignment, Element, Length};

/// The mixer's strips (scrolled by the wheel).
pub const MIXER_STRIPS: &str = "mixer-strips";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum MixMsg {
    /// The wheel over the mixer's strips (lines or pixels down): along them.
    Wheel(f32),
    Select(Id),
    AddAudioTrack,
    RemoveTrack(Id),
    /// Choose a sound file for an audio track.
    AddAudio(Id),
    /// The selected clip: its name, gain (dB), mute, the staff its cue is
    /// on (by player name, or "None"), the cue's line, removal.
    ClipName(String),
    ClipGain(f64),
    ClipMute,
    ClipCue(String),
    ClipCueLine,
    /// The selected clip's fade curves (by name).
    FadeInShape(String),
    FadeOutShape(String),
    /// The selected clip cut at its silences (the quiet parts gone).
    StripSilence,
    /// Stretch markers: put on the selected clip's beats, each moved onto
    /// the score's beat; all removed; how the sound is stretched (by name).
    StretchToBeats,
    ClearStretch,
    WarpMode(String),
    /// The score's tempo follows the selected clip's beats; its beat
    /// ("Auto" or a note value); every beat or bar by bar.
    FollowClip,
    FollowUnit(String),
    FollowBars(bool),
    /// The movement's followed tempo removed (back to its marks).
    ForgetFollowed,
    /// Split the selected clip at the playhead (or the caret).
    ClipSplit,
    ClipRemove,
    /// Puts out a strip's clip light.
    ClearClip(Id),
    /// A track plays through another's plugin instance (track, host).
    Share(Id, Id),
    /// A send (track, index) before the fader or after it.
    SendPre(Id, usize),
    /// A bus's output by label ("Master" or a bus name).
    BusOutput(Id, String),
    /// A track's colour (none: by position) and folder (typed).
    Color(Id, Option<u32>),
    Folder(Id, String),
    /// Shows the track plugin's editor, or closes it when open.
    Editor(Id),
    /// Gain, pan and mute of a track, a bus or the master (`MASTER`).
    Gain(Id, f64),
    Pan(Id, f64),
    Released,
    Mute(Id),
    Solo(Id),
    Assign(Id, usize), // plugin index in Playback::plugins
    Rescan,
    /// The divider before the side panel dragged (none: let go).
    SplitSide(Option<f32>),
    /// An effect from `Playback::plugins` at the end of a strip's chain.
    AddEffect(Id, usize),
    /// Selects an effect (its parameters show beside the strips).
    SelectEffect(Id),
    EffectEditor(Id),
    RemoveEffect(Id, Id),
    MoveEffect(Id, Id, i32),
    Bypass(Id),
    Param(Id, u32, f64),
    AddBus,
    RemoveBus(Id),
    /// A track's output by its label ("Master" or a bus name).
    Output(Id, String),
    ToggleSend(Id, Id),
    SendLevel(Id, usize, f64),
    PresetName(String),
    SavePreset(Target),
    LoadPreset(Target, String),
    DeletePreset(Target, String),
    /// A track's MIDI program by its label ("41 Violin", or "None").
    Program(Id, String),
    /// The automation a track's arrange lane shows, by its label ("Off": none).
    AutoShow(Id, String),
    /// Dynamics as a controller, by label.
    DynamicsCc(Id, String),
    /// The track's expression map: add a line, remove one, or change one
    /// (technique, kind of switch, value, second value: all by label).
    TechAdd(Id),
    TechRemove(Id, usize),
    TechEdit(Id, usize, TechField, String),
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum TechField {
    Technique,
    Kind,
    Value,
    Value2,
}

/// Techniques a map line can name: texts, then articulations.
pub fn technique_names() -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for (_, t) in corinzia_perform::TECHNIQUES {
        if !v.iter().any(|x| x == t) {
            v.push(t.to_string());
        }
    }
    v.extend(corinzia_perform::ARTICULATIONS.iter().map(|s| s.to_string()));
    v
}

pub const SWITCH_KINDS: [&str; 4] = ["Keyswitch", "Program", "Controller", "Channel"];

/// A key's name, middle C as C4 ("C-1" for 0).
pub fn key_name(k: u8) -> String {
    const N: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", N[(k % 12) as usize], k as i32 / 12 - 1)
}

/// A choice and its options, as a pick list shows them.
type Choice = (String, Vec<String>);

/// A switch line's labels: (kind, value, its choices, the second value).
fn switch_labels(a: corinzia_model::SwitchAction) -> (&'static str, String, Vec<String>, Option<Choice>) {
    use corinzia_model::SwitchAction::*;
    let numbers = |n: u32, from: u32| (from..from + n).map(|i| i.to_string()).collect::<Vec<_>>();
    match a {
        Keyswitch(k) => ("Keyswitch", key_name(k), (0..128).map(key_name).collect(), None),
        Program(p) => ("Program", crate::presets::program_label(p), (0..128).map(crate::presets::program_label).collect(), None),
        Cc(c, v) => ("Controller", format!("CC{c}"), (0..128).map(|i| format!("CC{i}")).collect(), Some((v.to_string(), numbers(128, 0)))),
        Channel(c) => ("Channel", (c + 1).to_string(), numbers(16, 1), None),
    }
}

/// The expression map table of a track.
fn techniques_block<'a>(t: &'a corinzia_model::Track) -> Element<'a, MixMsg> {
    let track = t.id;
    let mut col = column![
        text("Playing techniques").size(13),
        text("Technique texts (pizz., con sord.…) and articulations switch the sound; \"ord.\" is the normal one.").size(11).style(crate::theme::dim),
    ]
    .spacing(4);
    let names = technique_names();
    for (i, line) in t.techniques.iter().enumerate() {
        let (kind, value, values, second) = switch_labels(line.action);
        let mut r = row![
            pick_list(names.clone(), Some(line.technique.clone()), move |v| MixMsg::TechEdit(track, i, TechField::Technique, v)).text_size(11).padding([2, 4]).width(90),
            pick_list(SWITCH_KINDS.map(String::from).to_vec(), Some(kind.to_string()), move |v| MixMsg::TechEdit(track, i, TechField::Kind, v)).text_size(11).padding([2, 4]).width(84),
            pick_list(values, Some(value), move |v| MixMsg::TechEdit(track, i, TechField::Value, v)).text_size(11).padding([2, 4]).width(Length::Fill),
        ]
        .spacing(3)
        .align_y(Alignment::Center);
        if let Some((v2, choices)) = second {
            r = r.push(pick_list(choices, Some(v2), move |v| MixMsg::TechEdit(track, i, TechField::Value2, v)).text_size(11).padding([2, 4]).width(48));
        }
        r = r.push(button(text("×").size(11)).padding([2, 5]).style(crate::theme::flat(false)).on_press(MixMsg::TechRemove(track, i)));
        col = col.push(r);
    }
    col.push(button(text("+ Technique").size(12)).padding([3, 8]).style(crate::theme::tool(false)).on_press(MixMsg::TechAdd(track))).into()
}

/// What a track's lane can automate: (label, target, min, max); "Off" first.
pub fn auto_options(p: &Project, play: &Playback, track: Id) -> Vec<(String, Option<corinzia_model::AutoTarget>, f64, f64)> {
    use corinzia_model::AutoTarget;
    let mut v = vec![("Off".to_string(), None, 0.0, 1.0), ("Gain".into(), Some(AutoTarget::Gain(track)), MIN_DB, 6.0)];
    if track == MASTER {
        return v;
    }
    v.push(("Pan".into(), Some(AutoTarget::Pan(track)), -1.0, 1.0));
    let Some(t) = p.track(track) else { return v };
    for s in &t.sends {
        if let Some(b) = p.bus(s.bus) {
            v.push((format!("Send → {}", b.name), Some(AutoTarget::Send { track, bus: s.bus }), MIN_DB, 6.0));
        }
    }
    if !t.audio {
        v.push(("Pitch bend".into(), Some(AutoTarget::PitchBend(track)), -1.0, 1.0));
        for cc in 0..128u8 {
            v.push((format!("CC{cc}{}", cc_name(cc).map(|n| format!(" ({n})")).unwrap_or_default()), Some(AutoTarget::Cc { track, cc }), 0.0, 127.0));
        }
    }
    let mut plugins: Vec<(Id, std::sync::Arc<corinzia_audio::host::Plugin>)> = Vec::new();
    if let (Some(n), Some(pl)) = (t.instrument_node, play.pool.plugin_of_track(track)) {
        plugins.push((n, pl.clone()));
    }
    plugins.extend(t.inserts.iter().filter_map(|&n| Some((n, play.pool.effect(n)?.clone()))));
    for (node, pl) in plugins {
        for info in pl.params().into_iter().filter(|i| i.automatable) {
            v.push((format!("{}: {}", pl.info.name, info.name), Some(AutoTarget::Param { node, param: info.id }), info.min, info.max));
        }
    }
    v
}

/// The common names of MIDI controllers.
pub fn cc_name(cc: u8) -> Option<&'static str> {
    Some(match cc {
        1 => "modulation",
        2 => "breath",
        4 => "foot",
        5 => "portamento time",
        7 => "volume",
        8 => "balance",
        10 => "pan",
        11 => "expression",
        21 => "vibrato",
        64 => "sustain",
        65 => "portamento",
        66 => "sostenuto",
        67 => "soft pedal",
        68 => "legato",
        71 => "resonance",
        72 => "release",
        73 => "attack",
        74 => "brightness",
        _ => return None,
    })
}

pub const DYNAMICS_CC: [&str; 3] = ["Velocity only", "CC1 (modulation)", "CC11 (expression)"];

/// Whose plugin a preset is for: a track's instrument, or an effect.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Target {
    Track(Id),
    Effect(Id),
}

/// The selected plugin's presets (its id and their names), and the name typed.
pub struct Presets<'a> {
    pub names: &'a [String],
    pub name: &'a str,
}

fn presets_block<'a>(target: Target, ps: &Presets<'a>) -> Element<'a, MixMsg> {
    let mut col = column![text("Presets").size(13)].spacing(4);
    for n in ps.names {
        col = col.push(
            row![
                button(text(n.clone()).size(12)).width(Length::Fill).padding([3, 8]).style(crate::theme::tool(false)).on_press(MixMsg::LoadPreset(target, n.clone())),
                crate::panels::tip(button(text("×").size(12)).padding([3, 6]).style(crate::theme::flat(false)).on_press(MixMsg::DeletePreset(target, n.clone())), "Delete the preset"),
            ]
            .spacing(2),
        );
    }
    col.push(
        row![
            iced::widget::text_input("Preset name", ps.name).on_input(MixMsg::PresetName).on_submit(MixMsg::SavePreset(target)).padding(4).size(12),
            button(text("Save").size(12)).padding([4, 8]).style(crate::theme::tool(false)).on_press(MixMsg::SavePreset(target)),
        ]
        .spacing(4),
    )
    .into()
}

fn db_label(db: f64) -> String {
    if db <= MIN_DB {
        "−∞ dB".to_string()
    } else {
        format!("{db:+.1} dB")
    }
}

fn pan_label(pan: f64) -> String {
    match pan {
        x if x.abs() < 0.005 => "C".to_string(),
        x if x < 0.0 => format!("L{:.0}", -x * 100.0),
        x => format!("R{:.0}", x * 100.0),
    }
}

/// A strip's rack: its instrument (or sound) first, when it has one, then
/// each insert (click: its settings on the right; the dot bypasses it),
/// then an empty slot to add one.
fn rack<'a>(p: &'a Project, owner: Id, head: Option<Element<'a, MixMsg>>, list: &'a [Id], fx: Option<Id>) -> Element<'a, MixMsg> {
    let mut col = column![].spacing(2);
    if let Some(h) = head {
        col = col.push(h);
    }
    for &n in list {
        let Some(node) = p.node(n) else { continue };
        col = col.push(
            row![
                button(text(&node.name).size(10).wrapping(text::Wrapping::None)).width(Length::Fill).padding([2, 4]).style(crate::theme::slot(fx == Some(n), node.bypassed)).on_press(MixMsg::SelectEffect(n)),
                crate::panels::tip(button(text(if node.bypassed { "○" } else { "●" }).size(9)).padding([2, 3]).style(crate::theme::mini(!node.bypassed, crate::theme::palette().success)).on_press(MixMsg::Bypass(n)), "On, or bypassed"),
            ]
            .spacing(2),
        );
    }
    col = col.push(crate::panels::tip(button(text("+").size(10)).width(Length::Fill).padding([1, 4]).style(crate::theme::slot(false, true)).on_press(MixMsg::Select(owner)), "Add an effect: choose it on the right"));
    container(scrollable(col).height(RACK)).into()
}

/// The rack's height: about five slots, then it scrolls.
const RACK: f32 = 104.0;
/// The height of a track strip's sends: room for about two (more scroll).
const SENDS_H: f32 = 76.0;

/// A strip's width.
const STRIP_W: f32 = 92.0;

/// What a strip needs besides its fader (name, instrument, effects,
/// output, level and pan, padding): the fader gets the panel's height less
/// this, so a whole strip fits.
const STRIP_CONTROLS: f32 = 262.0;

/// A track's dynamics controller and the automation lane it shows (in the
/// side panel, the strip selected).
fn track_controls<'a>(p: &'a Project, play: &'a Playback, t: &'a corinzia_model::Track, shown: Option<corinzia_model::AutoTarget>) -> Element<'a, MixMsg> {
    let track = t.id;
    let options = auto_options(p, play, t.id);
    let shown = options.iter().find(|o| o.1.is_some() && o.1 == shown).map(|o| o.0.clone());
    let autos: Vec<String> = options.into_iter().map(|o| o.0).collect();
    let dynamics = match t.dynamics_cc {
        Some(1) => DYNAMICS_CC[1],
        Some(11) => DYNAMICS_CC[2],
        _ => DYNAMICS_CC[0],
    };
    column![
        row![
            text("Automation lane").size(12).style(crate::theme::dim).width(110),
            crate::panels::tip(pick_list(autos, shown, move |l| MixMsg::AutoShow(track, l)).placeholder("Show…").text_size(12).padding([3, 6]).width(Length::Fill), "Show a curve on the track's lane in the arrange view: gain, pan or a plugin parameter"),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        row![
            text("Dynamics").size(12).style(crate::theme::dim).width(110),
            crate::panels::tip(pick_list(DYNAMICS_CC.map(String::from).to_vec(), Some(dynamics.to_string()), move |l| MixMsg::DynamicsCc(track, l)).text_size(12).padding([3, 6]).width(Length::Fill), "Send the dynamics and hairpins as a controller too (sample libraries)"),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ]
    .spacing(6)
    .into()
}

thread_local! {
    /// The faders' height for the strips being built (from the panel's).
    static FADER: std::cell::Cell<f32> = const { std::cell::Cell::new(160.0) };
}

fn fader_height() -> f32 {
    FADER.with(|f| f.get())
}

/// A strip's lower half: pan knob, fader and meter, level, mute and
/// solo (where the strip has them).
fn fader_block<'a>(play: &Playback, id: Id, db: f64, pan: Option<f64>, mute: Option<bool>, solo: Option<bool>) -> Element<'a, MixMsg> {
    let mut col = column![].spacing(4).align_x(Alignment::Center).width(Length::Fill);
    col = col.push(match pan {
        Some(pan) => Element::from(
            row![
                crate::panels::tip(canvas(PanKnob { track: id, pan }).width(26).height(26), "Pan: drag up or down (Shift: fine), double-click to centre"),
                text(pan_label(pan)).size(10).style(crate::theme::dim).width(30),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        ),
        None => Space::new().height(26).into(),
    });
    col = col.push(
        row![
            crate::panels::tip(canvas(Fader { track: id, db }).width(48).height(fader_height()), "Drag (Shift: fine), click to jump, double-click: 0 dB"),
            crate::panels::tip(canvas(Meter { id, level: play.level(id), clipped: play.clipped(id) }).width(13).height(fader_height()), "Peak level (the light on top: it went over 0 dB; click to put it out)"),
        ]
        .spacing(3),
    );
    col = col.push(container(text(db_label(db)).size(10).font(iced::Font::MONOSPACE)).padding([1, 4]).style(crate::theme::mixer_well));
    let mini = |label: &'a str, on: bool, lit: iced::Color, m: MixMsg, tip: &'a str| crate::panels::tip(button(text(label).size(10).width(Length::Fill).align_x(Alignment::Center)).width(26).padding([1, 0]).style(crate::theme::mini(on, lit)).on_press(m), tip);
    let mut toggles = row![].spacing(3);
    if let Some(m) = mute {
        toggles = toggles.push(mini("M", m, crate::theme::MUTE, MixMsg::Mute(id), "Mute"));
    }
    if let Some(s) = solo {
        toggles = toggles.push(mini("S", s, crate::theme::SOLO, MixMsg::Solo(id), "Solo"));
    }
    col.push(toggles).into()
}

/// A strip's foot: its number and name on its colour (click: select it).
fn nameplate<'a>(number: Option<usize>, name: &'a str, color: iced::Color, selected: bool, id: Id) -> Element<'a, MixMsg> {
    let label = match number {
        Some(n) => format!("{n}  {name}"),
        None => name.to_string(),
    };
    button(text(label).size(11).wrapping(text::Wrapping::None).align_x(Alignment::Center).width(Length::Fill)).width(Length::Fill).padding([3, 4]).style(crate::theme::nameplate(color, selected)).on_press(MixMsg::Select(id)).into()
}

/// A strip's output, small: "→ Master".
fn output_pick<'a>(names: Vec<String>, current: String, on: impl Fn(String) -> MixMsg + 'a) -> Element<'a, MixMsg> {
    crate::panels::tip(pick_list(names, Some(current), on).text_size(10).padding([1, 4]).width(Length::Fill), "Where the strip goes: the master or a bus")
}

/// A strip's frame: flat, the strip's width, its parts top to bottom.
fn frame<'a>(body: iced::widget::Column<'a, MixMsg>, selected: bool) -> Element<'a, MixMsg> {
    container(body.spacing(5).width(STRIP_W - 8.0)).padding(4).style(crate::theme::strip_flat(selected)).into()
}

/// Whether bus `b` is one of the room's microphones (what reaches it is
/// the room, not a track's output or send).
fn is_mic(p: &Project, b: Id) -> bool {
    p.room.as_ref().is_some_and(|r| r.mics.contains(&b) || r.extra.iter().any(|m| m.bus == b))
}

fn strip<'a>(p: &'a Project, play: &'a Playback, t: &'a corinzia_model::Track, selected: bool, fx: Option<Id>, shown: Option<corinzia_model::AutoTarget>) -> Element<'a, MixMsg> {
    let _ = shown; // (its automation lane and dynamics controller: in the side panel)
    let plugin = play.plugin_name(t.id);
    let mut outputs: Vec<String> = vec!["Master".into()];
    outputs.extend(p.buses.iter().filter(|b| !is_mic(p, b.id)).map(|b| b.name.clone()));
    let out = t.output_bus.and_then(|b| p.bus(b)).map(|b| b.name.clone()).unwrap_or_else(|| "Master".into());
    let track = t.id;
    let guest = guest_of(p, t).map(|h| format!("→ {} ch {}", h.name, t.midi_channel + 1));
    let instrument = crate::panels::tip(
        button(text(guest.unwrap_or(plugin)).size(10).wrapping(text::Wrapping::None)).width(Length::Fill).padding([2, 4]).style(crate::theme::slot(play.pool.editor_is_open(t.id), false)).on_press(MixMsg::Editor(t.id)),
        "The instrument: click to show its editor (again to close it)",
    );
    let number = p.tracks.iter().position(|x| x.id == t.id).map(|i| i + 1);
    let mut body = column![rack(p, t.id, Some(instrument), &t.inserts, fx), output_pick(outputs, out, move |o| MixMsg::Output(track, o))];
    if p.buses.iter().any(|b| !is_mic(p, b.id)) {
        body = body.push(sends_block(p, t, selected));
    }
    body = body.push(fader_block(play, t.id, t.gain_db, Some(t.pan), Some(t.mute), Some(t.solo))).push(nameplate(number, &t.name, track_color(p, t.id), selected, t.id));
    frame(body, selected)
}

/// An audio track's strip: its sound slot ("Add sound…"), effects,
/// output, sends and fader.
fn audio_strip<'a>(p: &'a Project, play: &'a Playback, t: &'a corinzia_model::Track, selected: bool, fx: Option<Id>) -> Element<'a, MixMsg> {
    let mut outputs: Vec<String> = vec!["Master".into()];
    outputs.extend(p.buses.iter().filter(|b| !is_mic(p, b.id)).map(|b| b.name.clone()));
    let out = t.output_bus.and_then(|b| p.bus(b)).map(|b| b.name.clone()).unwrap_or_else(|| "Master".into());
    let track = t.id;
    let clips = match t.clips.len() {
        0 => "Add sound…".to_string(),
        1 => "Audio · 1 clip".to_string(),
        n => format!("Audio · {n} clips"),
    };
    let head = crate::panels::tip(button(text(clips).size(10).wrapping(text::Wrapping::None)).width(Length::Fill).padding([2, 4]).style(crate::theme::slot(false, false)).on_press(MixMsg::AddAudio(t.id)), "Add a sound file at the caret");
    let number = p.tracks.iter().position(|x| x.id == t.id).map(|i| i + 1);
    let mut body = column![rack(p, t.id, Some(head), &t.inserts, fx), output_pick(outputs, out, move |o| MixMsg::Output(track, o))];
    if p.buses.iter().any(|b| !is_mic(p, b.id)) {
        body = body.push(sends_block(p, t, selected));
    }
    body = body.push(fader_block(play, t.id, t.gain_db, Some(t.pan), Some(t.mute), Some(t.solo))).push(nameplate(number, &t.name, track_color(p, t.id), selected, t.id));
    frame(body, selected)
}

/// How "Follow" reads a clip: the score's beat it is in (none: the
/// meter's), and whether the tempo changes on every beat or each bar.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FollowOptions {
    pub unit: Option<f64>,
    pub bars: bool,
}

/// The beats "Follow" can count in: (label, quarters; none: the meter's).
pub const FOLLOW_UNITS: [(&str, Option<f64>); 5] = [("Beat: as the meter", None), ("Beat: ♪", Some(0.5)), ("Beat: ♩", Some(1.0)), ("Beat: ♩.", Some(1.5)), ("Beat: 𝅗𝅥", Some(2.0))];

/// The selected clip's settings: name, gain, mute, and its cue in the score.
fn clip_panel<'a>(p: &'a Project, c: &'a corinzia_model::AudioClip, follow: FollowOptions, followed: bool) -> Element<'a, MixMsg> {
    let mut staves: Vec<String> = vec!["None".into()];
    staves.extend(p.players.iter().map(|pl| pl.name.clone()));
    let cue = c.cue.and_then(|id| p.players.iter().find(|pl| pl.id == id)).map(|pl| pl.name.clone()).unwrap_or_else(|| "None".into());
    let mut col = column![
        text("Clip").size(16),
        iced::widget::text_input("Name", &c.name).on_input(MixMsg::ClipName).on_submit(MixMsg::Released).padding(5).size(13),
        text(&c.file).size(11).style(crate::theme::dim),
        text(format!("At {:.2} s after the movement's start", c.at)).size(11).style(crate::theme::dim),
        row![text("Gain").size(12).width(40), slider(MIN_DB..=12.0, c.gain_db, |v| MixMsg::ClipGain((v * 2.0).round() / 2.0)).step(0.5).on_release(MixMsg::Released), text(db_label(c.gain_db)).size(11).width(52)].spacing(6).align_y(Alignment::Center),
        row![
            button(text(if c.mute { "Muted" } else { "Mute" }).size(12)).padding([4, 10]).style(crate::theme::tool(c.mute)).on_press(MixMsg::ClipMute),
            crate::panels::tip(button(text("Split").size(12)).padding([4, 10]).style(crate::theme::tool(false)).on_press(MixMsg::ClipSplit), "Split the clip at the playhead, or at the caret when stopped (S; Alt+click on a clip splits it there)"),
            crate::panels::spacer(),
            button(text("Remove").size(12)).padding([4, 10]).style(crate::theme::tool(false)).on_press(MixMsg::ClipRemove),
        ]
        .spacing(6),
        text("Cue in the score").size(12).style(crate::theme::dim),
        crate::panels::tip(pick_list(staves, Some(cue), MixMsg::ClipCue).text_size(12).padding([3, 6]).width(Length::Fill), "Show the clip's name where it starts, on this player's staff"),
    ]
    .spacing(6);
    if c.cue.is_some() {
        col = col.push(button(text(if c.cue_line { "Line to its end: on" } else { "Line to its end: off" }).size(12)).padding([4, 10]).style(crate::theme::tool(c.cue_line)).on_press(MixMsg::ClipCueLine));
    }
    // Fades' curves; silence stripped.
    let shapes: Vec<String> = corinzia_model::FadeShape::ALL.iter().map(|s| s.name().to_string()).collect();
    col = col.push(
        row![
            text("Fades").size(12).style(crate::theme::dim).width(40),
            crate::panels::tip(pick_list(shapes.clone(), Some(c.fade_in_shape.name().to_string()), MixMsg::FadeInShape).text_size(11).padding([2, 4]).width(Length::Fill), "The fade in's curve (drag a clip's top left corner to fade it in)"),
            crate::panels::tip(pick_list(shapes, Some(c.fade_out_shape.name().to_string()), MixMsg::FadeOutShape).text_size(11).padding([2, 4]).width(Length::Fill), "The fade out's curve (its top right corner)"),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    );
    col = col.push(crate::panels::tip(button(text("Strip silence").size(12)).padding([4, 10]).style(crate::theme::tool(false)).on_press(MixMsg::StripSilence), "Cut the clip where it is silent (under −50 dB for a quarter of a second or more): the quiet parts go, the rest stay where they are"));
    // Stretch markers.
    let modes: Vec<String> = corinzia_model::WarpMode::ALL.iter().map(|m| m.name().to_string()).collect();
    let n = c.warp.len();
    col = col.push(crate::panels::tip(
        text(if n == 0 { "Stretch: none (double-click the clip for a marker)".to_string() } else { format!("Stretch: {n} marker{}", if n == 1 { "" } else { "s" }) }).size(12).style(crate::theme::dim),
        "Double-click a clip to pin its sound there with a stretch marker, then drag the marker's handle (at the clip's foot) to where it should play: it lands on the grid (Shift: anywhere), and the sound either side stretches to follow. Alt+click a marker to remove it.",
    ));
    let mut stretch_row = row![
        crate::panels::tip(button(text("Stretch to the beat").size(12)).padding([4, 10]).style(crate::theme::tool(false)).on_press(MixMsg::StretchToBeats), "Find the clip's beats and stretch each onto the score's nearest beat, so the recording plays in the score's tempo (the beat is the meter's, or the one chosen under \"Tempo from the recording\")"),
    ]
    .spacing(6);
    if n > 0 {
        stretch_row = stretch_row.push(crate::panels::tip(button(text("Clear").size(12)).padding([4, 10]).style(crate::theme::tool(false)).on_press(MixMsg::ClearStretch), "Remove the stretch markers: the clip plays as recorded"));
    }
    col = col.push(stretch_row);
    col = col.push(crate::panels::tip(pick_list(modes, Some(c.warp_mode.name().to_string()), MixMsg::WarpMode).text_size(12).padding([3, 6]).width(Length::Fill), "Keep pitch: stretched sound keeps its pitch. Varispeed: like tape, slower is lower."));
    // The score's tempo from the recording.
    let units: Vec<String> = FOLLOW_UNITS.iter().map(|u| u.0.to_string()).collect();
    let unit = FOLLOW_UNITS.iter().find(|u| u.1 == follow.unit).map(|u| u.0.to_string());
    col = col.push(text("Tempo from the recording").size(12).style(crate::theme::dim));
    col = col.push(
        row![
            pick_list(units, unit, MixMsg::FollowUnit).text_size(12).padding([3, 6]).width(Length::Fill),
            crate::panels::tip(button(text(if follow.bars { "Each bar" } else { "Every beat" }).size(12)).padding([4, 8]).style(crate::theme::tool(false)).on_press(MixMsg::FollowBars(!follow.bars)), "Every beat: each beat lands where it was played. Each bar: the downbeats do, the beats between them evenly."),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );
    let mut follow_row = row![crate::panels::tip(button(text("Follow this clip").size(12)).padding([4, 10]).style(crate::theme::tool(false)).on_press(MixMsg::FollowClip), "Find the clip's beats and set the movement's tempo so that the score's beats fall on them (set the score's tempo roughly first: it says how fast the beat is)")].spacing(6);
    if followed {
        follow_row = follow_row.push(crate::panels::tip(button(text("Forget").size(12)).padding([4, 10]).style(crate::theme::tool(false)).on_press(MixMsg::ForgetFollowed), "Remove the tempo taken from a recording: back to the tempo marks"));
    }
    col.push(follow_row).into()
}

/// A track's sends. On the selected strip: a button per bus (on: it sends
/// there), and for each send its level and whether it is taken before the
/// fader. On the others only the sends the track has, so a mixer with many
/// buses stays uncluttered; select a strip to add one.
fn sends_block<'a>(p: &'a Project, t: &'a corinzia_model::Track, selected: bool) -> Element<'a, MixMsg> {
    let track = t.id;
    let head = if selected || !t.sends.is_empty() { "Sends" } else { "No sends" };
    let mut sends = column![crate::panels::tip(text(head).size(10).style(crate::theme::faint), "Select the strip to add or remove sends")].spacing(2);
    for b in p.buses.iter().filter(|b| !is_mic(p, b.id)) {
        let at = t.sends.iter().position(|s| s.bus == b.id);
        if at.is_none() && !selected {
            continue;
        }
        let bus = crate::panels::tip(button(text(format!("→ {}", b.name)).size(11).wrapping(text::Wrapping::None)).width(Length::Fill).padding([2, 5]).style(crate::theme::tool(at.is_some())).on_press(MixMsg::ToggleSend(t.id, b.id)), "A send to this bus (click again to remove it)");
        let Some(i) = at else {
            sends = sends.push(bus);
            continue;
        };
        let s = &t.sends[i];
        let pre = crate::panels::tip(button(text("Pre").size(9)).padding([2, 3]).style(crate::theme::tool(s.pre)).on_press(MixMsg::SendPre(track, i)), "Pre-fader (lit): the send ignores the track's fader and pan (a monitor mix); otherwise post-fader");
        sends = sends.push(row![bus, pre].spacing(2).align_y(Alignment::Center));
        sends = sends.push(row![
            slider(MIN_DB..=6.0, s.gain_db, move |v| MixMsg::SendLevel(track, i, (v * 2.0).round() / 2.0)).step(0.5).on_release(MixMsg::Released),
            text(db_label(s.gain_db)).size(9).width(38).wrapping(text::Wrapping::None),
        ].spacing(3).align_y(Alignment::Center));
    }
    // A fixed height (scrolling past two sends), so every track strip is
    // as tall as the next and none loses its fader or name plate.
    container(scrollable(sends).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(3).scroller_width(3).spacing(2))).height(SENDS_H)).into()
}

/// The track whose instrument instance `t` plays through, if any.
fn guest_of<'a>(p: &'a Project, t: &corinzia_model::Track) -> Option<&'a corinzia_model::Track> {
    let node = t.instrument_node?;
    p.tracks.iter().find(|x| x.instrument_node == Some(node)).filter(|h| h.id != t.id)
}

/// The colour a track is drawn in: its own, else by its place.
pub fn track_color(p: &Project, track: Id) -> iced::Color {
    let i = p.tracks.iter().position(|t| t.id == track).unwrap_or(0);
    match p.track(track).and_then(|t| t.color) {
        Some(c) => color_of(c),
        None => color_of(TRACK_COLORS[i % 6]),
    }
}

/// Colours a track can take (0xRRGGBB).
pub const TRACK_COLORS: [u32; 8] = [0x4078d9, 0xd9733a, 0x4da666, 0xa659bf, 0xcc4d66, 0x33a6b3, 0xc9a227, 0x7a7f8a];

pub fn color_of(rgb: u32) -> iced::Color {
    iced::Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// A track's colour swatches and folder, in the panel beside the strips.
fn track_look<'a>(t: &'a corinzia_model::Track) -> Element<'a, MixMsg> {
    let track = t.id;
    let swatch = |c: Option<u32>| {
        let on = t.color == c;
        let fill = c.map(color_of);
        button(text(if c.is_none() { "Auto" } else { "" }).size(10))
            .width(if c.is_none() { Length::Shrink } else { Length::Fixed(20.0) })
            .height(20)
            .padding([2, 4])
            .style(move |th: &iced::Theme, st| {
                let mut s = crate::theme::tool(on)(th, st);
                if let Some(f) = fill {
                    s.background = Some(f.into());
                }
                if on {
                    s.border = iced::Border { color: crate::theme::palette().accent, width: 2.0, radius: 3.0.into() };
                }
                s
            })
            .on_press(MixMsg::Color(track, c))
    };
    let mut swatches = row![swatch(None)].spacing(4).align_y(Alignment::Center);
    for c in TRACK_COLORS {
        swatches = swatches.push(swatch(Some(c)));
    }
    column![
        text("Colour").size(12).style(crate::theme::dim),
        swatches,
        text("Folder").size(12).style(crate::theme::dim),
        crate::panels::tip(iced::widget::text_input("None", &t.folder).on_input(move |f| MixMsg::Folder(track, f)).on_submit(MixMsg::Released).padding(5).size(13), "Tracks in one folder are shown together; the arrange view can fold them away"),
    ]
    .spacing(4)
    .into()
}

/// A bus's or the master's "Automation lane" picker.
fn auto_picker<'a>(p: &'a Project, play: &'a Playback, id: Id, shown: Option<corinzia_model::AutoTarget>) -> Element<'a, MixMsg> {
    let options = auto_options(p, play, id);
    let current = options.iter().find(|o| o.1.is_some() && o.1 == shown).map(|o| o.0.clone());
    column![
        text("Automation lane").size(10).style(crate::theme::faint),
        crate::panels::tip(pick_list(options.into_iter().map(|o| o.0).collect::<Vec<_>>(), current, move |l| MixMsg::AutoShow(id, l)).placeholder("Show…").text_size(11).padding([2, 5]).width(Length::Fill), "Show a curve on its lane in the arrange view (under Buses)"),
    ]
    .spacing(2)
    .into()
}

fn bus_strip<'a>(p: &'a Project, play: &'a Playback, b: &'a corinzia_model::Bus, selected: bool, fx: Option<Id>, shown: Option<corinzia_model::AutoTarget>) -> Element<'a, MixMsg> {
    let _ = shown; // (its automation lane: in the side panel)
    let bus = b.id;
    let outputs: Vec<String> = std::iter::once("Master".to_string()).chain(p.buses.iter().filter(|x| x.id != b.id).map(|x| x.name.clone())).collect();
    let out = b.output.and_then(|o| p.bus(o)).map(|x| x.name.clone()).unwrap_or_else(|| "Master".into());
    let body = column![
        rack(p, b.id, None, &b.inserts, fx),
        output_pick(outputs, out, move |o| MixMsg::BusOutput(bus, o)),
        fader_block(play, b.id, b.gain_db, Some(b.pan), Some(b.mute), Some(b.solo)),
        nameplate(None, &b.name, iced::Color::from_rgb(0.45, 0.47, 0.52), selected, b.id),
    ];
    frame(body, selected)
}

fn master_strip<'a>(p: &'a Project, play: &'a Playback, selected: bool, fx: Option<Id>, shown: Option<corinzia_model::AutoTarget>) -> Element<'a, MixMsg> {
    let _ = shown;
    let body = column![
        rack(p, MASTER, None, &p.master.inserts, fx),
        Space::new().height(22),
        fader_block(play, MASTER, p.master.gain_db, None, None, None),
        nameplate(None, "MASTER", iced::Color::from_rgb(0.40, 0.42, 0.46), selected, MASTER),
    ];
    frame(body, selected)
}

/// The selected effect: its editor, place in the chain, and parameters.
fn effect_panel<'a>(p: &'a Project, play: &'a Playback, node: Id, ps: &Presets<'a>) -> Element<'a, MixMsg> {
    let owner = if p.master.inserts.contains(&node) { Some(MASTER) } else { p.tracks.iter().find(|t| t.inserts.contains(&node)).map(|t| t.id).or_else(|| p.buses.iter().find(|b| b.inserts.contains(&node)).map(|b| b.id)) };
    let name = p.node(node).map(|n| n.name.clone()).unwrap_or_default();
    let mut col = column![text(name).size(16)].spacing(6);
    let Some(owner) = owner else { return col.into() };
    let small = |label: &'a str, hint: &'a str, m: MixMsg| crate::panels::tip(button(text(label).size(12)).padding([4, 8]).style(crate::theme::tool(false)).on_press(m), hint);
    let plugin = play.pool.effect(node);
    let mut tools = row![small("←", "Earlier in the chain", MixMsg::MoveEffect(owner, node, -1)), small("→", "Later in the chain", MixMsg::MoveEffect(owner, node, 1)), small("⏻", "Bypass", MixMsg::Bypass(node)), small("Remove", "Take the effect out", MixMsg::RemoveEffect(owner, node))].spacing(4);
    if plugin.is_some_and(|x| x.has_editor()) {
        let open = plugin.is_some_and(|x| x.editor_is_open());
        tools = tools.push(button(text(if open { "Close editor" } else { "Editor" }).size(12)).padding([4, 8]).style(crate::theme::tool(open)).on_press(MixMsg::EffectEditor(node)));
    }
    col = col.push(tools);
    if p.node(node).is_some_and(|n| n.bypassed) {
        col = col.push(text("Bypassed").size(12).style(crate::theme::dim));
    }
    match plugin {
        None => col = col.push(text("Not loaded (bypassed, or it failed to load).").size(12).style(crate::theme::dim)),
        Some(pl) => {
            let params = pl.params();
            if params.is_empty() && !pl.has_editor() {
                col = col.push(text("No parameters to show.").size(12).style(crate::theme::dim));
            }
            for info in params {
                let v = pl.param_value(info.id).unwrap_or(info.default);
                let id = info.id;
                let step = if info.stepped { 1.0 } else { ((info.max - info.min) / 200.0).max(1e-6) };
                col = col.push(
                    column![
                        row![text(info.name.clone()).size(12).width(Length::Fill), text(pl.param_text(id, v)).size(12).style(crate::theme::dim)],
                        slider(info.min..=info.max, v, move |x| MixMsg::Param(node, id, x)).step(step),
                    ]
                    .spacing(2),
                );
            }
            col = col.push(presets_block(Target::Effect(node), ps));
        }
    }
    col.into()
}

#[allow(clippy::too_many_arguments)]
pub fn view<'a>(p: &'a Project, play: &'a Playback, selected: Option<Id>, fx: Option<Id>, ps: Presets<'a>, shown: &std::collections::HashMap<Id, corinzia_model::AutoTarget>, clip: Option<(Id, Id)>, layout: crate::prefs::Layout, follow: FollowOptions, movement: Option<&corinzia_model::Movement>) -> Element<'a, MixMsg> {
    let shown_lane = shown;
    // The faders take what the panel's height leaves after the strips'
    // controls, and the sends' fixed box where there are buses to send to.
    let sends = if p.buses.iter().any(|b| !is_mic(p, b.id)) { SENDS_H + 5.0 } else { 0.0 };
    let fader = (layout.mixer_height - STRIP_CONTROLS - sends).clamp(60.0, 900.0);
    FADER.with(|f| f.set(fader));
    // The master first, then the tracks and buses; the
    // space after them adds a track on a double-click.
    let mut strips = row![master_strip(p, play, selected == Some(MASTER), fx, shown.get(&MASTER).copied()), Space::new().width(6)].spacing(1).padding(6);
    for t in &p.tracks {
        strips = strips.push(if t.audio { audio_strip(p, play, t, selected == Some(t.id), fx) } else { strip(p, play, t, selected == Some(t.id), fx, shown.get(&t.id).copied()) });
    }
    for b in &p.buses {
        strips = strips.push(bus_strip(p, play, b, selected == Some(b.id), fx, shown.get(&b.id).copied()));
    }
    let empty = column![
        text("Double-click to add an audio track").size(11).style(crate::theme::faint),
        row![
            crate::panels::tip(button(text("+ Audio track").size(11)).padding([3, 8]).style(crate::theme::flat(false)).on_press(MixMsg::AddAudioTrack), "A track for sound files (tape, electronics, a click), placed in time in the arrange view (Ctrl+T)"),
            crate::panels::tip(button(text("+ Bus").size(11)).padding([3, 8]).style(crate::theme::flat(false)).on_press(MixMsg::AddBus), "A bus: send tracks to it for shared effects (a reverb)"),
        ]
        .spacing(4),
    ]
    .spacing(6)
    .padding(12);
    strips = strips.push(iced::widget::mouse_area(container(empty).width(240).height(Length::Fill)).on_double_click(MixMsg::AddAudioTrack));
    let mut browser = column![].spacing(6).padding(12).width(layout.side_width);
    if let Some(c) = clip.and_then(|(t, c)| p.track(t)?.clips.iter().find(|x| x.id == c)) {
        let followed = movement.is_some_and(|m| m.tempo.iter().any(|t| t.hidden));
        browser = browser.push(clip_panel(p, c, follow, followed)).push(Space::new().height(12));
    }
    if let Some(node) = fx.filter(|n| p.node(*n).is_some()) {
        browser = browser.push(effect_panel(p, play, node, &ps)).push(Space::new().height(12));
    }
    let effect_list = |mut b: iced::widget::Column<'a, MixMsg>, owner: Id| {
        b = b.push(text(format!("Add an effect to {}", if owner == MASTER { "the master".to_string() } else { p.track(owner).map(|t| t.name.clone()).or_else(|| p.bus(owner).map(|x| x.name.clone())).unwrap_or_default() })).size(13));
        for (i, info) in play.plugins.iter().enumerate().filter(|(_, i)| !i.is_instrument()) {
            let label = if info.bundle.as_os_str() == corinzia_audio::host::BUILTIN { info.name.clone() } else { format!("{} — {} ({})", info.name, info.vendor, info.format.label()) };
            b = b.push(button(text(label).size(13)).width(Length::Fill).padding([5, 8]).style(crate::theme::tool(false)).on_press(MixMsg::AddEffect(owner, i)));
        }
        if play.plugins.is_empty() {
            b = b.push(text("Rescan to list plugins.").size(11).style(crate::theme::dim));
        }
        b
    };
    match selected {
        None => browser = browser.push(text("Instruments and effects").size(16)).push(text("Select a strip to choose its instrument or add effects.").size(13).style(crate::theme::dim)),
        Some(owner) if p.track(owner).is_none() => browser = effect_list(browser.push(auto_picker(p, play, owner, shown_lane.get(&owner).copied())).push(Space::new().height(8)), owner),
        Some(id) if p.track(id).is_some_and(|t| t.audio) => {
            let t = p.track(id).unwrap();
            browser = browser
                .push(text(format!("{}: audio", t.name)).size(16))
                .push(button(text("Add a sound file…").size(13)).padding([5, 10]).style(crate::theme::tool(false)).on_press(MixMsg::AddAudio(id)))
                .push(text("It goes at the caret. Drag clips along the arrange view to move them (Shift: off the beat), their edges to trim, their top corners to fade; Ctrl+drag copies; Delete removes.").size(11).style(crate::theme::dim))
                .push(track_look(t));
            browser = effect_list(browser.push(Space::new().height(8)), id);
        }
        Some(id) => {
            let t = p.track(id).unwrap();
            browser = browser.push(track_look(t)).push(Space::new().height(8));
            browser = browser.push(text("Instruments").size(16));
            let current = play.plugin_name(t.id);
            let open = play.pool.editor_is_open(t.id);
            let editor = play.pool.plugin_of_track(t.id).is_some_and(|p| p.has_editor());
            let mut show = button(text(if open { "Close editor" } else { "Show editor" }).size(13)).padding([5, 10]).style(crate::theme::tool(open));
            if editor {
                show = show.on_press(MixMsg::Editor(t.id));
            }
            browser = browser.push(row![text(format!("{}: {current}", t.name)).size(13).width(Length::Fill), show].spacing(8).align_y(Alignment::Center));
            if !editor && play.pool.plugin_of_track(t.id).is_some() {
                browser = browser.push(text(format!("{current} has no editor of its own.")).size(11).style(crate::theme::dim));
            }
            let mut programs: Vec<String> = vec!["None".into()];
            programs.extend((0..128u8).map(crate::presets::program_label));
            let track = t.id;
            browser = browser.push(
                row![
                    text("MIDI program").size(12).style(crate::theme::dim),
                    pick_list(programs, Some(t.program.map(crate::presets::program_label).unwrap_or_else(|| "None".into())), move |l| MixMsg::Program(track, l)).text_size(12).padding([3, 6]).width(Length::Fill),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
            browser = browser.push(track_controls(p, play, t, shown_lane.get(&t.id).copied()));
            if fx.is_none() && play.pool.plugin_of_track(t.id).is_some() {
                browser = browser.push(presets_block(Target::Track(t.id), &ps));
            }
            if fx.is_none() {
                browser = browser.push(techniques_block(t));
            }
            // Other tracks' plugin instruments: play through one of them.
            let hosts: Vec<&corinzia_model::Track> = p.tracks.iter().filter(|h| h.id != t.id && !h.audio && h.instrument_node.is_some() && h.instrument_node != t.instrument_node && p.tracks.iter().find(|x| x.instrument_node == h.instrument_node).map(|x| x.id) == Some(h.id)).collect();
            if !hosts.is_empty() {
                browser = browser.push(text("Share an instrument").size(13)).push(text("One instance for several tracks (a multi-timbral sampler), each on its own MIDI channel; this track's fader becomes MIDI volume there.").size(11).style(crate::theme::dim));
                for h in hosts {
                    browser = browser.push(button(text(format!("Through {} ({})", h.name, play.plugin_name(h.id))).size(13)).width(Length::Fill).padding([5, 8]).style(crate::theme::tool(false)).on_press(MixMsg::Share(t.id, h.id)));
                }
            }
            browser = browser.push(Space::new().height(4));
            let current_bundle = play.pool.plugin_of_track(t.id).map(|p| (p.info.bundle.clone(), p.info.id.clone()));
            for (i, info) in play.plugins.iter().enumerate().filter(|(_, i)| i.is_instrument()) {
                let label = if info.bundle.as_os_str() == corinzia_audio::host::BUILTIN {
                    format!("{} — {}", info.name, info.vendor)
                } else {
                    format!("{} — {} ({})", info.name, info.vendor, info.format.label())
                };
                let on = current_bundle.as_ref().is_some_and(|(b, id)| *b == info.bundle && *id == info.id);
                browser = browser.push(button(text(label).size(13)).width(Length::Fill).padding([5, 8]).style(crate::theme::tool(on)).on_press(MixMsg::Assign(t.id, i)));
            }
            browser = effect_list(browser.push(Space::new().height(8)), t.id);
        }
    }
    browser = browser.push(Space::new().height(8)).push(button(text("Rescan plugins").size(13)).padding([5, 10]).style(crate::theme::tool(false)).on_press(MixMsg::Rescan));
    for e in &play.scan_errors {
        browser = browser.push(text(e).size(11).style(crate::theme::danger));
    }
    for e in play.pool.errors.iter().chain(&play.clip_errors) {
        browser = browser.push(text(e).size(11).style(crate::theme::danger));
    }
    row![
        // The strips fit the panel's height (their faders take what it
        // leaves), so they scroll sideways; the wheel scrolls along them
        // (never a fader, unless the preference says so).
        container(
            iced::widget::mouse_area(scrollable(strips).id(MIXER_STRIPS).direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::default())).width(Length::Fill).height(Length::Fill)).on_scroll(|d| MixMsg::Wheel(match d {
                iced::mouse::ScrollDelta::Lines { x, y } => (y + x) * 60.0,
                iced::mouse::ScrollDelta::Pixels { x, y } => y + x,
            })),
        )
        .style(crate::theme::mixer_well),
        crate::splitter::view(true, MixMsg::SplitSide),
        container(scrollable(browser).height(Length::Fill)).padding(10).height(Length::Fill).style(crate::theme::strip(false)),
    ]
    .into()
}
