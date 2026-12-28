//! UI-independent drawing data. The scene stores objects in their creation order.

pub use kurbo::{Point, Rect};

// Share handle positions with both the renderer and editing engine.
pub mod transform;

/// A rectangle with a stable scene-local identifier and normalized canvas bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rectangle {
    pub id: u64,
    pub bounds: Rect,
    // Rotation in radians about the center; the unrotated bounds retain width and height.
    pub angle: f64,
}

/// The editable drawing and its next object identifier.
#[derive(Default, Debug)]
pub struct Scene {
    rectangles: Vec<Rectangle>,
    next_id: u64,
}

impl Scene {
    /// Read the rectangles in stacking order, without exposing mutable storage.
    pub fn rectangles(&self) -> &[Rectangle] {
        &self.rectangles
    }

    /// Return the topmost rectangle containing a canvas point (last drawn wins).
    pub fn rectangle_at(&self, point: Point) -> Option<Rectangle> {
        self.rectangles
            .iter()
            .rev()
            // Convert the pointer to the object's local axes before testing its bounds.
            .find(|r| {
                r.bounds
                    .contains(transform::rotate_point(point, r.bounds.center(), -r.angle))
            })
            .copied()
    }

    /// Update one object's bounds without changing its identifier or stacking order.
    pub fn set_rectangle_bounds(&mut self, id: u64, bounds: Rect) -> bool {
        if !bounds.is_finite() || bounds.width() <= 0. || bounds.height() <= 0. {
            return false;
        }
        let Some(rectangle) = self.rectangles.iter_mut().find(|r| r.id == id) else {
            return false;
        };
        if rectangle.bounds == bounds {
            return false;
        }
        rectangle.bounds = bounds;
        true
    }

    /// Change only the orientation, leaving object ID, center, and dimensions untouched.
    pub fn set_rectangle_angle(&mut self, id: u64, angle: f64) -> bool {
        if !angle.is_finite() {
            return false;
        }
        let Some(rectangle) = self.rectangles.iter_mut().find(|r| r.id == id) else {
            return false;
        };
        if rectangle.angle == angle {
            return false;
        }
        rectangle.angle = angle;
        true
    }

    /// Store a valid rectangle; reject non-finite or zero-area geometry.
    pub fn add_rectangle(&mut self, bounds: Rect) -> Option<Rectangle> {
        if !bounds.is_finite() || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return None;
        }
        let id = self.next_id.checked_add(1)?;
        self.next_id = id;
        // Newly drawn rectangles start unrotated, preserving existing drawing behavior.
        let rectangle = Rectangle {
            id,
            bounds,
            angle: 0.,
        };
        self.rectangles.push(rectangle);
        Some(rectangle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reject an empty rectangle and assign different IDs to valid objects.
    #[test]
    fn validates_and_identifies_rectangles() {
        let mut scene = Scene::default();
        assert!(scene.add_rectangle(Rect::ZERO).is_none());
        let first = scene.add_rectangle(Rect::new(0., 0., 20., 30.)).unwrap();
        let second = scene.add_rectangle(Rect::new(4., 5., 8., 9.)).unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(scene.rectangles(), &[first, second]);
    }
}
