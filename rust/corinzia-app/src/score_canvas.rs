//! The score's canvas: iced's canvas widget for everything but drawing,
//! which it does in layers so the pages (the expensive part: every glyph
//! and line tessellated) are drawn once and then only placed. Panning
//! moves them and zooming scales them by a transformation, instead of
//! drawing them again on every step (see `ScoreView::layers`).
//!
//! The delegation follows iced's `Canvas` widget (iced_widget 0.14,
//! `src/canvas.rs`; MIT License, Copyright 2019 Héctor Ramón, iced
//! contributors).
//!
//! The arrange view is drawn the same way (`ArrangeCanvas`): its lanes are
//! drawn once and moved as it scrolls.

use crate::score_view::{ScoreView, ViewEvent};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{self, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::widget::canvas::{self, Canvas};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

pub struct ScoreCanvas<'a> {
    /// iced's canvas, for layout, events and the pointer.
    inner: Canvas<ScoreView<'a>, ViewEvent>,
    /// The same view, for drawing in layers.
    view: ScoreView<'a>,
}

impl<'a> ScoreCanvas<'a> {
    pub fn new(view: ScoreView<'a>) -> Self {
        ScoreCanvas { inner: Canvas::new(view.clone()).width(Length::Fill).height(Length::Fill), view }
    }
}

impl Widget<ViewEvent, Theme, Renderer> for ScoreCanvas<'_> {
    fn tag(&self) -> widget::tree::Tag {
        <Canvas<ScoreView<'_>, ViewEvent> as Widget<ViewEvent, Theme, Renderer>>::tag(&self.inner)
    }
    fn state(&self) -> widget::tree::State {
        <Canvas<ScoreView<'_>, ViewEvent> as Widget<ViewEvent, Theme, Renderer>>::state(&self.inner)
    }
    fn size(&self) -> Size<Length> {
        <Canvas<ScoreView<'_>, ViewEvent> as Widget<ViewEvent, Theme, Renderer>>::size(&self.inner)
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.inner.layout(tree, renderer, limits)
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, ViewEvent>, viewport: &Rectangle) {
        self.inner.update(tree, event, layout, cursor, renderer, clipboard, shell, viewport)
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.inner.mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle) {
        use iced::advanced::graphics::geometry::Renderer as _;
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return;
        }
        let state = tree.state.downcast_ref::<<ScoreView<'_> as canvas::Program<ViewEvent>>::State>();
        let layers = self.view.layers(state, renderer, theme, bounds, cursor);
        // Clipped to the canvas: the pages' drawing is larger than it.
        renderer.with_layer(bounds, |renderer| {
            renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
                for g in layers.below {
                    renderer.draw_geometry(g);
                }
                renderer.with_transformation(layers.transform, |renderer| {
                    for g in layers.content {
                        renderer.draw_geometry(g);
                    }
                });
                if let Some((g, t)) = layers.header {
                    renderer.with_transformation(t, |renderer| renderer.draw_geometry(g));
                }
                for g in layers.above {
                    renderer.draw_geometry(g);
                }
            });
        });
    }
}

impl<'a> From<ScoreCanvas<'a>> for Element<'a, ViewEvent> {
    fn from(c: ScoreCanvas<'a>) -> Self {
        Element::new(c)
    }
}

use crate::arrange::{ArrangeEvent, ArrangeView};

pub struct ArrangeCanvas<'a> {
    inner: Canvas<ArrangeView<'a>, ArrangeEvent>,
    view: ArrangeView<'a>,
}

impl<'a> ArrangeCanvas<'a> {
    pub fn new(view: ArrangeView<'a>) -> Self {
        ArrangeCanvas { inner: Canvas::new(view.clone()).width(Length::Fill).height(Length::Fill), view }
    }
}

impl Widget<ArrangeEvent, Theme, Renderer> for ArrangeCanvas<'_> {
    fn tag(&self) -> widget::tree::Tag {
        <Canvas<ArrangeView<'_>, ArrangeEvent> as Widget<ArrangeEvent, Theme, Renderer>>::tag(&self.inner)
    }
    fn state(&self) -> widget::tree::State {
        <Canvas<ArrangeView<'_>, ArrangeEvent> as Widget<ArrangeEvent, Theme, Renderer>>::state(&self.inner)
    }
    fn size(&self) -> Size<Length> {
        <Canvas<ArrangeView<'_>, ArrangeEvent> as Widget<ArrangeEvent, Theme, Renderer>>::size(&self.inner)
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.inner.layout(tree, renderer, limits)
    }
    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, ArrangeEvent>, viewport: &Rectangle) {
        self.inner.update(tree, event, layout, cursor, renderer, clipboard, shell, viewport)
    }
    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.inner.mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle) {
        use iced::advanced::graphics::geometry::Renderer as _;
        let bounds = layout.bounds();
        if bounds.width < 1.0 || bounds.height < 1.0 {
            return;
        }
        let state = tree.state.downcast_ref::<<ArrangeView<'_> as canvas::Program<ArrangeEvent>>::State>();
        let layers = self.view.layers(state, renderer, theme, bounds, cursor);
        renderer.with_layer(bounds, |renderer| {
            renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
                // The lanes, moved by the scroll since they were drawn.
                renderer.with_translation(Vector::new(layers.shift, 0.0), |renderer| {
                    for g in layers.body {
                        renderer.draw_geometry(g);
                    }
                });
            });
            // The headers in a layer of their own: within one layer the
            // renderer draws all shapes first and all text after them, so
            // the lanes' text (clip names, bar numbers) would show through.
            renderer.with_layer(bounds, |renderer| {
                renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
                    for g in layers.fixed {
                        renderer.draw_geometry(g);
                    }
                    for g in layers.above {
                        renderer.draw_geometry(g);
                    }
                });
            });
        });
    }
}

impl<'a> From<ArrangeCanvas<'a>> for Element<'a, ArrangeEvent> {
    fn from(c: ArrangeCanvas<'a>) -> Self {
        Element::new(c)
    }
}
