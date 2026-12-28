//! Shared rectangle editing commands. No desktop or rendering dependency.

use drawcraft_scene::{Point, Rect, Rectangle, Scene};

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
            self.cancel_move();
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
        self.cancel_move();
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
        self.cancel_move();
        if self.selected.take().is_some() {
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
}
