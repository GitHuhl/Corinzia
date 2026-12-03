//! The Room tab: the players on the floor of a virtual room, and the
//! three-mic tree that hears them (its microphones are the Tree L, C and R
//! channels in the mixer). Drag a player, or the tree, to move it; the
//! room's sound follows when it is let go.

use corinzia_audio::room;
use corinzia_model::{Id, Project, Room};
use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

/// What the floor plan reports: a player or the tree moved there (metres).
#[derive(Debug, Clone, Copy)]
pub enum RoomEvent {
    Seat { track: Id, x: f64, y: f64 },
    Tree { x: f64, y: f64 },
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

/// What is being dragged, and where it is now (metres).
#[derive(Default)]
pub struct State {
    drag: Option<(Option<Id>, (f64, f64))>,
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
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(bounds)?;
                let what = self.hit(bounds.size(), p)?;
                state.drag = Some((what, self.to_room(bounds.size(), p)));
                Some(canvas::Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.drag.is_some() => {
                let p = cursor.position_in(bounds).unwrap_or_else(|| cursor.position().map(|q| Point::new(q.x - bounds.x, q.y - bounds.y)).unwrap_or_default());
                if let Some((_, at)) = &mut state.drag {
                    *at = self.to_room(bounds.size(), p);
                }
                Some(canvas::Action::request_redraw().and_capture())
            }
            // The player under the pointer shows its details.
            Event::Mouse(mouse::Event::CursorMoved { .. }) => Some(canvas::Action::request_redraw()),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let (what, (x, y)) = state.drag.take()?;
                Some(
                    canvas::Action::publish(match what {
                        Some(track) => RoomEvent::Seat { track, x, y },
                        None => RoomEvent::Tree { x, y },
                    })
                    .and_capture(),
                )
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
        let dragged = state.drag;
        let room = match dragged {
            Some((None, at)) => Room { tree: at, ..self.room.clone() },
            _ => self.room.clone(),
        };
        let mics = room::microphones(&room);
        let centre = mics[1];
        // The players by their short names; the one under the pointer (or
        // dragged) with its full name, its distance to the middle microphone
        // and the time its sound takes to get there (at 343 m/s).
        let hovered = match (dragged, cursor.position_in(bounds)) {
            (Some((Some(t), _)), _) => Some(t),
            (None, Some(p)) => self.players.iter().rev().find(|pl| self.to_screen(size, pl.at).distance(p) < 16.0).map(|pl| pl.track),
            _ => None,
        };
        let mut detail = None;
        for pl in &self.players {
            let at = match dragged {
                Some((Some(t), at)) if t == pl.track => at,
                _ => pl.at,
            };
            let p = self.to_screen(size, at);
            f.stroke(&Path::line(p, self.to_screen(size, centre)), Stroke::default().with_width(1.0).with_color(Color { a: 0.18, ..pl.color }));
            f.fill(&Path::circle(p, 12.0), pl.color);
            f.stroke(&Path::circle(p, 12.0), Stroke::default().with_width(1.5).with_color(Color::WHITE));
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
        label(&mut f, format!("three-mic tree · {:.1} m wide", room.tree_width), Point::new(c.x, l.y + 12.0), pal.accent, 11.0, true);
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, state: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.drag.is_some() {
            return mouse::Interaction::Grabbing;
        }
        match cursor.position_in(bounds).and_then(|p| self.hit(bounds.size(), p)) {
            Some(_) => mouse::Interaction::Grab,
            None => mouse::Interaction::default(),
        }
    }
}
