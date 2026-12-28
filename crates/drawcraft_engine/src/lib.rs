//! Shared rectangle editing commands. No desktop or rendering dependency.

use drawcraft_scene::{Point, Rect, Rectangle, Scene, transform};

mod resize;
// Keep rotation calculation separate from the existing move and resize code.
mod rotate;
use resize::ResizeDrag;
use rotate::RotationDrag;

/// An in-progress drag, independent of committed scene objects.
#[derive(Clone, Copy, Debug)]
struct RectangleDrag {
    start: Point,
    end: Point,
}

impl RectangleDrag {
    /// Normalize the bounds so drawing works in every drag direction.
    fn bounds(self) -> Rect {
        Rect::from_points(self.start, self.end)
    }
}

/// Movement stores the starting bounds and pointer position so a drag never accumulates drift.
#[derive(Clone, Copy, Debug)]
struct MoveDrag {
    original: Rectangle,
    anchor: Point,
}

/// Owns the scene, selection and transient drawing/editing gestures.
#[derive(Default, Debug)]
pub struct Engine {
    scene: Scene,
    drag: Option<RectangleDrag>,
    revision: u64,
    selected: Option<u64>,
    movement: Option<MoveDrag>,
    // Resize is a separate gesture so it never competes with dragging the whole object.
    resizing: Option<ResizeDrag>,
    // An independent rotation gesture cannot compete with movement or resize.
    rotating: Option<RotationDrag>,
}

impl Engine {
    /// Committed scene data used by rendering and future CLI operations.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Changes only when something visible changes; lets the UI reuse pixels.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The current preview bounds, if a rectangle drag is underway.
    pub fn preview(&self) -> Option<Rect> {
        self.drag.map(RectangleDrag::bounds)
    }

    /// A mouse press starts a transient gesture in canvas coordinates.
    pub fn begin_rectangle(&mut self, point: Point) {
        if point.is_finite() {
            // Cancel either kind of selection drag before starting a new shape.
            self.cancel_selection_drag();
            self.selected = None;
            self.drag = Some(RectangleDrag {
                start: point,
                end: point,
            });
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Pointer movement updates only the draft, never the saved scene.
    pub fn update_rectangle(&mut self, point: Point) {
        if let Some(drag) = &mut self.drag
            && point.is_finite()
            && drag.end != point
        {
            drag.end = point;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// A release commits exactly one rectangle; a click without area does not.
    pub fn finish_rectangle(&mut self) -> Option<Rectangle> {
        let drag = self.drag.take()?;
        self.revision = self.revision.wrapping_add(1);
        let rectangle = self.scene.add_rectangle(drag.bounds())?;
        // The new object is immediately selected when the app returns to Select.
        self.selected = Some(rectangle.id);
        Some(rectangle)
    }

    /// Escape, a tool change, or loss of focus discards only the draft gesture.
    pub fn cancel_rectangle(&mut self) {
        if self.drag.take().is_some() {
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

impl Engine {
    /// The selected object ID, used only for the visible selection overlay.
    pub fn selected(&self) -> Option<u64> {
        self.selected
    }

    /// Select the topmost object under the pointer and begin a potential move.
    /// Pressing an empty area clears the selection without changing the scene.
    pub fn begin_selection(&mut self, point: Point) {
        if !point.is_finite() {
            return;
        }
        // Check handles before ordinary hit testing; they sit outside the shape itself.
        self.cancel_selection_drag();
        if let Some(original) = self
            .scene
            .rectangles()
            .iter()
            .find(|r| Some(r.id) == self.selected)
            .copied()
        {
            // Hit-test handles in the rectangle's local axes, even after rotation.
            let local = transform::rotate_point(point, original.bounds.center(), -original.angle);
            if let Some(target) = transform::hit_resize_target(original.bounds, local) {
                self.resizing = Some(ResizeDrag {
                    original,
                    target,
                    anchor: point,
                });
                return;
            }
            // The previously inactive circle now starts a center-pivot rotation gesture.
            if transform::rotation_handle(original.bounds).distance(local)
                <= transform::HANDLE_HIT_RADIUS
            {
                self.rotating = Some(RotationDrag::new(original, point));
                return;
            }
        }
        let hit = self.scene.rectangle_at(point);
        let selected = hit.map(|rectangle| rectangle.id);
        if self.selected != selected {
            self.selected = selected;
            self.revision = self.revision.wrapping_add(1);
        }
        self.movement = hit.map(|original| MoveDrag {
            original,
            anchor: point,
        });
    }

    /// Translate the original bounds by the drag delta, preserving width and height.
    pub fn update_move(&mut self, point: Point) {
        if let Some(drag) = self.movement
            && point.is_finite()
            && self.scene.set_rectangle_bounds(
                drag.original.id,
                drag.original.bounds + (point - drag.anchor),
            )
        {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Release the pointer to finish the move, leaving the object selected.
    pub fn finish_move(&mut self) {
        self.movement = None;
    }

    /// Cancel an unfinished move and return the object to its original bounds.
    pub fn cancel_move(&mut self) {
        if let Some(drag) = self.movement.take()
            && self
                .scene
                .set_rectangle_bounds(drag.original.id, drag.original.bounds)
        {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Deselect without changing any committed geometry.
    pub fn clear_selection(&mut self) {
        // Escape cancels whichever selection gesture is active before deselecting.
        self.cancel_selection_drag();
        if self.selected.take().is_some() {
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

impl Engine {
    /// Return the active resize target or hovered target, for directional desktop cursors.
    pub fn resize_target_at(&self, point: Point) -> Option<transform::ResizeTarget> {
        self.resizing.map(|drag| drag.target).or_else(|| {
            self.scene
                .rectangles()
                .iter()
                .find(|r| Some(r.id) == self.selected)
                .and_then(|r| {
                    // The cursor must follow the rotated handles, not the old unrotated bounds.
                    transform::hit_resize_target(
                        r.bounds,
                        transform::rotate_point(point, r.bounds.center(), -r.angle),
                    )
                })
        })
    }

    /// Whether the rotation handle is hovered or currently being dragged.
    pub fn rotation_handle_at(&self, point: Point) -> bool {
        self.rotating.is_some()
            || self
                .scene
                .rectangles()
                .iter()
                .find(|r| Some(r.id) == self.selected)
                .is_some_and(|r| {
                    let local = transform::rotate_point(point, r.bounds.center(), -r.angle);
                    transform::rotation_handle(r.bounds).distance(local)
                        <= transform::HANDLE_HIT_RADIUS
                })
    }

    /// The selected angle lets the app orient the resize cursor with the shape.
    pub fn selected_angle(&self) -> f64 {
        self.scene
            .rectangles()
            .iter()
            .find(|r| Some(r.id) == self.selected)
            .map_or(0., |r| r.angle)
    }

    /// Dispatch pointer movement to the active editing gesture without mixing move and resize.
    pub fn update_selection_drag(&mut self, point: Point) {
        // Rotation takes its own path before resize or ordinary movement.
        if let Some(drag) = self.rotating {
            if let Some(angle) = drag.angle(point)
                && self.scene.set_rectangle_angle(drag.original.id, angle)
            {
                self.revision = self.revision.wrapping_add(1);
            }
        } else if let Some(drag) = self.resizing {
            if point.is_finite()
                && self
                    .scene
                    .set_rectangle_bounds(drag.original.id, drag.bounds(point))
            {
                self.revision = self.revision.wrapping_add(1);
            }
        } else {
            self.update_move(point);
        }
    }

    /// Finish either a move or resize without affecting the selected object ID.
    pub fn finish_selection_drag(&mut self) {
        self.finish_move();
        self.resizing = None;
        // End rotation on the same pointer release as the other transforms.
        self.rotating = None;
    }

    /// Restore the original bounds if the resize is canceled, just as with movement.
    pub fn cancel_selection_drag(&mut self) {
        self.cancel_move();
        // Escape or lost focus restores the original angle as well as canceling geometry edits.
        if let Some(drag) = self.rotating.take()
            && self
                .scene
                .set_rectangle_angle(drag.original.id, drag.original.angle)
        {
            self.revision = self.revision.wrapping_add(1);
        }
        if let Some(drag) = self.resizing.take()
            && self
                .scene
                .set_rectangle_bounds(drag.original.id, drag.original.bounds)
        {
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Draw in reverse direction and commit only upon release.
    #[test]
    fn drag_preview_then_commit() {
        let mut engine = Engine::default();
        engine.begin_rectangle(Point::new(100., 80.));
        engine.update_rectangle(Point::new(20., 30.));
        let bounds = Rect::new(20., 30., 100., 80.);
        assert_eq!(engine.preview(), Some(bounds));
        assert!(engine.scene().rectangles().is_empty());
        assert_eq!(engine.finish_rectangle().unwrap().bounds, bounds);
        assert_eq!(engine.scene().rectangles().len(), 1);
        assert!(engine.preview().is_none());
    }

    /// Clicks and canceled drags leave existing scene data untouched.
    #[test]
    fn click_and_cancel_do_not_create_shapes() {
        let mut engine = Engine::default();
        engine.begin_rectangle(Point::ZERO);
        assert!(engine.finish_rectangle().is_none());
        engine.begin_rectangle(Point::ZERO);
        engine.update_rectangle(Point::new(40., 50.));
        engine.cancel_rectangle();
        assert!(engine.finish_rectangle().is_none());
        assert!(engine.scene().rectangles().is_empty());
    }

    /// Overlapping rectangles select the topmost ID and movement preserves dimensions.
    #[test]
    fn select_and_move_topmost_rectangle() {
        let mut engine = Engine::default();
        for (start, end) in [
            (Point::ZERO, Point::new(50., 50.)),
            (Point::new(10., 10.), Point::new(30., 30.)),
        ] {
            engine.begin_rectangle(start);
            engine.update_rectangle(end);
            engine.finish_rectangle().unwrap();
        }
        let original = engine.scene().rectangles()[1];
        assert_eq!(engine.selected(), Some(original.id));
        engine.begin_selection(Point::new(20., 20.));
        engine.update_move(Point::new(120., 80.));
        engine.finish_move();
        let moved = engine.scene().rectangles()[1];
        assert_eq!(moved.id, original.id);
        assert_eq!(moved.bounds, Rect::new(110., 70., 130., 90.));
        assert_eq!(
            engine.scene().rectangles()[0].bounds,
            Rect::new(0., 0., 50., 50.)
        );
        engine.begin_selection(Point::new(500., 500.));
        assert_eq!(engine.selected(), None);
    }

    /// Canceling a move restores the shape instead of accidentally committing it.
    #[test]
    fn cancel_move_restores_original_bounds() {
        let mut engine = Engine::default();
        engine.begin_rectangle(Point::ZERO);
        engine.update_rectangle(Point::new(50., 50.));
        let original = engine.finish_rectangle().unwrap();
        engine.begin_selection(Point::new(10., 10.));
        engine.update_move(Point::new(100., 100.));
        engine.cancel_move();
        assert_eq!(engine.scene().rectangles(), &[original]);
    }

    /// All four handles resize from the opposite corner; the selected ID remains unchanged.
    #[test]
    fn resize_corners_keep_opposite_corner_fixed() {
        for corner in transform::Corner::ALL {
            let mut engine = Engine::default();
            engine.begin_rectangle(Point::new(100., 100.));
            engine.update_rectangle(Point::new(200., 200.));
            let original = engine.finish_rectangle().unwrap();
            let handle = transform::corner_handle(original.bounds, corner);
            let fixed = corner.opposite().point(original.bounds);
            let original_corner = corner.point(original.bounds);
            let delta = (original_corner - fixed) * 0.5;
            engine.begin_selection(handle);
            engine.update_selection_drag(handle + delta);
            engine.finish_selection_drag();
            let resized = engine.scene().rectangles()[0];
            assert_eq!(resized.id, original.id);
            assert_eq!(corner.opposite().point(resized.bounds), fixed);
            assert_eq!(resized.bounds.width(), 150.);
            assert_eq!(resized.bounds.height(), 150.);
            assert_eq!(engine.selected(), Some(original.id));
        }
    }

    /// Escape restores a resized rectangle and cancels an unfinished rotation.
    #[test]
    fn cancel_resize_and_rotation() {
        let mut engine = Engine::default();
        engine.begin_rectangle(Point::new(10., 10.));
        engine.update_rectangle(Point::new(60., 60.));
        let original = engine.finish_rectangle().unwrap();
        let handle = transform::corner_handle(original.bounds, transform::Corner::BottomRight);
        engine.begin_selection(handle);
        engine.update_selection_drag(Point::new(120., 120.));
        engine.cancel_selection_drag();
        assert_eq!(engine.scene().rectangles(), &[original]);
        engine.begin_selection(transform::rotation_handle(original.bounds));
        engine.update_selection_drag(Point::new(300., 300.));
        // Rotation is now active, so cancel to verify that both geometry and angle restore.
        engine.cancel_selection_drag();
        assert_eq!(engine.scene().rectangles(), &[original]);
        assert_eq!(engine.selected(), Some(original.id));
    }

    /// Edge resize changes only the applicable dimension, with the opposite side fixed.
    #[test]
    fn edge_resize_preserves_other_dimension() {
        let mut engine = Engine::default();
        engine.begin_rectangle(Point::new(100., 100.));
        engine.update_rectangle(Point::new(200., 200.));
        engine.finish_rectangle().unwrap();
        let right = Point::new(204., 150.);
        assert_eq!(
            engine.resize_target_at(right),
            Some(transform::ResizeTarget::Edge(transform::Edge::Right))
        );
        engine.begin_selection(right);
        engine.update_selection_drag(Point::new(254., 180.));
        engine.finish_selection_drag();
        assert_eq!(
            engine.scene().rectangles()[0].bounds,
            Rect::new(100., 100., 250., 200.)
        );
    }

    /// Turning the handle by a quarter-turn keeps the center and dimensions unchanged.
    #[test]
    fn rotate_quarter_turn_and_select_rotated_shape() {
        let mut engine = Engine::default();
        engine.begin_rectangle(Point::new(100., 100.));
        engine.update_rectangle(Point::new(200., 140.));
        let original = engine.finish_rectangle().unwrap();
        let center = original.bounds.center();
        let handle = transform::rotation_handle(original.bounds);
        engine.begin_selection(handle);
        engine.update_selection_drag(transform::rotate_point(
            handle,
            center,
            std::f64::consts::FRAC_PI_2,
        ));
        engine.finish_selection_drag();
        let rotated = engine.scene().rectangles()[0];
        assert_eq!(rotated.bounds, original.bounds);
        assert!((rotated.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        engine.clear_selection();
        engine.begin_selection(Point::new(150., 160.));
        assert_eq!(engine.selected(), Some(original.id));
        engine.update_selection_drag(Point::new(160., 170.));
        engine.finish_selection_drag();
        assert_eq!(
            engine.scene().rectangles()[0].bounds.center(),
            Point::new(160., 130.)
        );
    }

    /// Resizing a rotated rectangle retains the opposite corner in world coordinates.
    #[test]
    fn rotated_resize_keeps_world_anchor() {
        let mut engine = Engine::default();
        engine.begin_rectangle(Point::new(100., 100.));
        engine.update_rectangle(Point::new(200., 160.));
        let original = engine.finish_rectangle().unwrap();
        let center = original.bounds.center();
        let handle = transform::rotation_handle(original.bounds);
        engine.begin_selection(handle);
        engine.update_selection_drag(transform::rotate_point(
            handle,
            center,
            std::f64::consts::FRAC_PI_2,
        ));
        engine.finish_selection_drag();
        let before = engine.scene().rectangles()[0];
        let corner = transform::Corner::BottomRight;
        let fixed_before = transform::rotate_point(
            corner.opposite().point(before.bounds),
            before.bounds.center(),
            before.angle,
        );
        let handle = transform::rotate_point(
            transform::corner_handle(before.bounds, corner),
            before.bounds.center(),
            before.angle,
        );
        engine.begin_selection(handle);
        engine.update_selection_drag(Point::new(handle.x - 30., handle.y + 50.));
        engine.finish_selection_drag();
        let after = engine.scene().rectangles()[0];
        let fixed_after = transform::rotate_point(
            corner.opposite().point(after.bounds),
            after.bounds.center(),
            after.angle,
        );
        assert!(fixed_before.distance(fixed_after) < 1e-8);
        assert!((after.bounds.width() - 150.).abs() < 1e-8);
        assert!((after.bounds.height() - 90.).abs() < 1e-8);
    }
}
