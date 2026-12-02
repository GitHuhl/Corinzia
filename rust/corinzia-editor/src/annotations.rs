//! Text boxes on the page (a publisher's notes): added, retyped, moved,
//! resized and deleted. They are only shown and printed; nothing reads
//! them into the music.

use super::*;
use corinzia_model::Annotation;

impl Editor {
    /// The current movement's text box `id`.
    pub fn annotation(&self, id: Id) -> Option<&Annotation> {
        self.movement()?.annotations.iter().find(|a| a.id == id)
    }

    /// Adds a text box on page `page` of the movement with its top left at
    /// (`x`, `y`) (staff spaces); its id.
    pub fn add_annotation(&mut self, page: usize, x: f64, y: f64, text: &str) -> Option<Id> {
        let before = self.snapshot();
        let id = self.project.allocate_id();
        let m = self.project.movements.get_mut(self.movement)?;
        m.annotations.push(Annotation { id, page, x, y, width: 30.0, size: 2.2, text: text.into() });
        self.commit_with(before, "Add text box", true, None);
        Some(id)
    }

    /// Changes text box `id`. Changes under the same `label` one after
    /// another (a drag, typing) are one undo step.
    pub fn edit_annotation(&mut self, id: Id, label: &str, f: impl FnOnce(&mut Annotation)) {
        let before = self.snapshot();
        let Some(a) = self.project.movements.get_mut(self.movement).and_then(|m| m.annotations.iter_mut().find(|a| a.id == id)) else { return };
        let old = a.clone();
        f(a);
        a.width = a.width.max(4.0);
        a.size = a.size.clamp(0.8, 12.0);
        a.x = a.x.max(0.0);
        a.y = a.y.max(0.0);
        if *a != old {
            self.commit_with(before, label, true, Some(id));
        }
    }

    pub fn delete_annotation(&mut self, id: Id) {
        let before = self.snapshot();
        let Some(m) = self.project.movements.get_mut(self.movement) else { return };
        let n = m.annotations.len();
        m.annotations.retain(|a| a.id != id);
        if m.annotations.len() != n {
            self.commit_with(before, "Delete text box", true, None);
        }
    }
}
