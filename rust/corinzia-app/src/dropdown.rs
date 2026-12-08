//! A menu anchored to a button: the button takes its own small room in a
//! bar, and its menu opens just under it, over everything, as wide as its
//! entries need (a pick list's menu is only ever as wide as its button).
//! A press anywhere outside the menu and the button closes it.

use iced::advanced::widget::{tree, Tree};
use iced::advanced::{layout, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::{mouse, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

pub struct Anchored<'a, Message> {
    base: Element<'a, Message>,
    /// The menu while open; an empty space while closed (so the widget
    /// tree keeps its shape).
    menu: Element<'a, Message>,
    open: bool,
    on_close: Message,
}

/// `base` (the button), with `menu` under it while `open`; `on_close` is
/// sent by a press outside both.
pub fn anchored<'a, Message: Clone + 'a>(base: impl Into<Element<'a, Message>>, menu: Option<Element<'a, Message>>, on_close: Message) -> Anchored<'a, Message> {
    let open = menu.is_some();
    Anchored { base: base.into(), menu: menu.unwrap_or_else(|| iced::widget::Space::new().into()), open, on_close }
}

impl<'a, Message: Clone + 'a> Widget<Message, Theme, Renderer> for Anchored<'a, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.base), Tree::new(&self.menu)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.base, &self.menu]);
    }

    fn size(&self) -> Size<Length> {
        self.base.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.base.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn update(&mut self, tree: &mut Tree, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>, viewport: &Rectangle) {
        self.base.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        self.base.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.base.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(&'b mut self, tree: &'b mut Tree, layout: Layout<'b>, renderer: &Renderer, viewport: &Rectangle, offset: Vector) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let anchor = layout.bounds() + offset;
        let (base_tree, menu_tree) = tree.children.split_at_mut(1);
        if !self.open {
            return self.base.as_widget_mut().overlay(&mut base_tree[0], layout, renderer, viewport, offset);
        }
        Some(overlay::Element::new(Box::new(Menu { menu: &mut self.menu, tree: &mut menu_tree[0], anchor, on_close: self.on_close.clone() })))
    }
}

impl<'a, Message: Clone + 'a> From<Anchored<'a, Message>> for Element<'a, Message> {
    fn from(a: Anchored<'a, Message>) -> Self {
        Element::new(a)
    }
}

struct Menu<'a, 'b, Message> {
    menu: &'a mut Element<'b, Message>,
    tree: &'a mut Tree,
    /// The button's bounds in the window.
    anchor: Rectangle,
    on_close: Message,
}

impl<Message: Clone> overlay::Overlay<Message, Theme, Renderer> for Menu<'_, '_, Message> {
    fn layout(&mut self, renderer: &Renderer, bounds: Size) -> layout::Node {
        // Under the button, its left edge with the button's; moved left if
        // it would run off the window, and no taller than the room below.
        let below = self.anchor.y + self.anchor.height + 2.0;
        let limits = layout::Limits::new(Size::ZERO, Size::new(bounds.width, (bounds.height - below).max(0.0)));
        let node = self.menu.as_widget_mut().layout(self.tree, renderer, &limits);
        let x = self.anchor.x.min(bounds.width - node.size().width).max(0.0);
        node.move_to(Point::new(x, below))
    }

    fn update(&mut self, event: &Event, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, Message>) {
        if let Event::Mouse(mouse::Event::ButtonPressed(_)) = event {
            // Outside the menu and its button (the button toggles it itself).
            if !cursor.is_over(layout.bounds()) && !cursor.is_over(self.anchor) {
                shell.publish(self.on_close.clone());
                return;
            }
        }
        self.menu.as_widget_mut().update(self.tree, event, layout, cursor, renderer, clipboard, shell, &layout.bounds());
    }

    fn draw(&self, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor) {
        self.menu.as_widget().draw(self.tree, renderer, theme, style, layout, cursor, &layout.bounds());
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &Renderer) -> mouse::Interaction {
        self.menu.as_widget().mouse_interaction(self.tree, layout, cursor, &layout.bounds(), renderer)
    }
}
