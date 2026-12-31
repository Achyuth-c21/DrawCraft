//! Freehand pen geometry in normalized local coordinates, shared by rendering and hit testing.

use crate::{Point, Rect, Shape, ShapeKind, segment::Segment, transform};

/// Store sampled positions relative to stroke bounds so existing resize and rotation apply.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct PenStroke {
    // Samples are immutable; share them between the live scene and history.
    points: std::sync::Arc<Vec<Point>>,
}

impl PenStroke {
    /// Validate serialized samples before any renderer or hit-test sees them.
    pub(super) fn valid(&self) -> bool {
        !self.points.is_empty()
            && self.points.iter().all(|p| {
                p.is_finite()
                    && (-1e-9..=1. + 1e-9).contains(&p.x)
                    && (-1e-9..=1. + 1e-9).contains(&p.y)
            })
    }

    /// A single tap is a valid dot; pad degenerate dimensions so transforms always remain valid.
    pub(super) fn new(points: Vec<Point>) -> Option<(Rect, Self)> {
        let first = *points.first()?;
        if points.iter().any(|point| !point.is_finite()) {
            return None;
        }
        let extent = points
            .iter()
            .copied()
            .skip(1)
            .fold(Rect::from_points(first, first), |bounds, point| {
                bounds.union_pt(point)
            });
        let bounds = Rect::from_center_size(
            extent.center(),
            kurbo::Size::new(extent.width().max(2.), extent.height().max(2.)),
        );
        if !bounds.is_finite() {
            return None;
        }
        // Normalization retains the original stroke when its bounds change dimensions.
        let points = points
            .into_iter()
            .map(|p| {
                Point::new(
                    (p.x - bounds.x0) / bounds.width(),
                    (p.y - bounds.y0) / bounds.height(),
                )
            })
            .collect();
        Some((
            bounds,
            Self {
                points: std::sync::Arc::new(points),
            },
        ))
    }

    /// Recover transformed points without storing a second copy of the stroke.
    pub(super) fn canvas_points(&self, shape: Shape) -> impl Iterator<Item = Point> + '_ {
        self.points.iter().map(move |p| {
            let local = Point::new(
                shape.bounds.x0 + p.x * shape.bounds.width(),
                shape.bounds.y0 + p.y * shape.bounds.height(),
            );
            transform::rotate_point(local, shape.bounds.center(), shape.angle)
        })
    }

    /// A pen stroke is selected by its ink, not by whitespace inside its bounding rectangle.
    pub(super) fn contains(&self, shape: Shape, point: Point, radius: f64) -> bool {
        let mut points = self.canvas_points(shape);
        let Some(mut previous) = points.next() else {
            return false;
        };
        if previous.distance(point) <= radius {
            return true;
        }
        for next in points {
            if (Segment {
                start: previous,
                end: next,
            })
            .contains_at_radius(point, ShapeKind::Line, radius)
            {
                return true;
            }
            previous = next;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scene;

    /// Hit testing distinguishes ink from empty space in the stroke's bounding box.
    #[test]
    fn ink_selection_and_dot() {
        let mut scene = Scene::default();
        let points = vec![
            Point::new(20., 20.),
            Point::new(20., 80.),
            Point::new(80., 80.),
        ];
        let pen = scene.add_pen(points).unwrap();
        assert_eq!(scene.shape_at(Point::new(20., 50.)).unwrap().id, pen.id);
        assert!(scene.shape_at(Point::new(50., 50.)).is_none());
        let dot = scene.add_pen(vec![Point::new(110., 110.)]).unwrap();
        assert_eq!(scene.shape_at(Point::new(110., 110.)).unwrap().id, dot.id);
        assert!(scene.add_pen(vec![]).is_none());
    }
}
