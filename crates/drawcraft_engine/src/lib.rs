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

/// Owns the scene and the transient rectangle gesture.
#[derive(Default, Debug)]
pub struct Engine {
    scene: Scene,
    drag: Option<RectangleDrag>,
    revision: u64,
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
        self.scene.add_rectangle(drag.bounds())
    }

    /// Escape, a tool change, or loss of focus discards only the draft gesture.
    pub fn cancel_rectangle(&mut self) {
        if self.drag.take().is_some() {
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
}
