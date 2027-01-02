//! Whole-object eraser commands shared by desktop and headless callers.
use super::Engine;
use drawcraft_scene::Point;
use std::collections::HashSet;

impl Engine {
    /// Direct headless deletion removes the topmost selected object.
    pub fn erase_at(&mut self, point: Point) -> bool {
        if !point.is_finite() {
            return false;
        }
        self.cancel_selection_drag();
        let Some(shape) = self.session.scene.shape_at(point) else {
            return false;
        };
        let before = self.session.scene.clone();
        if !self.session.scene.remove_shape(shape.id) {
            return false;
        }
        self.session.record(before);
        // Direct deletion cannot leave a stale ID inside the temporary selection.
        if self.tools.multi_selected.contains(&shape.id) {
            self.clear_multi_selection();
        }
        if self.tools.selected == Some(shape.id) {
            self.tools.selected = None;
        }
        self.session.revision = self.session.revision.wrapping_add(1);
        true
    }

    /// Read the marked objects for visual fading without cloning scene content.
    pub fn erase_marks(&self) -> &HashSet<u64> {
        &self.tools.erase_marks
    }

    /// The document is unchanged until release. Reuse content pixels at the
    /// starting revision while visual marks advance the ordinary render revision.
    pub fn erase_preview_revision(&self) -> Option<u64> {
        self.tools.erase_start_revision
    }

    /// Begin a reversible stroke: the object remains alive, but its visual opacity changes.
    pub fn begin_erase(&mut self, point: Point) {
        self.cancel_erase();
        if !point.is_finite() {
            return;
        }
        self.cancel_shape();
        self.clear_selection();
        self.tools.erase_start_revision = Some(self.session.revision);
        self.tools.erase_anchor = Some(point);
        if self.mark_erase(point) {
            self.session.revision = self.session.revision.wrapping_add(1);
        }
    }

    /// Fill gaps between mouse events without deleting objects until release.
    pub fn erase_to(&mut self, point: Point) {
        if !point.is_finite() || self.tools.erase_start_revision.is_none() {
            return;
        }
        let Some(start) = self.tools.erase_anchor.replace(point) else {
            if self.mark_erase(point) {
                self.session.revision = self.session.revision.wrapping_add(1);
            }
            return;
        };
        if start == point {
            return;
        }
        // World-space steps grew to 10 screen points at 500% zoom and
        // skipped narrow visible objects. Keep the original 2pt sample
        // spacing in screen coordinates, with the same bounded work budget.
        let spacing = self.tools.selection_metrics.world_size(2.);
        let steps = (start.distance(point) / spacing).ceil().clamp(1., 4096.) as usize;
        let mut changed = false;
        for step in 1..=steps {
            if self.tools.erase_marks.len() == self.session.scene.shapes().len() {
                break;
            }
            changed |= self.mark_erase(start.lerp(point, step as f64 / steps as f64));
        }
        // Only a newly marked object changes the raster layer.
        if changed {
            self.session.revision = self.session.revision.wrapping_add(1);
        }
    }

    /// Read the previous accepted erase point so the desktop can reject a
    /// hidden sweep before the shared engine interpolates through a panel.
    pub fn erase_anchor(&self) -> Option<Point> {
        self.tools.erase_anchor
    }

    /// Avoid drawing a synthetic eraser path across floating controls.
    pub fn pause_erase(&mut self) {
        self.tools.erase_anchor = None;
    }

    /// Release commits every marked object in one gesture.
    pub fn finish_erase(&mut self) {
        self.tools.erase_start_revision = None;
        self.tools.erase_anchor = None;
        if self.tools.erase_marks.is_empty() {
            return;
        }
        // A sweep is a single document action, even if it crosses many objects.
        let before = self.session.scene.clone();
        for id in self.tools.erase_marks.drain() {
            self.session.scene.remove_shape(id);
            if self.tools.selected == Some(id) {
                self.tools.selected = None;
            }
        }
        self.session.record(before);
        self.session.revision = self.session.revision.wrapping_add(1);
    }

    /// Escape, tool change or loss of focus restores all faded objects.
    pub fn cancel_erase(&mut self) {
        self.tools.erase_start_revision = None;
        self.tools.erase_anchor = None;
        if !self.tools.erase_marks.is_empty() {
            self.tools.erase_marks.clear();
            self.session.revision = self.session.revision.wrapping_add(1);
        }
    }

    /// The exact same selection test determines which object is faded and removed.
    fn mark_erase(&mut self, point: Point) -> bool {
        // Match the shared topmost hit test at the current camera zoom;
        // the previous default-world hit radius diverged from screen selection.
        self.shape_at(point)
            .is_some_and(|shape| self.tools.erase_marks.insert(shape.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::{ImageAsset, Rect, ShapeKind};

    /// A sweep erases selected objects without touching distant artwork; one click removes only the topmost.
    #[test]
    fn whole_object_erase_click_and_fast_sweep() {
        let mut engine = Engine::default();
        for x in [20., 60., 100.] {
            engine.begin_shape(ShapeKind::Rectangle, Point::new(x, 20.));
            engine.update_shape(Point::new(x + 10., 40.));
            engine.finish_shape();
        }
        engine.begin_shape(ShapeKind::Rectangle, Point::new(20., 20.));
        engine.update_shape(Point::new(30., 40.));
        let top = engine.finish_shape().unwrap();
        assert!(engine.erase_at(Point::new(25., 30.)));
        assert!(
            engine
                .scene()
                .shapes()
                .iter()
                .all(|shape| shape.id != top.id)
        );
        assert_eq!(engine.scene().shapes().len(), 3);
        engine.begin_erase(Point::new(10., 30.));
        engine.erase_to(Point::new(85., 30.));
        assert_eq!(engine.scene().shapes().len(), 3);
        assert_eq!(engine.erase_marks().len(), 2);
        engine.finish_erase();
        assert_eq!(engine.scene().shapes().len(), 1);
        assert_eq!(engine.scene().shapes()[0].bounds.x0, 100.);
        let revision = engine.revision();
        engine.erase_to(Point::new(105., 30.));
        assert_eq!(engine.revision(), revision);
        engine.begin_erase(Point::new(105., 30.));
        assert_eq!(engine.erase_marks().len(), 1);
        engine.cancel_erase();
        assert_eq!(engine.scene().shapes().len(), 1);
        assert!(engine.erase_marks().is_empty());
    }

    /// Eraser stroke tolerance and sampling should remain in logical screen
    /// points instead of growing or shrinking with world zoom.
    #[test]
    fn eraser_uses_screen_scale_for_hit_and_sweep_samples() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Line, Point::new(20., 20.));
        engine.update_shape(Point::new(100., 20.));
        let stroke = engine.finish_shape().unwrap();
        engine.set_selection_zoom(5.);
        engine.begin_erase(Point::new(50., 22.));
        let far_hit = engine.erase_marks().contains(&stroke.id);
        engine.cancel_erase();
        engine.set_selection_zoom(0.5);
        engine.begin_erase(Point::new(50., 28.));
        let near_hit = engine.erase_marks().contains(&stroke.id);
        engine.cancel_erase();

        engine.begin_shape(ShapeKind::Rectangle, Point::new(1.1, 100.));
        engine.update_shape(Point::new(1.9, 110.));
        let thin = engine.finish_shape().unwrap();
        engine.set_selection_zoom(5.);
        // This four-screen-point-wide rectangle lies between the old two-world-point samples.
        engine.begin_erase(Point::new(0., 105.));
        engine.erase_to(Point::new(10., 105.));
        let thin_hit = engine.erase_marks().contains(&thin.id);
        engine.cancel_erase();
        assert_eq!(
            (far_hit, near_hit, thin_hit),
            (false, true, true),
            "far 10pt stroke, near 4pt stroke, four-point thin rectangle sweep"
        );
    }

    /// Erasing payload-bearing objects releases their scene-owned data and selection.
    #[test]
    fn erase_content_and_freehand() {
        let mut engine = Engine::default();
        let text = engine
            .add_text("hello".into(), Rect::new(20., 20., 60., 40.))
            .unwrap();
        let table = engine
            .add_table(2, 2, Rect::new(80., 80., 240., 150.))
            .unwrap();
        let image = engine
            .add_image(
                ImageAsset::from_rgba(1, 1, vec![0, 0, 0, 255]).unwrap(),
                Rect::new(260., 20., 300., 60.),
            )
            .unwrap();
        engine.begin_shape(ShapeKind::Pen, Point::new(350., 20.));
        engine.update_shape(Point::new(390., 40.));
        let pen = engine.finish_shape().unwrap();
        for point in [
            text.bounds.center(),
            table.bounds.center(),
            image.bounds.center(),
            Point::new(370., 30.),
        ] {
            assert!(engine.erase_at(point));
        }
        assert!(engine.scene().shapes().is_empty());
        assert!(engine.scene().text(text.id).is_none());
        assert!(engine.scene().image(image.id).is_none());
        assert!(engine.scene().table(table.id).is_none());
        assert_eq!(engine.scene().pen_points(pen).count(), 0);
        assert!(engine.selected().is_none());
    }
}
