//! UI-independent drawing data. The scene stores objects in their creation order.

pub use kurbo::{Point, Rect};

// Share handle positions with both the renderer and editing engine.
pub mod transform;

/// Shape geometry determines the outline and interior hit test, not the transform math.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeKind {
    Rectangle,
    Triangle,
    Circle,
}

/// A shape with a stable scene-local identifier and normalized canvas bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// All shapes share bounds and angle; only their geometry depends on this tag.
    pub kind: ShapeKind,
    pub id: u64,
    pub bounds: Rect,
    // Rotation in radians about the center; the unrotated bounds retain width and height.
    pub angle: f64,
}

/// The editable drawing and its next object identifier.
#[derive(Default, Debug)]
pub struct Scene {
    // One ordered collection keeps all shapes in the same stacking and selection order.
    shapes: Vec<Shape>,
    next_id: u64,
}

impl Shape {
    /// Test the actual interior in local coordinates; bounding-box corners outside a
    /// triangle or circle must not intercept clicks on objects behind them.
    pub fn contains(self, point: Point) -> bool {
        let p = transform::rotate_point(point, self.bounds.center(), -self.angle);
        if !self.bounds.contains(p) {
            return false;
        }
        // Normalize once so the same geometry works at any size or orientation.
        let x = (p.x - self.bounds.x0) / self.bounds.width();
        let y = (p.y - self.bounds.y0) / self.bounds.height();
        match self.kind {
            ShapeKind::Rectangle => true,
            // Apex at the top center; the allowed width grows linearly toward the base.
            ShapeKind::Triangle => (x - 0.5).abs() <= y * 0.5,
            // The circle tool uses the original free-width/height resize behavior.
            ShapeKind::Circle => (2. * x - 1.).powi(2) + (2. * y - 1.).powi(2) <= 1.,
        }
    }
}

impl Scene {
    /// Read the shapes in stacking order, without exposing mutable storage.
    pub fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    /// Return the topmost shape containing a canvas point (last drawn wins).
    pub fn shape_at(&self, point: Point) -> Option<Shape> {
        self.shapes
            .iter()
            .rev()
            // Convert the pointer to the object's local axes before testing its bounds.
            .find(|r| {
                // Shape-specific interior testing happens in the shared local axes.
                r.contains(point)
            })
            .copied()
    }

    /// Update one object's bounds without changing its identifier or stacking order.
    pub fn set_shape_bounds(&mut self, id: u64, bounds: Rect) -> bool {
        if !bounds.is_finite() || bounds.width() <= 0. || bounds.height() <= 0. {
            return false;
        }
        let Some(rectangle) = self.shapes.iter_mut().find(|r| r.id == id) else {
            return false;
        };
        if rectangle.bounds == bounds {
            return false;
        }
        rectangle.bounds = bounds;
        true
    }

    /// Change only the orientation, leaving object ID, center, and dimensions untouched.
    pub fn set_shape_angle(&mut self, id: u64, angle: f64) -> bool {
        if !angle.is_finite() {
            return false;
        }
        let Some(rectangle) = self.shapes.iter_mut().find(|r| r.id == id) else {
            return false;
        };
        if rectangle.angle == angle {
            return false;
        }
        rectangle.angle = angle;
        true
    }

    /// Store a valid shape; reject non-finite or zero-area geometry.
    pub fn add_shape(&mut self, kind: ShapeKind, bounds: Rect) -> Option<Shape> {
        if !bounds.is_finite() || bounds.width() <= 0.0 || bounds.height() <= 0.0 {
            return None;
        }
        let id = self.next_id.checked_add(1)?;
        self.next_id = id;
        // Newly drawn shapes start unrotated, preserving existing drawing behavior.
        let rectangle = Shape {
            // Record the geometry kind alongside the original ID, bounds and angle.
            kind,
            id,
            bounds,
            angle: 0.,
        };
        self.shapes.push(rectangle);
        Some(rectangle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The original rectangle test passes the explicit kind to the shared constructor.
    /// Reject an empty rectangle and assign different IDs to valid objects.
    #[test]
    fn validates_and_identifies_shapes() {
        let mut scene = Scene::default();
        assert!(scene.add_shape(ShapeKind::Rectangle, Rect::ZERO).is_none());
        let first = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 20., 30.))
            .unwrap();
        let second = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(4., 5., 8., 9.))
            .unwrap();
        assert_ne!(first.id, second.id);
        assert_eq!(scene.shapes(), &[first, second]);
    }
}

#[cfg(test)]
mod added_shape_tests {
    use super::*;

    /// Empty corners of the top shape reveal the rectangle underneath, even after rotation.
    #[test]
    fn hit_testing_uses_actual_shape_geometry() {
        for kind in [ShapeKind::Triangle, ShapeKind::Circle] {
            let mut scene = Scene::default();
            let bounds = Rect::new(10., 10., 110., 110.);
            let back = scene.add_shape(ShapeKind::Rectangle, bounds).unwrap();
            let front = scene.add_shape(kind, bounds).unwrap();
            assert_eq!(scene.shape_at(Point::new(15., 15.)).unwrap().id, back.id);
            assert_eq!(scene.shape_at(bounds.center()).unwrap().id, front.id);
            let angle = std::f64::consts::FRAC_PI_4;
            scene.set_shape_angle(front.id, angle);
            let outside = transform::rotate_point(Point::new(15., 15.), bounds.center(), angle);
            assert_ne!(scene.shape_at(outside).map(|s| s.id), Some(front.id));
            assert_eq!(scene.shape_at(bounds.center()).unwrap().id, front.id);
        }
    }
}
