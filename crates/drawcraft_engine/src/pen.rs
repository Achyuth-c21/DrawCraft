//! Transient freehand gesture sampling. The scene receives a single stroke on release.

use drawcraft_scene::Point;

/// Capture pointer samples in order, avoiding repeated identical coordinates.
#[derive(Debug)]
pub(super) struct PenDraft {
    points: Vec<Point>,
}

impl PenDraft {
    /// Preserve the first point so even a standalone tap can leave an ink dot.
    pub(super) fn new(point: Point) -> Self {
        Self {
            points: vec![point],
        }
    }

    /// Add a real pointer change; the UI presents it directly without revising the cached scene.
    pub(super) fn sample(&mut self, point: Point) {
        if !point.is_finite() || self.points.last() == Some(&point) {
            return;
        }
        self.points.push(point);
    }

    /// Borrow the live stroke for rendering without cloning.
    pub(super) fn points(&self) -> &[Point] {
        &self.points
    }

    /// Move the stroke into the scene on release.
    pub(super) fn finish(self) -> Vec<Point> {
        self.points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use drawcraft_scene::{ShapeKind, transform};

    /// Keep each sampled point, commit once on release, and discard a canceled draft.
    #[test]
    fn stroke_preview_and_commit() {
        let mut engine = Engine::default();
        let points = [
            Point::new(20., 20.),
            Point::new(20., 60.),
            Point::new(80., 60.),
        ];
        engine.begin_shape(ShapeKind::Pen, points[0]);
        engine.update_shape(points[1]);
        engine.update_shape(points[1]); // Duplicate samples must not create extra points.
        engine.update_shape(points[2]);
        assert_eq!(engine.pen_preview(), Some(points.as_slice()));
        assert!(engine.preview().is_none());
        assert!(engine.scene().shapes().is_empty());
        let stroke = engine.finish_shape().unwrap();
        assert_eq!(stroke.kind, ShapeKind::Pen);
        assert_eq!(
            engine.scene().pen_points(stroke).collect::<Vec<_>>(),
            points
        );
        assert!(engine.pen_preview().is_none());
        assert_eq!(engine.selected(), None); // Pen remains ready for the next stroke.
        engine.begin_shape(ShapeKind::Pen, Point::new(100., 100.));
        engine.update_shape(Point::new(120., 120.));
        engine.cancel_shape();
        assert!(engine.finish_shape().is_none());
        assert_eq!(engine.scene().shapes(), &[stroke]);
    }

    /// Test shared selection, resize and rotation while keeping all the pen samples.
    #[test]
    fn pen_uses_shared_transforms() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Pen, Point::new(100., 100.));
        engine.update_shape(Point::new(100., 200.));
        engine.update_shape(Point::new(200., 200.));
        let original = engine.finish_shape().unwrap();
        engine.begin_selection(Point::new(100., 150.));
        engine.update_selection_drag(Point::new(120., 170.));
        engine.finish_selection_drag();
        let moved = engine.scene().shapes()[0];
        assert_eq!(engine.selected(), Some(original.id));
        assert_eq!(
            engine.scene().pen_points(moved).collect::<Vec<_>>(),
            [
                Point::new(120., 120.),
                Point::new(120., 220.),
                Point::new(220., 220.)
            ]
        );
        let handle = transform::corner_handle(moved.bounds, transform::Corner::BottomRight);
        engine.begin_selection(handle);
        engine.update_selection_drag(Point::new(handle.x + 100., handle.y + 100.));
        engine.finish_selection_drag();
        let resized = engine.scene().shapes()[0];
        let before = engine.scene().pen_points(resized).collect::<Vec<_>>();
        assert_eq!(
            before,
            [
                Point::new(120., 120.),
                Point::new(120., 320.),
                Point::new(320., 320.)
            ]
        );
        let center = resized.bounds.center();
        let handle = transform::rotation_handle(resized.bounds);
        engine.begin_selection(handle);
        engine.update_selection_drag(transform::rotate_point(
            handle,
            center,
            std::f64::consts::FRAC_PI_2,
        ));
        engine.finish_selection_drag();
        let rotated = engine.scene().shapes()[0];
        for (actual, old) in engine.scene().pen_points(rotated).zip(before) {
            assert!(
                actual.distance(transform::rotate_point(
                    old,
                    center,
                    std::f64::consts::FRAC_PI_2
                )) < 1e-9
            );
        }
        assert_eq!(rotated.id, original.id);
    }

    /// The slow whole-scene cache must not be invalidated by any live pen pointer samples.
    #[test]
    fn live_pen_samples_do_not_invalidate_raster_cache() {
        let mut engine = Engine::default();
        let initial = engine.revision();
        engine.begin_shape(ShapeKind::Pen, Point::ZERO);
        assert_eq!(engine.revision(), initial);
        for i in 1..=1000 {
            engine.update_shape(Point::new(f64::from(i), f64::from(i % 23)));
            assert_eq!(engine.revision(), initial);
        }
        assert_eq!(engine.pen_preview().unwrap().len(), 1001);
        engine.finish_shape().unwrap();
        assert_ne!(engine.revision(), initial); // Commit changes the scene exactly once.
        let committed = engine.revision();
        engine.begin_shape(ShapeKind::Pen, Point::new(100., 100.));
        engine.update_shape(Point::new(200., 200.));
        engine.cancel_shape();
        assert_eq!(engine.revision(), committed);
    }
}
