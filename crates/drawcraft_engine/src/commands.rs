//! Direct object-ID editing for headless callers. Scene geometry and history remain shared.
use super::Engine;
use drawcraft_scene::{Point, Rect, ShapeKind};

impl Engine {
    /// Move an object (or its complete persistent group) by a world-coordinate delta.
    pub fn move_object(&mut self, id: u64, dx: f64, dy: f64) -> Result<(), String> {
        self.cancel_selection_drag();
        let target = self
            .scene
            .shapes()
            .iter()
            .find(|s| s.id == id)
            .ok_or("Unknown object ID")?;
        let members = self
            .scene
            .group_of(id)
            .map_or_else(|| vec![target.id], |g| g.to_vec());
        let delta = Point::new(dx, dy) - Point::ORIGIN;
        // Validate the entire move before applying it, so overflow cannot move only part of a group.
        let targets: Vec<_> = self
            .scene
            .shapes()
            .iter()
            .filter(|s| members.contains(&s.id))
            .map(|s| (s.id, s.bounds + delta))
            .collect();
        if targets.iter().any(|(_, b)| {
            !b.is_finite()
                || !b.center().is_finite()
                || !b.width().is_finite()
                || !b.height().is_finite()
                || b.width() <= 0.
                || b.height() <= 0.
        }) {
            return Err("Invalid movement".into());
        }
        let before = self.scene.clone();
        for (id, bounds) in targets {
            // Translate bound paths from the original scene, just as the pointer gesture does.
            if self.scene.attachments(id) != [None, None] {
                self.scene.translate_connected(&before, id, delta);
            } else {
                self.scene.set_shape_bounds(id, bounds);
            }
        }
        self.finish_direct_edit(before);
        Ok(())
    }

    /// Set area-object dimensions through the scene's shared bounds operation.
    /// Directed paths, tables and text retain their specialized geometry rules.
    pub fn resize_object(&mut self, id: u64, width: f64, height: f64) -> Result<(), String> {
        self.cancel_selection_drag();
        let shape = self
            .scene
            .shapes()
            .iter()
            .find(|s| s.id == id)
            .ok_or("Unknown object ID")?;
        if !matches!(
            shape.kind,
            ShapeKind::Rectangle
                | ShapeKind::Triangle
                | ShapeKind::Circle
                | ShapeKind::Image
                | ShapeKind::Pen
        ) {
            return Err("Resize supports area shapes, images and pen strokes".into());
        }
        if self.scene.group_of(id).is_some() {
            return Err("Ungroup before resizing an individual object".into());
        }
        let bounds = Rect::from_origin_size(shape.bounds.origin(), (width, height));
        if !bounds.is_finite()
            || !bounds.center().is_finite()
            || bounds.width() <= 0.
            || bounds.height() <= 0.
            || !bounds.width().is_finite()
            || !bounds.height().is_finite()
        {
            return Err("Invalid object dimensions".into());
        }
        let before = self.scene.clone();
        self.scene.set_shape_bounds(id, bounds);
        self.finish_direct_edit(before);
        Ok(())
    }

    /// Remove the identified object, independent of stacking order or hit-testing.
    pub fn delete_object(&mut self, id: u64) -> bool {
        self.delete_objects(&[id])
    }

    /// Delete the complete selected set as a single undoable document edit.
    pub fn delete_selection(&mut self) -> bool {
        let ids = if self.multi_selected.is_empty() {
            self.selected.iter().copied().collect::<Vec<_>>()
        } else {
            self.multi_selected.clone()
        };
        self.delete_objects(&ids)
    }

    /// Change the selected objects' stacking by one step, recording only
    /// actual order changes and retaining the selection for repeated actions.
    pub fn step_selection_stacking(&mut self, forward: bool) -> bool {
        self.cancel_selection_drag();
        let ids = if self.multi_selected.is_empty() {
            self.selected.iter().copied().collect::<Vec<_>>()
        } else {
            self.multi_selected.clone()
        };
        if ids.is_empty() {
            return false;
        }
        let before = self.scene.clone();
        if !self.scene.step_stacking(&ids, forward) {
            return false;
        }
        // Order affects the committed canvas and hit testing even when geometry
        // is unchanged; invalidate rendering and record exactly one undo step.
        self.history.record(before, &self.scene);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Both single-object CLI deletion and multi-object desktop deletion share
    /// the same scene cleanup, connector refresh and one history snapshot.
    fn delete_objects(&mut self, ids: &[u64]) -> bool {
        self.cancel_selection_drag();
        if ids.is_empty()
            || !ids
                .iter()
                .all(|id| self.scene.shapes().iter().any(|s| s.id == *id))
        {
            return false;
        }
        let before = self.scene.clone();
        for &id in ids {
            self.scene.remove_shape(id);
        }
        self.clear_selection();
        self.finish_direct_edit(before);
        true
    }

    /// The same persistent group rules apply to explicit IDs and toolbar selections.
    pub fn group_objects(&mut self, ids: &[u64]) -> bool {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        if !self.scene.group_shapes(ids) {
            return false;
        }
        // Group metadata is undoable but leaves every rendered shape unchanged.
        self.history.record(before, &self.scene);
        true
    }

    /// Dissolve the group containing the supplied member, preserving every object.
    pub fn ungroup_object(&mut self, id: u64) -> bool {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        if !self.scene.ungroup(id) {
            return false;
        }
        // Group metadata is undoable but leaves every rendered shape unchanged.
        self.history.record(before, &self.scene);
        true
    }

    /// Direct commands use the normal history and revision tracking.
    fn finish_direct_edit(&mut self, before: drawcraft_scene::Scene) {
        // Resolve every bound endpoint after all direct edits, before history and saving.
        self.scene.refresh_connectors();
        if before != self.scene {
            self.history.record(before, &self.scene);
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod stacking_tests {
    use super::*;

    /// Group members move together one neighbor at a time. History restores
    /// the exact prior stacking, and a boundary click creates no undo entry.
    #[test]
    fn grouped_stacking_steps_preserve_membership_and_history() {
        let mut engine = Engine::default();
        let ids: Vec<_> = (0..5)
            .map(|_| {
                engine
                    .scene
                    .add_shape(ShapeKind::Rectangle, Rect::new(10., 10., 90., 90.))
                    .unwrap()
                    .id
            })
            .collect();
        let [a, b, c, d, e] = ids[..] else {
            panic!("five objects")
        };
        assert!(engine.scene.group_shapes(&[b, c]));
        let original = engine.scene.clone();
        let order = |engine: &Engine| {
            engine
                .scene
                .shapes()
                .iter()
                .map(|s| s.id)
                .collect::<Vec<_>>()
        };
        engine.multi_selected = vec![b, c];
        assert!(engine.step_selection_stacking(true));
        assert_eq!(order(&engine), [a, d, b, c, e]);
        assert_eq!(engine.multi_selected(), &[b, c]);
        assert!(engine.selection_is_group());
        assert!(engine.step_selection_stacking(true));
        assert_eq!(order(&engine), [a, d, e, b, c]);
        assert!(!engine.step_selection_stacking(true));
        assert_eq!(engine.scene.shape_at(Point::new(50., 50.)).unwrap().id, c);
        assert!(engine.undo());
        assert_eq!(order(&engine), [a, d, b, c, e]);
        assert!(engine.undo());
        assert_eq!(engine.scene, original);
        assert!(engine.redo());
        assert_eq!(order(&engine), [a, d, b, c, e]);
        engine.multi_selected = vec![b, c];
        assert!(engine.step_selection_stacking(false));
        assert_eq!(engine.scene, original);
        assert!(engine.scene.validate().is_ok());
    }
}
