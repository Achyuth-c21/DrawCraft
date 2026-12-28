//! UI-independent drawing data. The scene stores objects in their creation order.

pub use kurbo::{Point, Rect};

/// A rectangle with a stable scene-local identifier and normalized canvas bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rectangle {
    pub id: u64,
    pub bounds: Rect,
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

    /// Store a valid rectangle; reject non-finite or zero-area geometry.
    pub fn add_rectangle(&mut self, bounds: Rect) -> Option<Rectangle> {
        if !bounds.is_finite() || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return None;
        }
        let id = self.next_id.checked_add(1)?;
        self.next_id = id;
        let rectangle = Rectangle { id, bounds };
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
