//! Reusable selection snapshots and undoable insertion through the shared engine.
use super::Engine;
use drawcraft_scene::{Point, Scene};

impl Engine {
    /// Capture the currently selected object or complete temporary/persistent group.
    pub fn selected_fragment(&self) -> Result<Scene, String> {
        let ids = if self.tools.multi_selected.is_empty() {
            self.tools.selected.iter().copied().collect::<Vec<_>>()
        } else {
            self.tools.multi_selected.clone()
        };
        self.session.scene.fragment(&ids)
    }

    /// The context action applies only to a selected object or its collective selection box.
    pub fn library_selection_contains(&self, point: Point) -> bool {
        if let Some(bounds) = self.multi_selection_box() {
            return bounds.contains(point);
        }
        self.tools
            .selected
            .is_some_and(|id| self.shape_at(point).is_some_and(|shape| shape.id == id))
    }

    /// Insert editable copies as one history entry and select the new set.
    pub fn insert_fragment(&mut self, fragment: &Scene, center: Point) -> Result<(), String> {
        self.cancel_shape();
        self.cancel_selection_drag();
        self.cancel_erase();
        let before = self.session.scene.clone();
        let ids = self.session.scene.append_fragment(fragment, center)?;
        self.clear_selection();
        if ids.len() == 1 {
            self.tools.selected = Some(ids[0]);
        } else {
            self.tools.multi_selected = ids;
        }
        self.session.record(before);
        self.session.revision = self.session.revision.wrapping_add(1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::{Rect, ShapeKind};
    #[test]
    fn insert_copies_is_one_undoable_edit() {
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Circle, Rect::new(0., 0., 50., 50.))
            .unwrap();
        let mut engine = Engine::default();
        engine.open_scene(scene.clone()).unwrap();
        engine
            .insert_fragment(&scene, Point::new(200., 200.))
            .unwrap();
        assert_eq!(engine.scene().shapes().len(), 2);
        assert!(engine.undo());
        assert_eq!(engine.scene(), &scene);
        assert!(engine.redo());
        assert_eq!(engine.scene().shapes().len(), 2);
    }
}
