//! The Room tab: the players on the floor of a virtual room, and the
//! three-mic tree that hears them (its microphones are the Tree L, C and R
//! channels in the mixer). Drag a player, or the tree, to move it; the
//! room's sound follows when it is let go. A drag on the empty floor draws
//! a box: the players in it are selected (Shift adds to them), and a drag
//! on any of them moves them all together.

use corinzia_audio::room;
use corinzia_model::{Id, Project, Room};
use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

/// What the floor plan reports: a player, the players selected, or the
/// tree moved there (metres).
#[derive(Debug, Clone)]
pub enum RoomEvent {
    Seat { track: Id, x: f64, y: f64 },
    Seats(Vec<(Id, f64, f64)>),
    Tree { x: f64, y: f64 },
    /// One of the microphones beyond the tree (its index among them).
    Mic { k: usize, x: f64, y: f64 },
}

/// A player on the plan: its track, short name, colour and seat (metres).
pub struct Player {
    pub track: Id,
    pub name: String,
    /// Its short name on the plan ("Vln. I"); the full one under the pointer.
    pub short: String,
    pub color: Color,
    pub at: (f64, f64),
}

/// The players of `project`'s instrument tracks, in their seats.
pub fn players(project: &Project, room: &Room) -> Vec<Player> {
    room.seats_in(project)
        .into_iter()
        .map(|(track, at)| {
            let name = project.track(track).map(|t| t.name.clone()).unwrap_or_default();
            let abbr = project.instruments.iter().find(|i| i.track == Some(track)).and_then(|i| i.kind).map(|k| k.abbr.to_string());
            // The section's number, if the name has one ("Violins II").
            let number = name.rsplit(' ').next().filter(|w| !w.is_empty() && w.chars().all(|c| matches!(c, 'I' | 'V' | 'X') || c.is_ascii_digit())).map(|w| format!(" {w}")).unwrap_or_default();
            let short = abbr.map(|a| format!("{a}{number}")).unwrap_or_else(|| name.clone());
            Player { track, name, short, color: crate::mix::track_color(project, track), at }
        })
        .collect()
}

pub struct Plan<'a> {
    pub room: &'a Room,
    pub players: Vec<Player>,
}

/// What is being dragged and where it is now (metres); the players
/// selected; a box being drawn (from, to: pixels in the plan).
#[derive(Default)]
pub struct State {
    drag: Option<Drag>,
    selected: Vec<Id>,
    band: Option<(Point, Point)>,
    shift: bool,
}

/// A drag: of the tree, or of players (all those selected), from where it
/// was pressed to where it is now (metres).
#[derive(Clone)]
struct Drag {
    tree: bool,
    /// One of the other microphones (its index), not players.
    mic: Option<usize>,
    from: (f64, f64),
    to: (f64, f64),
}

/// Pixels per metre and the floor's top left, fitting the room into
/// `size` with room for labels; as seen from the hall: the stage at the
/// top.
fn fit(room: &Room, size: Size) -> (f32, Point) {
    let margin = 48.0;
    let k = ((size.width - 2.0 * margin) / room.width as f32).min((size.height - 2.0 * margin) / room.depth as f32).max(1.0);
    let (w, d) = (room.width as f32 * k, room.depth as f32 * k);
    (k, Point::new((size.width - w) / 2.0, (size.height - d) / 2.0))
}

impl Plan<'_> {
    /// Where a player stands during `drag` (moved by it if selected),
    /// kept on the floor.
    fn at(&self, state: &State, pl: &Player) -> (f64, f64) {
        match &state.drag {
            Some(d) if !d.tree && d.mic.is_none() && state.selected.contains(&pl.track) => {
                let (dx, dy) = (d.to.0 - d.from.0, d.to.1 - d.from.1);
                ((pl.at.0 + dx).clamp(0.5, self.room.width - 0.5), (pl.at.1 + dy).clamp(0.5, self.room.depth - 0.5))
            }
            _ => pl.at,
        }
    }
    fn to_screen(&self, size: Size, (x, y): (f64, f64)) -> Point {
        let (k, o) = fit(self.room, size);
        Point::new(o.x + x as f32 * k, o.y + y as f32 * k)
    }
    fn to_room(&self, size: Size, p: Point) -> (f64, f64) {
        let (k, o) = fit(self.room, size);
        let x = ((p.x - o.x) / k) as f64;
        let y = ((p.y - o.y) / k) as f64;
        (x.clamp(0.5, self.room.width - 0.5), y.clamp(0.5, self.room.depth - 0.5))
    }
    /// Which of the other microphones is under `p`.
    fn hit_mic(&self, size: Size, p: Point) -> Option<usize> {
        self.room.extra.iter().rposition(|m| self.to_screen(size, (m.x, m.y)).distance(p) < 10.0)
    }
    /// What is under `p`: a player (by track), or the tree (None).
    fn hit(&self, size: Size, p: Point) -> Option<Option<Id>> {
        if let Some(pl) = self.players.iter().rev().find(|pl| self.to_screen(size, pl.at).distance(p) < 16.0) {
            return Some(Some(pl.track));
        }
        let mics = room::microphones(self.room);
        mics.iter().any(|m| self.to_screen(size, *m).distance(p) < 14.0).then_some(None)
    }
}

impl canvas::Program<RoomEvent> for Plan<'_> {
    type State = State;

    fn update(&self, state: &mut State, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<RoomEvent>> {
        let size = bounds.size();
        let local = || cursor.position().map(|q| Point::new(q.x - bounds.x, q.y - bounds.y));
        match event {
            Event::Keyboard(iced::keyboard::Event::ModifiersChanged(m)) => {
                state.shift = m.shift();
                None
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(bounds)?;
                let at = self.to_room(size, p);
                if let Some(k) = self.hit_mic(size, p) {
                    state.drag = Some(Drag { tree: false, mic: Some(k), from: at, to: at });
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                match self.hit(size, p) {
                    Some(Some(track)) => {
                        // Shift: in or out of the selection; else a player
                        // not selected becomes the selection.
                        if state.shift {
                            if let Some(k) = state.selected.iter().position(|t| *t == track) {
                                state.selected.remove(k);
                                return Some(canvas::Action::request_redraw().and_capture());
                            }
                            state.selected.push(track);
                        } else if !state.selected.contains(&track) {
                            state.selected = vec![track];
                        }
                        state.drag = Some(Drag { tree: false, mic: None, from: at, to: at });
                    }
                    Some(None) => state.drag = Some(Drag { tree: true, mic: None, from: at, to: at }),
                    // The empty floor: a box.
                    None => {
                        if !state.shift {
                            state.selected.clear();
                        }
                        state.band = Some((p, p));
                    }
                }
                Some(canvas::Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.drag.is_some() || state.band.is_some() => {
                let p = cursor.position_in(bounds).or_else(local).unwrap_or_default();
                if let Some(d) = &mut state.drag {
                    d.to = self.to_room(size, p);
                }
                if let Some((_, to)) = &mut state.band {
                    *to = p;
                }
                Some(canvas::Action::request_redraw().and_capture())
            }
            // The player under the pointer shows its details.
            Event::Mouse(mouse::Event::CursorMoved { .. }) => Some(canvas::Action::request_redraw()),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some((a, b)) = state.band.take() {
                    let r = Rectangle::new(Point::new(a.x.min(b.x), a.y.min(b.y)), Size::new((a.x - b.x).abs(), (a.y - b.y).abs()));
                    for pl in &self.players {
                        if r.contains(self.to_screen(size, pl.at)) && !state.selected.contains(&pl.track) {
                            state.selected.push(pl.track);
                        }
                    }
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let d = state.drag.take()?;
                if d.from == d.to {
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                if let Some(k) = d.mic {
                    let m = &self.room.extra[k];
                    let (x, y) = ((m.x + d.to.0 - d.from.0).clamp(0.5, self.room.width - 0.5), (m.y + d.to.1 - d.from.1).clamp(0.5, self.room.depth - 0.5));
                    return Some(canvas::Action::publish(RoomEvent::Mic { k, x, y }).and_capture());
                }
                if d.tree {
                    return Some(canvas::Action::publish(RoomEvent::Tree { x: d.to.0, y: d.to.1 }).and_capture());
                }
                let shifted = State { drag: Some(d), selected: state.selected.clone(), band: None, shift: false };
                let moves: Vec<(Id, f64, f64)> = self.players.iter().filter(|pl| state.selected.contains(&pl.track)).map(|pl| {
                    let (x, y) = self.at(&shifted, pl);
                    (pl.track, x, y)
                }).collect();
                Some(canvas::Action::publish(match moves.as_slice() {
                    [(track, x, y)] => RoomEvent::Seat { track: *track, x: *x, y: *y },
                    _ => RoomEvent::Seats(moves),
                }).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &State, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, cursor: mouse::Cursor) -> Vec<Geometry> {
        let pal = crate::theme::palette();
        let size = bounds.size();
        let mut f = Frame::new(renderer, size);
        f.fill_rectangle(Point::ORIGIN, size, pal.base);
        let (k, o) = fit(self.room, size);
        let floor = Size::new(self.room.width as f32 * k, self.room.depth as f32 * k);
        f.fill_rectangle(o, floor, pal.surface);
        // A metre grid, every 5 m.
        let grid = Color { a: 0.35, ..pal.line };
        for i in (5..).step_by(5).take_while(|i| (*i as f64) < self.room.width) {
            let x = o.x + i as f32 * k;
            f.stroke(&Path::line(Point::new(x, o.y), Point::new(x, o.y + floor.height)), Stroke::default().with_width(1.0).with_color(grid));
        }
        for i in (5..).step_by(5).take_while(|i| (*i as f64) < self.room.depth) {
            let y = o.y + i as f32 * k;
            f.stroke(&Path::line(Point::new(o.x, y), Point::new(o.x + floor.width, y)), Stroke::default().with_width(1.0).with_color(grid));
        }
        f.stroke(&Path::rectangle(o, floor), Stroke::default().with_width(2.0).with_color(pal.dim));
        let label = |f: &mut Frame, s: String, at: Point, color: Color, size: f32, centred: bool| {
            f.fill_text(Text {
                content: s,
                position: at,
                color,
                size: iced::Pixels(size),
                align_x: if centred { iced::alignment::Horizontal::Center.into() } else { iced::alignment::Horizontal::Left.into() },
                align_y: iced::alignment::Vertical::Top,
                ..Text::default()
            });
        };
        label(&mut f, format!("{:.0} m × {:.0} m, {:.0} m high · grid 5 m", self.room.width, self.room.depth, self.room.height), Point::new(o.x, o.y - 26.0), pal.dim, 12.0, false);
        label(&mut f, "the hall".into(), Point::new(o.x + floor.width / 2.0, o.y + floor.height + 8.0), pal.dim, 12.0, true);
        label(&mut f, "stage".into(), Point::new(o.x + floor.width / 2.0, o.y + 6.0), pal.dim, 12.0, true);
        // Where things are, with the one dragged where it is going.
        let room = match &state.drag {
            Some(d) if d.tree => {
                let (dx, dy) = (d.to.0 - d.from.0, d.to.1 - d.from.1);
                Room { tree: ((self.room.tree.0 + dx).clamp(0.5, self.room.width - 0.5), (self.room.tree.1 + dy).clamp(0.5, self.room.depth - 0.5)), ..self.room.clone() }
            }
            _ => self.room.clone(),
        };
        let mics = room::microphones(&room);
        let centre = mics[1];
        // The players by their short names; the one under the pointer (or
        // dragged) with its full name, its distance to the middle microphone
        // and the time its sound takes to get there (at 343 m/s).
        let hovered = cursor.position_in(bounds).filter(|_| state.band.is_none()).and_then(|p| self.players.iter().rev().find(|pl| self.to_screen(size, self.at(state, pl)).distance(p) < 16.0)).map(|pl| pl.track);
        let mut detail = None;
        for pl in &self.players {
            let at = self.at(state, pl);
            let p = self.to_screen(size, at);
            f.stroke(&Path::line(p, self.to_screen(size, centre)), Stroke::default().with_width(1.0).with_color(Color { a: 0.18, ..pl.color }));
            f.fill(&Path::circle(p, 12.0), pl.color);
            f.stroke(&Path::circle(p, 12.0), Stroke::default().with_width(1.5).with_color(Color::WHITE));
            if state.selected.contains(&pl.track) {
                f.stroke(&Path::circle(p, 16.0), Stroke::default().with_width(2.0).with_color(pal.accent));
            }
            label(&mut f, pl.short.clone(), Point::new(p.x, p.y + 14.0), pal.text, 11.0, true);
            if hovered == Some(pl.track) {
                let d = ((at.0 - centre.0).powi(2) + (at.1 - centre.1).powi(2)).sqrt();
                detail = Some((p, format!("{} · {d:.1} m from the tree · {:.1} ms", pl.name, d / room::SPEED * 1000.0)));
            }
        }
        // Over everything: the one pointed at, on a card.
        if let Some((p, s)) = detail {
            let w = 7.0 * s.chars().count() as f32 + 16.0;
            let at = Point::new((p.x - w / 2.0).clamp(4.0, size.width - w - 4.0), p.y - 44.0);
            f.fill(&Path::rounded_rectangle(at, Size::new(w, 24.0), 4.0.into()), pal.raised);
            label(&mut f, s, Point::new(at.x + w / 2.0, at.y + 5.0), pal.text, 12.0, true);
        }
        // The tree: the bar between its microphones, and the three.
        let (l, c, r) = (self.to_screen(size, mics[0]), self.to_screen(size, mics[1]), self.to_screen(size, mics[2]));
        let ink = Stroke::default().with_width(2.0).with_color(pal.accent);
        f.stroke(&Path::line(l, r), ink);
        f.stroke(&Path::line(Point::new(c.x, l.y), c), ink);
        // (The middle one stands towards the stage: its name above it, the
        // outer ones' beside them.)
        for (p, name, off) in [(l, "L", Vector::new(-16.0, -8.0)), (c, "C", Vector::new(0.0, -24.0)), (r, "R", Vector::new(16.0, -8.0))] {
            f.fill(&Path::circle(p, 7.0), pal.accent);
            label(&mut f, name.into(), p + off, pal.accent, 12.0, true);
        }
        // The other microphones: a dot, a line where each points (a
        // figure-8 both ways), its name.
        for (k, m) in self.room.extra.iter().enumerate() {
            let (x, y) = match &state.drag {
                Some(d) if d.mic == Some(k) => ((m.x + d.to.0 - d.from.0).clamp(0.5, self.room.width - 0.5), (m.y + d.to.1 - d.from.1).clamp(0.5, self.room.depth - 0.5)),
                _ => (m.x, m.y),
            };
            let p = self.to_screen(size, (x, y));
            let dir = Vector::new(m.aim.sin() as f32, -(m.aim.cos() as f32)) * 16.0;
            let ink = Stroke::default().with_width(2.0).with_color(pal.accent);
            f.stroke(&Path::line(p, p + dir), ink);
            if m.pattern < 0.15 {
                f.stroke(&Path::line(p, p - dir), ink);
            }
            f.fill(&Path::circle(p, 5.0), if m.pattern > 0.85 { pal.accent } else { pal.text });
            label(&mut f, m.name.clone(), Point::new(p.x, p.y + 8.0), pal.accent, 10.0, true);
        }
        label(&mut f, format!("three-mic tree · {:.1} m wide", room.tree_width), Point::new(c.x, l.y + 12.0), pal.accent, 11.0, true);
        // The box being drawn.
        if let Some((a, b)) = state.band {
            let r = Path::rectangle(Point::new(a.x.min(b.x), a.y.min(b.y)), Size::new((a.x - b.x).abs(), (a.y - b.y).abs()));
            f.fill(&r, Color { a: 0.12, ..pal.accent });
            f.stroke(&r, Stroke::default().with_width(1.0).with_color(pal.accent));
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, state: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.drag.is_some() {
            return mouse::Interaction::Grabbing;
        }
        if state.band.is_some() {
            return mouse::Interaction::Crosshair;
        }
        match cursor.position_in(bounds).map(|p| (self.hit_mic(bounds.size(), p).is_some(), self.hit(bounds.size(), p).is_some())) {
            Some((true, _) | (_, true)) => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}
