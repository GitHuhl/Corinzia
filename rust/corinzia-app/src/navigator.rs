//! The navigator: the whole score in miniature (every page, or the
//! panorama's strip), with the part of it on screen outlined. A press or a
//! drag in it moves the view there, so a change of view or part never
//! leaves one lost.

use corinzia_layout::display::DisplayList;
use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Geometry, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector};

/// The miniature's width in the window (pixels); its height follows the
/// score's shape, within these bounds.
pub const WIDTH: f32 = 220.0;
pub const HEIGHT: (f32, f32) = (60.0, 260.0);

/// Room between pages in the miniature (pixels).
const GAP: f32 = 4.0;

/// The miniature's layout: the scale (pixels per staff space) and each
/// page's top left in it. Pages are laid out in rows, as many columns as
/// make them largest within [`WIDTH`] by the most [`HEIGHT`]; a panorama is
/// its one long page.
pub fn layout(pages: &[DisplayList]) -> (f32, Vec<Point>, f32) {
    let n = pages.len().max(1);
    let pw = pages.iter().map(|p| p.width).fold(1.0f32, f32::max);
    let ph = pages.iter().map(|p| p.height).fold(1.0f32, f32::max);
    let mut best = (0.0f32, 1usize);
    for cols in 1..=n {
        let rows = n.div_ceil(cols);
        let k = ((WIDTH - GAP * (cols - 1) as f32) / (cols as f32 * pw)).min((HEIGHT.1 - GAP * (rows - 1) as f32) / (rows as f32 * ph));
        if k > best.0 {
            best = (k, cols);
        }
    }
    let (k, cols) = best;
    let rows = n.div_ceil(cols);
    let used = cols as f32 * pw * k + GAP * (cols - 1) as f32;
    let left = (WIDTH - used) / 2.0;
    let at = (0..pages.len()).map(|i| Point::new(left + (i % cols) as f32 * (pw * k + GAP), (i / cols) as f32 * (ph * k + GAP))).collect();
    let height = (rows as f32 * ph * k + GAP * (rows - 1) as f32).max(HEIGHT.0);
    (k, at, height)
}

/// The miniature's height.
pub fn height(pages: &[DisplayList]) -> f32 {
    layout(pages).2
}

pub struct Map<'a> {
    pub pages: &'a [DisplayList],
    /// Each page's top left on the desk (staff spaces).
    pub origins: Vec<Vector>,
    /// The part of the desk on screen (staff spaces).
    pub seen: Rectangle,
    /// The pages and staves (drawn again only when the engraving changes).
    pub cache: &'a canvas::Cache,
    /// Half strength while the pointer is away.
    pub alpha: f32,
}

impl Map<'_> {
    /// The desk point under a point in the miniature: on the page there
    /// (else the nearest page's nearest edge).
    fn to_desk(&self, p: Point) -> Option<Point> {
        let (k, at, _) = layout(self.pages);
        let dist = |i: usize| {
            let r = Rectangle::new(at[i], Size::new(self.pages[i].width * k, self.pages[i].height * k));
            let dx = (r.x - p.x).max(p.x - (r.x + r.width)).max(0.0);
            let dy = (r.y - p.y).max(p.y - (r.y + r.height)).max(0.0);
            dx * dx + dy * dy
        };
        let i = (0..self.pages.len()).min_by(|&a, &b| dist(a).total_cmp(&dist(b)))?;
        let pg = &self.pages[i];
        let local = Point::new(((p.x - at[i].x) / k).clamp(0.0, pg.width), ((p.y - at[i].y) / k).clamp(0.0, pg.height));
        Some(Point::new(self.origins[i].x + local.x, self.origins[i].y + local.y))
    }
}

#[derive(Default)]
pub struct State {
    dragging: bool,
}

impl canvas::Program<Point> for Map<'_> {
    type State = State;

    fn update(&self, state: &mut State, event: &Event, bounds: Rectangle, cursor: mouse::Cursor) -> Option<canvas::Action<Point>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let p = cursor.position_in(bounds)?;
                state.dragging = true;
                Some(canvas::Action::publish(self.to_desk(p)?).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if state.dragging => {
                // Kept going outside the miniature: clamped to its edge.
                let p = cursor.position()?;
                let local = Point::new((p.x - bounds.x).clamp(0.0, bounds.width), (p.y - bounds.y).clamp(0.0, bounds.height));
                Some(canvas::Action::publish(self.to_desk(local)?).and_capture())
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.dragging => {
                state.dragging = false;
                Some(canvas::Action::capture())
            }
            _ => None,
        }
    }

    fn draw(&self, _state: &State, renderer: &Renderer, _theme: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let (k, at, _) = layout(self.pages);
        let alpha = self.alpha;
        let pages = self.cache.draw(renderer, bounds.size(), |f: &mut Frame| {
            for (p, at) in self.pages.iter().zip(&at) {
                f.fill_rectangle(*at, Size::new(p.width * k, p.height * k), Color::WHITE);
                for st in &p.staves {
                    let lines = if st.single { 1 } else { 5 };
                    let (x0, x1) = (at.x + st.left * k, at.x + st.right * k);
                    if st.space * k >= 1.6 {
                        for i in 0..lines {
                            let y = at.y + (st.top + if st.single { 2.0 * st.space } else { i as f32 * st.space }) * k;
                            f.stroke(&Path::line(Point::new(x0, y), Point::new(x1, y)), Stroke::default().with_width(0.6).with_color(Color::from_rgb(0.55, 0.55, 0.55)));
                        }
                    } else {
                        // Too small for lines: the staff as a grey band.
                        let h = if st.single { 1.0 } else { (4.0 * st.space * k).max(1.0) };
                        f.fill_rectangle(Point::new(x0, at.y + st.top * k), Size::new(x1 - x0, h), Color::from_rgb(0.7, 0.7, 0.7));
                    }
                }
            }
        });
        // What is on screen, outlined in the accent on each page it shows.
        let mut over = Frame::new(renderer, bounds.size());
        let accent = crate::theme::palette().accent;
        for ((p, o), at) in self.pages.iter().zip(&self.origins).zip(&at) {
            let page = Rectangle::new(Point::new(o.x, o.y), Size::new(p.width, p.height));
            if let Some(r) = page.intersection(&self.seen) {
                let r = Path::rectangle(Point::new(at.x + (r.x - o.x) * k, at.y + (r.y - o.y) * k), Size::new(r.width * k, r.height * k));
                over.fill(&r, Color { a: 0.15, ..accent });
                over.stroke(&r, Stroke::default().with_width(1.5).with_color(accent));
            }
        }
        if alpha < 1.0 {
            // Faded: a veil of the card's colour over the miniature.
            let veil = crate::theme::palette().surface;
            over.fill_rectangle(Point::ORIGIN, bounds.size(), Color { a: 1.0 - alpha, ..veil });
        }
        vec![pages, over.into_geometry()]
    }

    fn mouse_interaction(&self, state: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}
