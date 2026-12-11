//! The application: its state (App), its messages, and the work shared by
//! update and view. Each area of App lives in a module of its own.

use crate::{arrange, browser, demo, editor, files, keys, midi_in, mix, panels, playback, prefs, presets, roll, score_view, theme};
use crate::cli::*;
use crate::dialogs::*;
use crate::LIVE_AUDIO;
use corinzia_layout::{layout_line, layout_pages, DisplayList};
use corinzia_model::Project;
use corinzia_score::Frac;
use corinzia_edit::names::{clef_at, top_line};
use editor::{Editor, PopoverKind};
use iced::widget::{button, canvas, container, row, stack, text, text_input, Space};
use iced::{Element, Length, Size, Subscription, Task, Theme, Vector};
use keys::Action;
use panels::Panel;
use score_view::{Caret, Highlight, ScoreView, StaffPoint, ViewEvent};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

mod actions;
pub(crate) mod along;
mod chant;
mod document;
mod midi_keys;
mod mixing;
mod piano_roll;
pub(crate) mod update;
mod view;

use actions::*;
use document::*;
use midi_keys::*;
use piano_roll::*;

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View {
    Page,
    Panorama,
}

pub(crate) struct Popover {
    pub(crate) kind: PopoverKind,
    pub(crate) input: String,
    pub(crate) error: Option<String>,
    /// The item on the page being retyped (opened by a double-click).
    pub(crate) target: Option<u64>,
    /// The point on the canvas it opens by: what was clicked, else the
    /// selection or the caret.
    pub(crate) anchor: Option<iced::Point>,
}

/// The piano roll's track, notes (as built for a music revision), selection,
/// view, and while a drag is under way the tweaks as they were.
pub(crate) struct RollState {
    pub(crate) content: roll::Roll,
    pub(crate) built: u64,
    pub(crate) movement: usize,
    pub(crate) selected: Vec<corinzia_model::Id>,
    pub(crate) ppq: f32,
    pub(crate) scroll_x: f32,
    pub(crate) top_key: i32,
    pub(crate) origin: Vec<corinzia_model::Tweak>,
    pub(crate) dragged: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Score,
    Mix,
    /// The motif bank, and (to come) accompaniment and composition built
    /// on it, played from a live performer's MIDI input.
    Explore,
    /// The virtual room the players sit in, heard through a three-mic tree.
    Room,
}

/// What a mark's right-click menu is about: a time signature (its meter's
/// index) or a tempo mark (its index).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Marked {
    Time(usize),
    Tempo(usize),
}

/// A mark's right-click menu: what it is about, whether it is hidden,
/// where it was clicked (the staff's lane and the time, to change it) and
/// the click on screen.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TimeMenu {
    pub(crate) what: Marked,
    pub(crate) hidden: bool,
    pub(crate) lane: usize,
    pub(crate) at: Frac,
    pub(crate) screen: iced::Point,
}

/// The top bar's height (two rows of controls; a hairline under it).
pub(crate) const TOOLBAR_HEIGHT: f32 = 78.0;
/// The transport bar's height (over the status bar).
pub(crate) const TRANSPORT_HEIGHT: f32 = 40.0;

/// A dynamic or mark being dragged from the panel or the keypad: what it
/// does, its symbol, and where the pointer was first and is now (window).
#[derive(Debug, Clone)]
pub(crate) struct Carry {
    pub(crate) action: Action,
    pub(crate) glyph: String,
    pub(crate) from: Option<iced::Point>,
    pub(crate) at: Option<iced::Point>,
}

/// Dragging a carried mark: the pointer moved, or let go.
#[derive(Debug, Clone, Copy)]
pub(crate) enum CarryMsg {
    Move(iced::Point),
    Drop,
}

/// The navigator's window: closing it, dragging it, and a press or drag in
/// its miniature (a desk point to show).
#[derive(Debug, Clone, Copy)]
pub(crate) enum NavMsg {
    Close,
    Hover(bool),
    Grab,
    Drag(iced::Point),
    Release,
    Jump(iced::Point),
}

/// The navigator on screen: the pointer over it, and while dragged, where
/// it was taken (as the keypad's).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Navigator {
    pub(crate) hovered: bool,
    pub(crate) grab: Option<Option<iced::Vector>>,
}

/// The text box card: typing, the size, deleting it, done.
#[derive(Debug, Clone)]
pub(crate) enum TextBoxMsg {
    Edit(String),
    Size(f64),
    Delete,
    Done,
}

/// The Room tab: the room's kind and settings, and the floor plan.
#[derive(Debug, Clone)]
pub(crate) enum RoomMsg {
    Kind(usize),
    Width(f64),
    Depth(f64),
    Height(f64),
    Reverb(f64),
    Bright(f64),
    TreeWidth(f64),
    /// A slider let go: the next change is a new undo step.
    Released,
    ResetSeats,
    Plan(crate::room_view::RoomEvent),
}

/// The keypad's own controls (its keys send `Action`s).
#[derive(Debug, Clone, Copy)]
pub(crate) enum KeypadMsg {
    Page(u8),
    Close,
    /// The pointer onto the keypad (true) or off it: faded while away.
    Hover(bool),
    /// The title bar pressed: dragging starts.
    Grab,
    /// The pointer moved while dragging (in the score's area).
    Drag(iced::Point),
    Release,
}

/// The keypad on screen: its page, and while dragged, where it was taken
/// (from its top left; known from the pointer's first move).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Keypad {
    pub(crate) page: u8,
    pub(crate) grab: Option<Option<iced::Vector>>,
    /// The pointer over it: shown whole (else half transparent).
    pub(crate) hovered: bool,
}

/// The menu's choices.
#[derive(Debug, Clone, Copy)]
pub(crate) enum MenuMsg {
    Change,
    Hide(bool),
}

/// The score on screen: the engraved pages, how they are shown, and the
/// side panel and popover over them.
pub(crate) struct ScoreState {
    /// The text box selected on the page, and the one being typed into
    /// (its card's text).
    pub(crate) text_box: Option<u64>,
    pub(crate) text_edit: Option<(u64, String)>,
    pub(crate) view: View,
    pub(crate) pages: Vec<DisplayList>,
    pub(crate) engraved: Option<u64>, // editor revision of `pages`
    pub(crate) engrave_ms: f64,
    pub(crate) zoom: f32,
    pub(crate) pan: Vector,
    pub(crate) selected: HashSet<u64>,
    /// Each note's, rest's and chord's voice (1 to 4), by id: their colour.
    pub(crate) voices: std::collections::HashMap<u64, u8>,
    pub(crate) cache: canvas::Cache,
    /// Bumped whenever `pages` change (an engraving).
    pub(crate) pages_gen: u64,
    /// The fingerprint of what `cache` holds (see `App::score_view`): it
    /// is cleared only when that changes, not on every message.
    pub(crate) drawn: std::cell::Cell<u64>,
    /// The scale the cached pages are drawn at (0: not yet).
    pub(crate) drawn_px: std::cell::Cell<f32>,
    pub(crate) panel: Panel,
    pub(crate) popover: Option<Popover>,
    /// The right-click menu of a time signature, open by the click.
    pub(crate) menu: Option<TimeMenu>,
    /// The part shown (a player), or the full score.
    pub(crate) part: Option<corinzia_model::Id>,
    /// The lane each engraved staff shows.
    pub(crate) staff_lanes: Vec<usize>,
    /// Every movement on the pages, one after another (Page view).
    pub(crate) all_movements: bool,
    /// The movement each page shows.
    pub(crate) page_movements: Vec<usize>,
    /// The movement edited when the view was last brought up to date.
    pub(crate) shown_movement: usize,
    /// The floating keypad's page and drag (shown when `prefs.keypad`).
    pub(crate) keypad: Keypad,
    /// A dynamic or mark being dragged onto a note.
    pub(crate) carry: Option<Carry>,
    /// The navigator's window, and its miniature's drawing (made again
    /// when what it was drawn from changes: `nav_drawn`).
    pub(crate) nav: Navigator,
    pub(crate) nav_cache: canvas::Cache,
    pub(crate) nav_drawn: std::cell::Cell<u64>,
}

/// The Mix tab: the mixer's selection, the arrange view and the piano roll.
pub(crate) struct MixView {
    pub(crate) strip: Option<corinzia_model::Id>, // the selected strip
    pub(crate) fx: Option<corinzia_model::Id>,    // and its selected effect (audio node)
    /// The presets of the plugin shown, and the name being typed.
    pub(crate) preset_names: Vec<String>,
    pub(crate) preset_name: String,
    /// The mixer hidden (Ctrl+M): the arrange view takes its room.
    pub(crate) mixer_hidden: bool,
    /// The automation each track's arrange lane shows (none: notes only),
    /// and the curves drawn for them.
    pub(crate) auto_shown: std::collections::HashMap<corinzia_model::Id, corinzia_model::AutoTarget>,
    pub(crate) arrange_curves: Vec<Option<arrange::Curve>>,
    pub(crate) arrange_clips: Vec<arrange::ClipBlock>,
    pub(crate) arrange: arrange::Content,
    pub(crate) arrange_cache: canvas::Cache,
    /// The lanes' drawing (see `arrange::Layers`) and the scroll it was
    /// made at.
    pub(crate) arrange_body: canvas::Cache,
    pub(crate) arrange_anchor: std::cell::Cell<f32>,
    /// A hash of the lanes, clips and curves (see `sync`) and of what the
    /// cached arrange drawing was made from (see `App::arrange_view`): the
    /// cache is cleared only when the latter changes.
    pub(crate) arrange_hash: u64,
    pub(crate) arrange_drawn: std::cell::Cell<u64>,
    pub(crate) arrange_ppq: f32,
    pub(crate) arrange_scroll: f32,
    pub(crate) arrange_scroll_y: f32,
    /// Folders folded away in the arrange view.
    pub(crate) folded: HashSet<String>,
    /// The clip selected in the arrange view (track, clip), and while it is
    /// dragged, the clip as it was (its length made explicit).
    pub(crate) selected_clip: Option<(corinzia_model::Id, corinzia_model::Id)>,
    pub(crate) clip_origin: Option<corinzia_model::AudioClip>,
    pub(crate) clip_dragged: bool,
    /// Ctrl was held at the press: the first drag step makes the copy.
    pub(crate) clip_copy: bool,
    /// How "Follow this clip" reads a recording's beats.
    pub(crate) follow: mix::FollowOptions,
    /// The piano roll, when open.
    pub(crate) roll: Option<RollState>,
}

/// The cards open over the window, at most one of each.
#[derive(Default)]
pub(crate) struct Dialogs {
    pub(crate) new_score: Option<NewScore>,
    pub(crate) players: Option<PlayersDialog>,
    pub(crate) layout: Option<LayoutDialog>,
    pub(crate) prefs: Option<PrefsDialog>,
    pub(crate) motif: Option<MotifDialog>,
    /// Corinzia's own file browser, when the system's dialog cannot open.
    pub(crate) browser: Option<browser::Browser>,
    /// What waits for "discard unsaved changes?" to be answered.
    pub(crate) confirm: Option<Box<Message>>,
    /// The keyboard shortcut overview (F1).
    pub(crate) help: bool,
    /// The Export menu is open.
    pub(crate) export_menu: bool,
    /// The Demos menu is open.
    pub(crate) demo_menu: bool,
    /// The Recent menu is open.
    pub(crate) recent_menu: bool,
}

/// Audio exports under way.
#[derive(Default)]
pub(crate) struct Exports {
    /// The one rendering.
    pub(crate) bounce: Option<corinzia_audio::bounce::Bounce>,
    /// Stems still to render after it: (track, its file), and how many
    /// there were with the folder they go in.
    pub(crate) stems: std::collections::VecDeque<(corinzia_model::Id, PathBuf)>,
    pub(crate) stems_done: Option<(usize, PathBuf)>,
}

/// The project's file, and autosave (projects with a file): the revision
/// on disk, and when the next coalesced save is due.
#[derive(Default)]
pub(crate) struct Document {
    pub(crate) path: Option<PathBuf>,
    pub(crate) saved_revision: u64,
    pub(crate) autosave_at: Option<std::time::Instant>,
    pub(crate) saving: bool,
}

/// The MIDI keyboard, when one is chosen, and the keys held on it.
#[derive(Default)]
pub(crate) struct MidiKeys {
    pub(crate) input: Option<midi_in::Input>,
    pub(crate) held: Vec<u8>,
}

pub(crate) struct App {
    pub(crate) editor: Editor,
    /// Playing along in the Explore tab.
    pub(crate) along: along::Along,
    pub(crate) playback: playback::Playback,
    /// The preferences in use (the card that edits them is in `dialogs`).
    pub(crate) prefs: prefs::Prefs,
    pub(crate) tab: Tab,
    pub(crate) score: ScoreState,
    pub(crate) mix: MixView,
    pub(crate) dialogs: Dialogs,
    pub(crate) exports: Exports,
    pub(crate) doc: Document,
    pub(crate) midi: MidiKeys,
    pub(crate) undo_tip: String,
    pub(crate) screenshot: Option<PathBuf>,
    pub(crate) frames: u32,
    /// The window's size (logical pixels), for keeping the selection in view.
    pub(crate) window: Size,
    /// The score desk's size as last laid out (zero until then): the
    /// keypad and navigator are kept on it, whatever the window events said.
    pub(crate) desk_size: std::cell::Cell<Size>,
    /// Files being dragged over the window, there (Wayland).
    pub(crate) drag_over: Option<iced::Point>,
}

#[derive(Debug, Clone)]
pub(crate) enum Message {
    /// The Explore tab's Play along panel.
    Along(along::AlongMsg),
    /// The time signature's right-click menu.
    Menu(MenuMsg),
    /// The floating keypad: its page, closing it, dragging it.
    Keypad(KeypadMsg),
    /// A dynamic or mark dragged from the panel onto a note.
    Carry(CarryMsg),
    /// The navigator window.
    Navigator(NavMsg),
    /// The text box card.
    TextBox(TextBoxMsg),
    /// The Room tab.
    Room(RoomMsg),
    SetView(View),
    SetPanel(Panel),
    Mix(mix::MixMsg),
    Arrange(arrange::ArrangeEvent),
    /// A score from the recent list.
    OpenRecent(std::path::PathBuf),
    /// Are the singers being rendered done?
    SingersPoll,
    /// A demo piece (its index in `demo::DEMOS`).
    OpenDemo(usize),
    /// The divider between the arrange view and the mixer dragged (pixels;
    /// none: let go).
    SplitMixer(Option<f32>),
    /// The Score tab's side panel's edge dragged (by so much; none: let go).
    SplitPanel(Option<f32>),
    ZoomBy(f32),
    Canvas(ViewEvent),
    Key(iced::keyboard::Event),
    Act(Action),
    Popover(PopoverMsg),
    New(NewMsg),
    Players(PlayersMsg),
    Layout(LayoutMsg),
    Prefs(PrefsMsg),
    Motif(MotifMsg),
    /// Read the MIDI keyboard.
    MidiPoll,
    /// The answer to "discard unsaved changes?".
    ConfirmDiscard(bool),
    /// Runs the message if there are no unsaved changes, or the user agrees to drop them.
    Guarded(Box<Message>),
    Proceed(Box<Message>),
    Open,
    /// Open, showing MusicXML files only.
    Import,
    Opened(Option<PathBuf>),
    /// The system file dialog's answer; `failed`: it could not open.
    Picked { purpose: browser::Purpose, path: Option<PathBuf>, failed: bool },
    /// A sound file chosen for an audio track.
    AudioChosen(corinzia_model::Id, Option<PathBuf>),
    /// A picture chosen for a frame.
    PictureChosen(Option<PathBuf>),
    Browser(browser::BrowserMsg),
    /// A file dropped on the window.
    Dropped(PathBuf),
    /// Files dropped at a point of the window (Wayland, where the drop's
    /// place is known), and files dragged over it (none: gone).
    DroppedAt(Vec<PathBuf>, iced::Point),
    DragOver(Option<iced::Point>),
    /// The window's native handles came: (Wayland display, surface).
    NativeWindow(Option<(usize, usize)>),
    ExportMenu(bool),
    /// The Demos menu opened or closed.
    DemoMenu(bool),
    /// The Recent menu opened or closed.
    RecentMenu(bool),
    /// Show a player's part (None: the full score).
    SetPart(Option<corinzia_model::Id>),
    Resized(Size),
    SaveTo(Option<PathBuf>),
    Export(files::Format),
    ExportTo(files::Format, Option<PathBuf>),
    Frame,
    /// While plugin editors are open: their timers, descriptors and windows.
    PluginTick,
    Autosaved(u64, Result<(), String>),
    Shot(iced::window::Screenshot),
    Roll(RollMsg),
}

pub(crate) const POPOVER_INPUT: &str = "popover-input";
pub(crate) const TEXT_BOX_INPUT: &str = "text-box-input";
pub(crate) const NEW_TITLE: &str = "new-score-title";
pub(crate) const PLAYERS_ADD: &str = "players-add";

pub(crate) fn quarters(f: Frac) -> f64 {
    f.num as f64 * 4.0 / f.den as f64
}

impl App {
    pub(crate) fn boot() -> (App, Task<Message>) {
        let a = args();
        let mut app = App::from_args(a.clone());
        // A screenshot of a scripted state: the commands first (`--do`, then
        // `--script`), in the window.
        if a.screenshot.is_some() {
            app.run_commands(a.commands.clone(), true);
            if let Some(text) = a.script.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
                app.run_commands(text.lines().map(String::from), true);
            }
        }
        (app, native_window())
    }

    /// The app as the command line asks for it (file, view, scripted keys);
    /// no window is needed, so `--export` runs headless.
    /// `from_args` without giving the arguments up.
    pub(crate) fn from_args_keeping(a: &Args) -> App {
        App::from_args(a.clone())
    }

    pub(crate) fn from_args(a: Args) -> App {
        let (project, path, status) = match &a.file {
            Some(f) => match files::load(f) {
                Ok(loaded) => loaded,
                Err(e) => (demo::project(), None, format!("Could not open {}: {e} — showing the demo", f.display())),
            },
            None => match a.demo.and_then(|n| demo::demo(n.wrapping_sub(1))) {
                Some((p, _)) => {
                    let name = p.title.clone();
                    (p, None, format!("{name} (demo) · Space plays"))
                }
                None => (demo::orchestra(), None, "A Festival Prelude (demo) · Space plays · Demos lists more · N starts note input · drag selects · right-drag pans · Ctrl+wheel zooms".to_string()),
            },
        };
        let mut app = App::new(project, path, a.view, status);
        app.screenshot = a.screenshot;
        app.score.part = a.part.and_then(|n| app.editor.project.players.get(n.wrapping_sub(1))).map(|p| p.id);
        if let Some(n) = a.chant {
            app.editor.show_chant(n.checked_sub(1));
        }
        if a.file.is_none() && a.demo.and_then(|n| demo::demo(n.wrapping_sub(1))).is_some_and(|d| d.1) {
            app.editor.show_chant(Some(0));
        }
        app.score.engraved = None;
        for t in &a.keys {
            // An open popover takes typed text ("type:5:4") and Enter.
            if app.score.popover.is_some() {
                if let Some(text) = t.strip_prefix("type:") {
                    let _ = app.update(Message::Popover(PopoverMsg::Input(text.to_string())));
                    continue;
                }
                if t == "enter" {
                    let _ = app.update(Message::Popover(PopoverMsg::Submit));
                    continue;
                }
            }
            match parse_key_token(t) {
                Some((key, mods)) => app.press(&key, mods).into_iter().for_each(drop),
                None => eprintln!("--keys: cannot parse {t:?}"),
            }
        }
        app.sync();
        app
    }

    pub(crate) fn new(project: Project, path: Option<PathBuf>, view: View, status: String) -> App {
        let live = LIVE_AUDIO.load(std::sync::atomic::Ordering::Relaxed);
        let prefs = if cfg!(test) { prefs::Prefs::default() } else { prefs::Prefs::load() };
        theme::set(&prefs.theme);
        let pb = playback::Playback::new(live, &prefs);
        let mut app = Self::with_playback(project, path, view, status, pb);
        app.open_midi(&prefs.midi_input);
        crate::fader::WHEEL_MOVES.store(prefs.wheel_moves_faders, std::sync::atomic::Ordering::Relaxed);
        app.prefs = prefs;
        app
    }

    /// A project in the window, keeping the audio output and plugins.
    pub(crate) fn with_playback(project: Project, path: Option<PathBuf>, view: View, status: String, mut playback: playback::Playback) -> App {
        playback.stop();
        let mut editor = Editor::new(project);
        editor.status = status; // an audio problem shows on the right of the status bar
        let mut app = App {
            editor,
            along: along::Along::default(),
            playback,
            prefs: prefs::Prefs::default(),
            tab: Tab::Score,
            score: ScoreState {
                view,
                pages: vec![],
                engraved: None,
                engrave_ms: 0.0,
                zoom: 0.9, // an A4 page fits the default window
                pan: Vector::new(24.0, 24.0),
                selected: HashSet::new(),
                voices: Default::default(),
                keypad: Keypad::default(),
                carry: None,
                text_box: None,
                text_edit: None,
                nav: Navigator::default(),
                nav_cache: canvas::Cache::new(),
                nav_drawn: std::cell::Cell::new(u64::MAX),
                cache: canvas::Cache::new(),
                pages_gen: 0,
                drawn: std::cell::Cell::new(0),
                drawn_px: std::cell::Cell::new(0.0),
                panel: Panel::Notes,
                popover: None,
                menu: None,
                part: None,
                staff_lanes: Vec::new(),
                all_movements: false,
                page_movements: Vec::new(),
                shown_movement: 0,
            },
            mix: MixView {
                strip: None,
                fx: None,
                preset_names: Vec::new(),
                preset_name: String::new(),
                mixer_hidden: false,
                auto_shown: Default::default(),
                arrange_curves: Vec::new(),
                arrange_clips: Vec::new(),
                arrange: arrange::Content::default(),
                arrange_cache: canvas::Cache::new(),
                arrange_body: canvas::Cache::new(),
                arrange_anchor: std::cell::Cell::new(0.0),
                arrange_hash: 0,
                arrange_drawn: std::cell::Cell::new(0),
                arrange_ppq: 40.0,
                arrange_scroll: 0.0,
                arrange_scroll_y: 0.0,
                folded: HashSet::new(),
                selected_clip: None,
                clip_origin: None,
                clip_dragged: false,
                clip_copy: false,
                follow: Default::default(),
                roll: None,
            },
            dialogs: Dialogs::default(),
            exports: Exports::default(),
            doc: Document { path, ..Default::default() },
            midi: MidiKeys::default(),
            undo_tip: String::new(),
            screenshot: None,
            frames: 0,
            desk_size: std::cell::Cell::new(Size::ZERO),
            window: (if cfg!(test) { None } else { crate::cli::args().size }).map_or(Size::new(1280.0, 860.0), |(w, h)| Size::new(w, h)),
            drag_over: None,
        };
        app.sync();
        app
    }

    pub(crate) fn title(&self) -> String {
        let p = &self.editor.project;
        let name = if p.title.is_empty() { "Untitled" } else { &p.title };
        format!("{}{name} — Corinzia", if self.editor.modified { "• " } else { "" })
    }

    /// The pages showing movement `mi`.
    pub(crate) fn pages_of(&self, mi: usize) -> std::ops::Range<usize> {
        let first = self.score.page_movements.iter().position(|&m| m == mi).unwrap_or(0);
        let n = self.score.page_movements.iter().filter(|&&m| m == mi).count();
        first..first + n
    }

    /// Native engraving of the current movement (milliseconds).
    pub(crate) fn engrave(&mut self) {
        self.score.engraved = Some(self.editor.music_revision);
        self.score.voices = voices_by_id(&self.editor.project);
        // A Byzantine chant shown in place of the movement.
        if let Some(c) = self.editor.shown_chant() {
            let t = Instant::now();
            self.score.pages = corinzia_layout::byz::engrave(c, &corinzia_layout::byz::ByzPage::default());
            self.score.pages_gen += 1;
            self.score.staff_lanes.clear();
            self.score.page_movements = vec![self.editor.movement; self.score.pages.len()];
            self.score.engrave_ms = t.elapsed().as_secs_f64() * 1000.0;
            self.mix.arrange = arrange::content(&self.editor.project, self.editor.movement);
            return;
        }
        let Some(m) = self.editor.movement() else {
            self.score.pages.clear();
            return;
        };
        let t = Instant::now();
        // A part: the player's staves, as written, with multi-bar rests.
        let part = self.score.part.filter(|p| m.lanes.iter().any(|l| l.player == *p));
        let project = &self.editor.project;
        let score_of = |mi: usize| {
            let m = &project.movements[mi];
            match part {
                Some(p) => {
                    let s = corinzia_perform::part_score(project, m, p);
                    let lanes = (0..m.lanes.len()).filter(|&li| m.lanes[li].player == p).collect();
                    ((s, lanes), files::page_setup(&project.part_layout, true))
                }
                None => {
                    let mut s = corinzia_perform::score_as(project, m, self.editor.transposed);
                    let lanes = if project.layout.condense { corinzia_model::notation::condense(&mut s) } else { (0..s.parts.len()).collect() };
                    ((s, lanes), files::page_setup(&project.layout, false))
                }
            }
        };
        let ((score, lanes), (opt, spec)) = score_of(self.editor.movement);
        self.score.staff_lanes = lanes;
        self.score.page_movements.clear();
        self.score.pages = match self.score.view {
            // Every movement, as printed: each from a new page, the work's
            // header on the first, page numbers running on.
            View::Page if self.score.all_movements => {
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
                    self.score.page_movements.extend(std::iter::repeat_n(mi, these.len()));
                    pages.extend(these);
                }
                pages
            }
            View::Page => layout_pages(&score, &opt, &spec),
            View::Panorama => {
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
                };
                vec![l]
            }
        };
        self.score.pages_gen += 1;
        if self.score.page_movements.len() != self.score.pages.len() {
            self.score.page_movements = vec![self.editor.movement; self.score.pages.len()];
        }
        self.score.engrave_ms = t.elapsed().as_secs_f64() * 1000.0;
        self.mix.arrange = arrange::content(&self.editor.project, self.editor.movement);
    }

    /// Brings the engraving and the selection colours up to date.
    pub(crate) fn sync(&mut self) {
        if self.score.engraved != Some(self.editor.music_revision) {
            self.engrave();
        }
        self.mix.arrange_curves = self.mix.arrange.lanes.iter().map(|l| self.curve(l.track)).collect();
        // Another movement edited, its pages out of sight: go to its first.
        if self.score.shown_movement != self.editor.movement {
            self.score.shown_movement = self.editor.movement;
            self.show_movement_pages();
        }
        self.playback.sync(&self.editor.project, self.editor.music_revision, self.editor.revision, self.doc.path.as_deref().and_then(|p| p.parent()));
        if let Some(note) = self.playback.notice.take() {
            self.editor.status = note;
        }
        arrange::layout_rows(&mut self.mix.arrange, &self.editor.project, &self.mix.folded);
        self.mix.arrange_clips = arrange::clips(&self.editor.project, self.editor.movement, self.movement_section(), &self.playback.pool.media);
        if self.mix.selected_clip.is_some_and(|(t, c)| self.editor.clip(t, c).is_none()) {
            self.mix.selected_clip = None;
        }
        if self.doc.path.is_some() && self.editor.revision != self.doc.saved_revision && self.doc.autosave_at.is_none() && !self.doc.saving {
            self.doc.autosave_at = Some(std::time::Instant::now() + std::time::Duration::from_millis(800));
        }
        self.sync_roll();
        let mut sel = HashSet::new();
        if let Some(id) = self.editor.selection {
            sel.insert(id);
            // A selected chord (or note by its event) shows all its heads.
            if let Some(loc) = self.editor.locate(id) {
                let v = &self.editor.movement().unwrap().lanes[loc.lane].voices[loc.voice];
                if let Some((e, None)) = corinzia_edit::find_event(&v.events, id) {
                    sel.extend(e.heads.iter().map(|h| h.id));
                }
            }
        }
        if let (Some(r), Some(m)) = (self.editor.range, self.editor.movement()) {
            for l in m.lanes.iter().skip(r.lane_from).take(r.lane_to + 1 - r.lane_from) {
                for v in &l.voices {
                    for e in v.events.iter().filter(|e| e.start >= r.from && e.start < r.to) {
                        sel.insert(e.id);
                        sel.extend(e.heads.iter().map(|h| h.id));
                        sel.extend(e.dynamic.map(|_| corinzia_score::score::ids::dynamic(e.id)));
                    }
                }
            }
        }
        // In a chant, the element before the caret.
        if self.editor.chant.is_some() && self.editor.chant_caret > 0 {
            sel.insert(corinzia_layout::byz::element_id(self.editor.chant_caret - 1));
        }
        sel.extend(self.editor.selected_slur());
        sel.extend(self.editor.selected_hairpin().map(corinzia_score::score::ids::hairpin));
        sel.extend(self.editor.picked.iter().copied());
        // A text box selected: its words in the selection's colour.
        sel.extend(self.score.text_box);
        self.score.selected = sel;
        self.undo_tip = self.editor.undo_label().map(|l| format!("Undo {l} (Ctrl+Z)")).unwrap_or_else(|| "Nothing to undo".into());
        // (The score's and the arrange view's drawings are redone only when
        // what they show changes: see `score_view` and `arrange_view`.)
        self.mix.arrange_hash = {
            use std::hash::Hasher;
            let mut w = HashWriter(std::collections::hash_map::DefaultHasher::new());
            let _ = std::fmt::Write::write_fmt(&mut w, format_args!("{:?}{:?}{:?}", self.mix.arrange, self.mix.arrange_clips, self.mix.arrange_curves));
            w.0.finish()
        };
    }

    /// The score canvas's size: the window less the toolbar, side panel and
    /// status bar (and their hairlines).
    pub(crate) fn viewport(&self) -> Size {
        let desk = self.desk_size.get();
        if desk.width > 0.0 && desk.height > 0.0 {
            return desk;
        }
        Size::new((self.window.width - self.side_width() - crate::splitter::SIZE).max(100.0), (self.window.height - TOOLBAR_HEIGHT - 1.0 - TRANSPORT_HEIGHT - 1.0 - 27.0).max(100.0))
    }

    /// Pans so that the selection (or the caret's note) is in view.
    pub(crate) fn reveal(&mut self) {
        let ed = &self.editor;
        // What to show: the selected element, or the events at the caret.
        let mut ids: Vec<u64> = ed.selection.into_iter().collect();
        if ids.is_empty() {
            if let Some(m) = ed.movement() {
                if let Some(l) = m.lanes.get(ed.caret_lane) {
                    for v in &l.voices {
                        if let Some(e) = v.events.iter().find(|e| e.start <= ed.caret && ed.caret <= e.end()) {
                            ids.push(e.id);
                            ids.extend(e.heads.iter().map(|h| h.id));
                        }
                    }
                }
            }
        }
        if ids.is_empty() || self.score.pages.is_empty() {
            return;
        }
        let font = corinzia_layout::font::Font::bravura();
        let origins = score_view::page_origins(&self.score.pages, self.page_column());
        let mut r: Option<[f32; 4]> = None;
        for (p, o) in self.score.pages.iter().zip(&origins) {
            for it in p.items.iter().filter(|it| ids.contains(&it.id())) {
                let b = it.bounds(font);
                let b = [b[0] + o.x, b[1] + o.y, b[2] + o.x, b[3] + o.y];
                r = Some(match r {
                    None => b,
                    Some(a) => [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
                });
            }
        }
        let Some(r) = r else { return };
        let px = self.score.zoom * score_view::BASE_PX;
        let (x0, y0, x1, y1) = (r[0] * px + self.score.pan.x, r[1] * px + self.score.pan.y, r[2] * px + self.score.pan.x, r[3] * px + self.score.pan.y);
        let vp = self.viewport();
        let margin = 60.0;
        let shift = |lo: f32, hi: f32, size: f32| -> f32 {
            if hi - lo > size - 2.0 * margin {
                0.0
            } else if lo < margin {
                margin - lo
            } else if hi > size - margin {
                size - margin - hi
            } else {
                0.0
            }
        };
        self.score.pan += Vector::new(shift(x0, x1, vp.width), shift(y0, y1, vp.height));
    }

    /// While playing, the score follows the playhead: in Page view the
    /// page turns (the view jumps to the page playing once the playhead
    /// leaves the view); in Panorama the view jumps on to it the same way,
    /// without scrolling along.
    pub(crate) fn follow_playhead(&mut self) {
        let Some((id, q)) = self.playback.playhead() else { return };
        let Some(mi) = self.editor.project.movements.iter().position(|m| m.id == id) else { return };
        if self.score.pages.is_empty() || !(self.score.all_movements || mi == self.editor.movement) {
            return;
        }
        let origins = score_view::page_origins(&self.score.pages, self.page_column());
        let Some((k, (x, top, bottom))) = self.pages_of(mi).filter(|&k| k < self.score.pages.len()).find_map(|k| score_view::playhead_spot(&self.score.pages[k], q).map(|s| (k, s))) else { return };
        let px = self.score.zoom * score_view::BASE_PX;
        let o = origins[k];
        let (sx, sy0, sy1) = ((o.x + x) * px + self.score.pan.x, (o.y + top) * px + self.score.pan.y, (o.y + bottom) * px + self.score.pan.y);
        let vp = self.viewport();
        if sx >= 0.0 && sx <= vp.width && sy0 >= 0.0 && sy1 <= vp.height {
            return;
        }
        if self.score.view == View::Page {
            // Turn to the page: its corner where a page is shown.
            self.score.pan = Vector::new(24.0 - o.x * px, 24.0 - o.y * px);
            // A page taller than the view: its playing system in view.
            let sy1 = (o.y + bottom) * px + self.score.pan.y;
            if sy1 > vp.height {
                self.score.pan.y -= sy1 - vp.height + 24.0;
            }
        } else {
            let margin = 60.0;
            if sx < 0.0 || sx > vp.width {
                self.score.pan.x += margin - sx;
            }
            if sy0 < 0.0 || sy1 > vp.height {
                self.score.pan.y += margin - sy0;
            }
        }
    }

    /// Scrolls to the current movement's first page if none of its pages
    /// is in view (several movements shown).
    pub(crate) fn show_movement_pages(&mut self) {
        let pages = self.pages_of(self.editor.movement);
        if !self.score.all_movements || pages.is_empty() {
            return;
        }
        let origins = score_view::page_origins(&self.score.pages, self.page_column());
        let px = self.score.zoom * score_view::BASE_PX;
        let vp = self.viewport();
        let visible = pages.clone().any(|k| {
            let (x0, x1) = (origins[k].x * px + self.score.pan.x, (origins[k].x + self.score.pages[k].width) * px + self.score.pan.x);
            let (y0, y1) = (origins[k].y * px + self.score.pan.y, (origins[k].y + self.score.pages[k].height) * px + self.score.pan.y);
            x1 > 0.0 && x0 < vp.width && y1 > 0.0 && y0 < vp.height
        });
        if !visible {
            // (Pages in a row or a column: to the first one's corner.)
            self.score.pan = Vector::new(24.0 - origins[pages.start].x * px, 24.0 - origins[pages.start].y * px);
        }
    }

    /// Whether Page view stacks its pages in a column (the preference);
    /// else they stand side by side, as a printed score opens.
    pub(crate) fn page_column(&self) -> bool {
        self.score.view == View::Page && self.prefs.pages_in_a_column
    }

    /// Ctrl+0: the page fills the canvas's width.
    pub(crate) fn fit_width(&mut self) {
        let Some(page) = self.score.pages.first() else { return };
        let vp = self.viewport();
        self.score.zoom = ((vp.width - 48.0) / (page.width * score_view::BASE_PX)).clamp(0.25, 8.0);
        self.score.pan = Vector::new(24.0, self.score.pan.y.min(24.0));
    }

    pub(crate) fn subscription(&self) -> Subscription<Message> {
        let window = iced::event::listen_with(|e, _, _| match e {
            iced::Event::Window(iced::window::Event::FileDropped(p)) => Some(Message::Dropped(p)),
            iced::Event::Window(iced::window::Event::Resized(s)) => Some(Message::Resized(s)),
            // The size it opened at (a window opened at another size than
            // asked, or at the size asked, sends no resize).
            iced::Event::Window(iced::window::Event::Opened { size, .. }) => Some(Message::Resized(size)),
            _ => None,
        });
        let keys = Subscription::batch([iced::keyboard::listen().map(Message::Key), window, Subscription::run(dnd_events)]);
        let keys = if self.playback.editors_busy() { Subscription::batch([keys, Subscription::run(plugin_clock)]) } else { keys };
        // Singers being rendered: checked four times a second.
        let keys = if self.playback.singing() { Subscription::batch([keys, Subscription::run(singers_clock)]) } else { keys };
        // (Playing along is timed by these ticks too: then they always come.)
        crate::midi_in::TICKING.store(self.along.on, std::sync::atomic::Ordering::Relaxed);
        let keys = if self.midi.input.is_some() || self.along.on { Subscription::batch([keys, Subscription::run(midi_clock)]) } else { keys };
        if self.screenshot.is_some() || self.playback.busy() || self.doc.autosave_at.is_some() || self.exports.bounce.is_some() {
            Subscription::batch([keys, iced::window::frames().map(|_| Message::Frame)])
        } else {
            keys
        }
    }
}

/// The main window's Wayland display and surface, for the file drops winit
/// does not take there (none on X11 and Windows: winit takes them).
fn native_window() -> Task<Message> {
    use iced::window::raw_window_handle::{RawDisplayHandle, RawWindowHandle};
    iced::window::oldest().then(|id| match id {
        Some(id) => iced::window::run(id, |w| {
            let display = w.display_handle().ok().and_then(|d| match d.as_raw() {
                RawDisplayHandle::Wayland(h) => Some(h.display.as_ptr() as usize),
                _ => None,
            });
            let surface = w.window_handle().ok().and_then(|h| match h.as_raw() {
                RawWindowHandle::Wayland(h) => Some(h.surface.as_ptr() as usize),
                _ => None,
            });
            display.zip(surface)
        })
        .map(Message::NativeWindow),
        None => Task::none(),
    })
}

/// Where the Wayland listener's events go: the subscription's channel.
static DND: std::sync::Mutex<Option<iced::futures::channel::mpsc::Sender<Message>>> = std::sync::Mutex::new(None);

/// The Wayland listener's events, as messages.
pub(crate) fn dnd_events() -> impl iced::futures::Stream<Item = Message> {
    let (tx, rx) = iced::futures::channel::mpsc::channel(32);
    *DND.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
    rx
}

/// Starts listening for files dropped on a Wayland window.
#[cfg(target_os = "linux")]
pub(crate) fn listen_for_drops(display: usize, surface: usize) -> Result<(), String> {
    let send = |e: crate::wayland_dnd::DndEvent| {
        let m = match e {
            crate::wayland_dnd::DndEvent::Hover(p) => Message::DragOver(p.map(|(x, y)| iced::Point::new(x, y))),
            crate::wayland_dnd::DndEvent::Drop(paths, (x, y)) => Message::DroppedAt(paths, iced::Point::new(x, y)),
        };
        if let Some(tx) = DND.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = tx.try_send(m);
        }
    };
    // The window lives as long as the app.
    unsafe { crate::wayland_dnd::start(display, surface, send) }
}

/// Ticks for plugin editors (their timers, descriptors and windows), about
/// 60 a second, whatever the main window is doing. The thread ends when the
/// subscription is dropped.
/// Ticks while singers are rendered elsewhere: when they are done, the
/// playback plan is built again with them (see `Playback::singers_ready`).
pub(crate) fn singers_clock() -> impl iced::futures::Stream<Item = Message> {
    let (mut tx, rx) = iced::futures::channel::mpsc::channel(1);
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(250));
        if let Err(e) = tx.try_send(Message::SingersPoll) {
            if e.is_disconnected() {
                break;
            }
        }
    });
    rx
}

pub(crate) fn plugin_clock() -> impl iced::futures::Stream<Item = Message> {
    let (mut tx, rx) = iced::futures::channel::mpsc::channel(1);
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(16));
        if let Err(e) = tx.try_send(Message::PluginTick) {
            if e.is_disconnected() {
                break;
            }
        }
    });
    rx
}

/// A segmented control: one button per choice, the chosen one lit.
pub(crate) fn segmented(opts: Vec<(&'static str, bool, Message)>) -> Element<'static, Message> {
    let mut r = row![].spacing(2);
    for (label, on, m) in opts {
        r = r.push(button(text(label).size(13)).padding([3, 12]).style(theme::segment(on)).on_press(m));
    }
    container(r).padding(2).style(theme::trough).into()
}

/// Every note's, rest's, chord's and grace note's voice (1 to 4) by id, in
/// every movement: what colours them on screen.
pub(crate) fn voices_by_id(p: &corinzia_model::Project) -> std::collections::HashMap<u64, u8> {
    let mut out = std::collections::HashMap::new();
    for m in &p.movements {
        for l in &m.lanes {
            for v in &l.voices {
                let n = v.index.clamp(1, 4);
                for e in v.events.iter() {
                    out.insert(e.id, n);
                    out.extend(e.heads.iter().map(|h| (h.id, n)));
                    for g in &e.graces {
                        out.insert(g.id, n);
                        out.extend(g.heads.iter().map(|h| (h.id, n)));
                    }
                }
            }
        }
    }
    out
}

/// Hashes formatted text as it is written, without collecting it.
struct HashWriter(std::collections::hash_map::DefaultHasher);

impl std::fmt::Write for HashWriter {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        std::hash::Hasher::write(&mut self.0, s.as_bytes());
        Ok(())
    }
}
