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
        self.cancel_selection_drag();
        let before = self.scene.clone();
        if !self.scene.remove_shape(id) {
            return false;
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
