//! Edit existing vertices or drag a segment midpoint into a new vertex.

use drawcraft_scene::{Point, Shape, segment::PathHandle};

/// Save the original shape and vertices so cancellation restores the exact path.
#[derive(Clone, Debug)]
pub(super) struct VertexDrag {
    pub(super) original: Shape,
    pub(super) points: Vec<Point>,
    // A midpoint starts as an insertion target, while a vertex already exists.
    pub(super) target: PathHandle,
    // Wait for real pointer movement so a simple click never inserts a bend.
    pub(super) started: bool,
    pub(super) anchor: Point,
    // World distance corresponding to the native desktop click-slop threshold.
    pub(super) click_slop: f64,
}

impl VertexDrag {
    /// Apply the pointer delta to a real vertex, or insert a vertex at a dragged midpoint.
    pub(super) fn points(&mut self, point: Point) -> Option<Vec<Point>> {
        let delta = point - self.anchor;
        // Start a midpoint drag only beyond the same screen slop used to
        // classify clicks, otherwise a jittery double-click creates a bend early.
        if !self.started && delta.hypot() <= self.click_slop {
            return None;
        }
        self.started = true;
        let mut points = self.points.clone();
        match self.target {
            PathHandle::Vertex(index) => points[index] += delta,
            PathHandle::Midpoint(index) => {
                // Rebuild from the original path so one drag inserts just one new point.
                let midpoint = points[index].midpoint(points[index + 1]);
                points.insert(index + 1, midpoint + delta);
            }
        }
        Some(points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use drawcraft_scene::segment::Segment;
    use drawcraft_scene::{ShapeKind, transform};

    /// The start and end must survive the bounds/angle conversion in all directions.
    #[test]
    fn directed_creation_and_preview() {
        for kind in [ShapeKind::Line, ShapeKind::Arrow] {
            for end in [
                Point::new(20., 100.),
                Point::new(180., 100.),
                Point::new(100., 20.),
                Point::new(100., 180.),
                Point::new(30., 170.),
            ] {
                let mut engine = Engine::default();
                let start = Point::new(100., 100.);
                engine.begin_shape(kind, start);
                assert!(engine.preview().is_none());
                engine.update_shape(end);
                let (preview_kind, bounds, angle) = engine.preview().unwrap();
                let shape = engine.finish_shape().unwrap();
                assert_eq!(
                    (preview_kind, bounds, angle),
                    (shape.kind, shape.bounds, shape.angle)
                );
                let actual = Segment::from_shape(shape);
                assert!(actual.start.distance(start) < 1e-9);
                assert!(actual.end.distance(end) < 1e-9);
                assert_eq!(engine.selected(), Some(shape.id));
            }
        }
    }

    /// Move the whole segment, edit either endpoint independently, and cancel a later edit.
    #[test]
    fn endpoint_drag_keeps_opposite_endpoint_fixed() {
        for kind in [ShapeKind::Line, ShapeKind::Arrow] {
            let mut engine = Engine::default();
            engine.begin_shape(kind, Point::new(20., 40.));
            engine.update_shape(Point::new(120., 40.));
            let original = engine.finish_shape().unwrap();
            engine.clear_selection();
            engine.begin_selection(Point::new(70., 40.));
            engine.update_selection_drag(Point::new(100., 70.));
            engine.finish_selection_drag();
            let moved = Segment::from_shape(engine.scene().shapes()[0]);
            assert!(moved.start.distance(Point::new(50., 70.)) < 1e-9);
            assert!(moved.end.distance(Point::new(150., 70.)) < 1e-9);
            assert!(engine.endpoint_handle_at(Point::new(100., 70.)));
            assert!(engine.endpoint_handle_at(moved.end));
            assert!(engine.resize_target_at(Point::new(100., 75.)).is_none());
            engine.begin_selection(moved.end);
            engine.update_selection_drag(Point::new(140., 150.));
            engine.finish_selection_drag();
            let edited = engine.scene().shapes()[0];
            let actual = Segment::from_shape(edited);
            assert!(actual.start.distance(moved.start) < 1e-9);
            assert!(actual.end.distance(Point::new(140., 150.)) < 1e-9);
            assert_eq!(edited.id, original.id);
            engine.begin_selection(actual.start);
            engine.update_selection_drag(Point::new(10., 10.));
            engine.cancel_selection_drag();
            assert_eq!(engine.scene().shapes(), &[edited]);
            engine.begin_selection(actual.start);
            engine.update_selection_drag(Point::new(10., 10.));
            engine.finish_selection_drag();
            let final_segment = Segment::from_shape(engine.scene().shapes()[0]);
            assert!(final_segment.start.distance(Point::new(10., 10.)) < 1e-9);
            assert!(final_segment.end.distance(actual.end) < 1e-9);
        }
    }

    /// A double-click inserts a vertex, then dragging it bends the path while both ends stay fixed.
    #[test]
    fn split_and_reshape_repeatedly() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Arrow, Point::new(40., 100.));
        engine.update_shape(Point::new(160., 100.));
        let original = engine.finish_shape().unwrap();
        let center = Point::new(100., 100.);
        assert!(!engine.rotation_handle_at(transform::rotation_handle(original.bounds)));
        assert!(engine.insert_path_vertex_at(center));
        assert_eq!(
            engine
                .scene()
                .segment_points(engine.scene().shapes()[0])
                .len(),
            3
        );
        engine.begin_selection(center);
        engine.update_selection_drag(Point::new(100., 40.));
        engine.finish_selection_drag();
        let points = engine.scene().segment_points(engine.scene().shapes()[0]);
        assert_eq!(
            points,
            [
                Point::new(40., 100.),
                Point::new(100., 40.),
                Point::new(160., 100.)
            ]
        );
        let midpoint = points[0].midpoint(points[1]);
        assert!(engine.insert_path_vertex_at(midpoint));
        let before = engine.scene().segment_points(engine.scene().shapes()[0]);
        assert_eq!(before.len(), 4);
        engine.begin_selection(midpoint);
        engine.update_selection_drag(Point::new(60., 20.));
        engine.cancel_selection_drag();
        assert_eq!(
            engine.scene().segment_points(engine.scene().shapes()[0]),
            before
        );
        assert_eq!(engine.selected(), Some(original.id));
    }

    /// Returning a deliberate vertex to a straight line must not silently
    /// remove its edit handle or change the document when the user reopens it.
    #[test]
    fn collinear_vertex_remains_editable_through_history() {
        for kind in [ShapeKind::Line, ShapeKind::Arrow] {
            let mut engine = Engine::default();
            let start = Point::new(40., 100.);
            let mid = Point::new(100., 100.);
            let end = Point::new(160., 100.);
            engine.begin_shape(kind, start);
            engine.update_shape(end);
            let shape = engine.finish_shape().unwrap();
            assert!(engine.insert_path_vertex_at(mid));
            engine.begin_selection(mid);
            engine.update_selection_drag(Point::new(100., 40.));
            engine.finish_selection_drag();
            let bent = engine.scene().clone();
            engine.begin_selection(Point::new(100., 40.));
            engine.update_selection_drag(mid);
            engine.finish_selection_drag();
            let straight = engine.scene().clone();
            assert_eq!(
                straight.segment_points(straight.shapes()[0]),
                vec![start, mid, end]
            );
            assert!(engine.undo());
            assert_eq!(engine.scene(), &bent);
            assert!(engine.redo());
            assert_eq!(engine.scene(), &straight);
            engine.open_scene(straight.clone()).unwrap();
            engine.begin_selection(start.midpoint(mid));
            engine.finish_selection_drag();
            assert_eq!(engine.selected(), Some(shape.id));
            engine.begin_selection(mid);
            engine.update_selection_drag(Point::new(100., 130.));
            engine.finish_selection_drag();
            assert_eq!(
                engine.scene().segment_points(engine.scene().shapes()[0]),
                vec![start, Point::new(100., 130.), end]
            );
            assert!(engine.undo());
            assert_eq!(engine.scene(), &straight);
        }
    }

    /// Drag the stroke of a bent line as one object without changing its vertex geometry.
    #[test]
    fn moving_bent_line_preserves_all_vertices() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Line, Point::new(40., 100.));
        engine.update_shape(Point::new(160., 100.));
        let original = engine.finish_shape().unwrap();
        assert!(engine.insert_path_vertex_at(Point::new(100., 100.)));
        engine.begin_selection(Point::new(100., 100.));
        engine.update_selection_drag(Point::new(100., 40.));
        engine.finish_selection_drag();
        let before = engine.scene().segment_points(engine.scene().shapes()[0]);
        // Quarter point on the first segment is away from its vertex and midpoint handles.
        let press = Point::new(55., 85.);
        engine.begin_selection(press);
        engine.update_selection_drag(Point::new(75., 115.));
        engine.finish_selection_drag();
        let after = engine.scene().segment_points(engine.scene().shapes()[0]);
        for (a, b) in after.iter().zip(before) {
            assert_eq!(*a, Point::new(b.x + 20., b.y + 30.));
        }
        assert_eq!(engine.selected(), Some(original.id));
    }

    /// Dragging a midpoint directly inserts one bend; clicks alone do not.
    #[test]
    fn drag_midpoint_creates_one_vertex_and_two_new_midpoints() {
        for kind in [ShapeKind::Line, ShapeKind::Arrow] {
            let mut engine = Engine::default();
            engine.begin_shape(kind, Point::new(40., 100.));
            engine.update_shape(Point::new(160., 100.));
            let shape = engine.finish_shape().unwrap();
            let center = Point::new(100., 100.);
            engine.begin_selection(center);
            engine.update_selection_drag(center);
            engine.finish_selection_drag();
            assert_eq!(
                engine
                    .scene()
                    .segment_points(engine.scene().shapes()[0])
                    .len(),
                2
            );
            // Drag directly, without double-clicking, and move twice in the same gesture.
            engine.begin_selection(center);
            engine.update_selection_drag(Point::new(100., 60.));
            engine.update_selection_drag(Point::new(100., 40.));
            engine.finish_selection_drag();
            let points = engine.scene().segment_points(engine.scene().shapes()[0]);
            assert_eq!(
                points,
                [
                    Point::new(40., 100.),
                    Point::new(100., 40.),
                    Point::new(160., 100.)
                ]
            );
            assert!(engine.endpoint_handle_at(points[0].midpoint(points[1])));
            assert!(engine.endpoint_handle_at(points[1].midpoint(points[2])));
            // Dragging either newly visible midpoint can add another bend, and Escape restores it.
            let midpoint = points[0].midpoint(points[1]);
            engine.begin_selection(midpoint);
            engine.update_selection_drag(Point::new(65., 20.));
            assert_eq!(
                engine
                    .scene()
                    .segment_points(engine.scene().shapes()[0])
                    .len(),
                4
            );
            engine.cancel_selection_drag();
            assert_eq!(
                engine.scene().segment_points(engine.scene().shapes()[0]),
                points
            );
            assert_eq!(engine.selected(), Some(shape.id));
        }
    }
}
