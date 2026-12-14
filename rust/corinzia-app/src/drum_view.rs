//! The Drum Room tab's floor plan: the room the drum kits are recorded in,
//! the kit (its drums and cymbals drawn where a kit has them) and the
//! microphones around it. Drag the kit (its microphones come with it) or a
//! microphone to move it; the sound follows when it is let go.

use corinzia_model::DrumRoom;
use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Geometry, Path, Stroke, Text};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

/// What the plan reports: the kit or a microphone (its index) moved there
/// (metres).
#[derive(Debug, Clone)]
pub enum DrumEvent {
    Kit { x: f64, y: f64 },
    Mic { k: usize, x: f64, y: f64 },
}

/// A kit's pieces, from its middle (metres; the drummer behind, at −y)
/// with their radius and whether they are cymbals.
const PIECES: [(&str, f64, f64, f64, bool); 7] = [
    ("Kick", 0.0, 0.25, 0.28, false),
    ("Snare", -0.25, 0.05, 0.18, false),
    ("Hi-hat", -0.5, -0.05, 0.18, true),
    ("Tom", 0.12, 0.12, 0.15, false),
    ("Floor tom", 0.5, 0.0, 0.21, false),
    ("Crash", -0.45, 0.35, 0.24, true),
    ("Ride", 0.5, 0.35, 0.27, true),
];

pub struct Plan<'a> {
    pub room: &'a DrumRoom,
}

#[derive(Default)]
pub struct State {
    drag: Option<Drag>,
}

/// A drag: of the kit (`mic` none) or a microphone, from where it was
/// pressed to where it is now (metres).
#[derive(Clone)]
struct Drag {
    mic: Option<usize>,
    from: (f64, f64),
    to: (f64, f64),
}

/// Pixels per metre and the floor's top left, fitting the room into `size`.
fn fit(room: &DrumRoom, size: Size) -> (f32, Point) {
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
        (((p.x - o.x) / k) as f64, ((p.y - o.y) / k) as f64)
    }
    fn hit_mic(&self, size: Size, p: Point) -> Option<usize> {
        self.room.mics.iter().rposition(|m| self.to_screen(size, (m.x, m.y)).distance(p) < 9.0)
    }
    fn hit_kit(&self, size: Size, p: Point) -> bool {
        let (k, _) = fit(self.room, size);
        self.to_screen(size, self.room.kit).distance(p) < (0.8 * k).max(14.0)
    }
    /// How far a drag moves things, kept on the floor.
    fn shift(&self, d: &Drag) -> (f64, f64) {
        (d.to.0 - d.from.0, d.to.1 - d.from.1)
    }
}

impl canvas::Program<DrumEvent> for Plan<'_> {
    type State = State;

    fn update(&self, state: &mut State, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<DrumEvent>> {
        let size = bounds.size();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(bounds)?;
                let at = self.to_room(size, p);
                let mic = self.hit_mic(size, p);
                if mic.is_none() && !self.hit_kit(size, p) {
                    return None;
                }
                state.drag = Some(Drag { mic, from: at, to: at });
                Some(canvas::Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.drag.is_some() => {
                let p = cursor.position_in(bounds).or_else(|| cursor.position().map(|q| Point::new(q.x - bounds.x, q.y - bounds.y)))?;
                let to = self.to_room(size, p);
                if let Some(d) = &mut state.drag {
                    d.to = to;
                }
                Some(canvas::Action::request_redraw().and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let d = state.drag.take()?;
                if d.from == d.to {
                    return Some(canvas::Action::request_redraw().and_capture());
                }
                let (dx, dy) = self.shift(&d);
                let event = match d.mic {
                    Some(k) => {
                        let m = &self.room.mics[k];
                        DrumEvent::Mic { k, x: (m.x + dx).clamp(0.3, self.room.width - 0.3), y: (m.y + dy).clamp(0.3, self.room.depth - 0.3) }
                    }
                    None => DrumEvent::Kit { x: (self.room.kit.0 + dx).clamp(0.6, self.room.width - 0.6), y: (self.room.kit.1 + dy).clamp(0.6, self.room.depth - 0.6) },
                };
                Some(canvas::Action::publish(event).and_capture())
            }
            _ => None,
        }
    }

    fn draw(&self, state: &State, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let pal = crate::theme::palette();
        let size = bounds.size();
        let mut f = Frame::new(renderer, size);
        f.fill_rectangle(Point::ORIGIN, size, pal.base);
        let (k, o) = fit(self.room, size);
        let floor = Size::new(self.room.width as f32 * k, self.room.depth as f32 * k);
        f.fill_rectangle(o, floor, pal.surface);
        // A metre grid.
        let grid = Color { a: 0.35, ..pal.line };
        for i in (1..).take_while(|i| (*i as f64) < self.room.width) {
            let x = o.x + i as f32 * k;
            f.stroke(&Path::line(Point::new(x, o.y), Point::new(x, o.y + floor.height)), Stroke::default().with_width(1.0).with_color(grid));
        }
        for i in (1..).take_while(|i| (*i as f64) < self.room.depth) {
            let y = o.y + i as f32 * k;
            f.stroke(&Path::line(Point::new(o.x, y), Point::new(o.x + floor.width, y)), Stroke::default().with_width(1.0).with_color(grid));
        }
        f.stroke(&Path::rectangle(o, floor), Stroke::default().with_width(2.0).with_color(pal.dim));
        let label = |f: &mut Frame, s: String, at: Point, color: Color, size: f32| {
            f.fill_text(Text { content: s, position: at, color, size: iced::Pixels(size), align_x: iced::alignment::Horizontal::Center.into(), align_y: iced::alignment::Vertical::Top, ..Text::default() });
        };
        label(&mut f, format!("{:.1} m × {:.1} m, {:.1} m high · grid 1 m", self.room.width, self.room.depth, self.room.height), Point::new(o.x + floor.width / 2.0, o.y - 26.0), pal.dim, 12.0);
        // The kit, where it is going while dragged (its microphones with it).
        let (kdx, kdy) = match &state.drag {
            Some(d) if d.mic.is_none() => self.shift(d),
            _ => (0.0, 0.0),
        };
        let kit = (self.room.kit.0 + kdx, self.room.kit.1 + kdy);
        for (name, dx, dy, r, cymbal) in PIECES {
            let p = self.to_screen(size, (kit.0 + dx, kit.1 + dy));
            let circle = Path::circle(p, r as f32 * k);
            if cymbal {
                f.fill(&circle, Color { a: 0.35, ..Color::from_rgb(0.85, 0.7, 0.25) });
                f.stroke(&circle, Stroke::default().with_width(1.0).with_color(Color::from_rgb(0.7, 0.55, 0.15)));
            } else {
                f.fill(&circle, pal.raised);
                f.stroke(&circle, Stroke::default().with_width(1.5).with_color(pal.text));
            }
            if k > 60.0 {
                label(&mut f, name.into(), Point::new(p.x, p.y - 5.0), pal.dim, 10.0);
            }
        }
        // The drummer's stool.
        let stool = self.to_screen(size, (kit.0, kit.1 - 0.45));
        f.fill(&Path::circle(stool, (0.17 * k).max(4.0)), pal.dim);
        label(&mut f, "drummer".into(), Point::new(stool.x, stool.y - (0.17 * k).max(4.0) - 14.0), pal.dim, 11.0);
        // The microphones: a dot, a line where each points (a figure-8 both
        // ways), its name.
        for (i, m) in self.room.mics.iter().enumerate() {
            let (dx, dy) = match &state.drag {
                Some(d) if d.mic == Some(i) => self.shift(d),
                Some(d) if d.mic.is_none() => (kdx, kdy),
                _ => (0.0, 0.0),
            };
            let p = self.to_screen(size, (m.x + dx, m.y + dy));
            let dir = Vector::new(m.aim.sin() as f32, -(m.aim.cos() as f32)) * 14.0;
            let ink = Stroke::default().with_width(2.0).with_color(pal.accent);
            f.stroke(&Path::line(p, p + dir), ink);
            if m.pattern < 0.15 {
                f.stroke(&Path::line(p, p - dir), ink);
            }
            f.fill(&Path::circle(p, 4.5), if m.pattern > 0.85 { pal.accent } else { pal.text });
            label(&mut f, m.name.clone(), Point::new(p.x, p.y + 7.0), pal.accent, 10.0);
        }
        vec![f.into_geometry()]
    }

    fn mouse_interaction(&self, state: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.drag.is_some() {
            return mouse::Interaction::Grabbing;
        }
        match cursor.position_in(bounds) {
            Some(p) if self.hit_mic(bounds.size(), p).is_some() || self.hit_kit(bounds.size(), p) => mouse::Interaction::Grab,
            _ => mouse::Interaction::default(),
        }
    }
}
