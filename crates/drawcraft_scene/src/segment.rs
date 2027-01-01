//! Geometry shared by straight Line and Arrow tools, independent of rendering and input.

use crate::{Point, Rect, Shape, ShapeKind, transform};

/// The two directed ends of a straight segment in canvas coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub start: Point,
    pub end: Point,
}

/// A movable vertex or a midpoint that can split one segment into two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathHandle {
    Vertex(usize),
    Midpoint(usize),
}

/// Shared hit targets for all path handles, with real vertices taking priority.
pub fn hit_handle(points: &[Point], point: Point) -> Option<PathHandle> {
    hit_handle_at_radius(points, point, transform::HANDLE_HIT_RADIUS)
}

/// Hit-test path handles with a world radius derived from the current viewport zoom.
pub fn hit_handle_at_radius(points: &[Point], point: Point, radius: f64) -> Option<PathHandle> {
    // Search vertices and midpoints without allocation. For short segments the
    // usual fixed screen hit radius overlaps every other target and consumes
    // the entire stroke. Cap only the hit area by local spacing, leaving a
    // body-drag gap between vertex and midpoint; visual handles stay unchanged.
    fn nearest(centers: impl Iterator<Item = (usize, Point, f64)>, point: Point) -> Option<usize> {
        centers
            .filter_map(|(i, p, limit)| {
                let distance = p.distance(point);
                (distance <= limit).then_some((i, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    // A two-endpoint connector may legitimately collapse below the minimum
    // free-path length. There is no meaningful body-drag gap in that state:
    // retain the ordinary vertex hit radius so an endpoint can recover it.
    let collapsed_pair = points.len() == 2 && points[0].distance(points[1]) < 2.;
    nearest(
        points.iter().copied().enumerate().map(|(i, p)| {
            let previous = i
                .checked_sub(1)
                .map_or(f64::INFINITY, |j| p.distance(points[j]));
            let next = points.get(i + 1).map_or(f64::INFINITY, |q| p.distance(*q));
            (
                i,
                p,
                if collapsed_pair {
                    radius
                } else {
                    radius.min(previous.min(next) / 6.)
                },
            )
        }),
        point,
    )
    .map(PathHandle::Vertex)
    .or_else(|| {
        nearest(
            points
                .windows(2)
                .enumerate()
                .map(|(i, p)| (i, p[0].midpoint(p[1]), radius.min(p[0].distance(p[1]) / 6.))),
            point,
        )
        .map(PathHandle::Midpoint)
    })
}

impl Segment {
    /// Convert directed endpoints to the existing bounds/angle representation.
    /// A two-point local height permits horizontal and vertical lines without zero-area bounds.
    pub fn geometry(self) -> Option<(Rect, f64)> {
        let delta = self.end - self.start;
        let length = delta.hypot();
        if !self.start.is_finite() || !self.end.is_finite() || !length.is_finite() || length < 2. {
            return None;
        }
        let center = self.start.midpoint(self.end);
        let bounds = Rect::new(
            center.x - length / 2.,
            center.y - 1.,
            center.x + length / 2.,
            center.y + 1.,
        );
        Some((bounds, delta.y.atan2(delta.x)))
    }

    /// The local horizontal centerline is rotated by the existing object transform.
    pub fn local(bounds: Rect) -> Self {
        Self {
            start: Point::new(bounds.x0, bounds.center().y),
            end: Point::new(bounds.x1, bounds.center().y),
        }
    }

    /// Recover the directed canvas endpoints from the same geometry the renderer uses.
    pub fn from_shape(shape: Shape) -> Self {
        let local = Self::local(shape.bounds);
        let center = shape.bounds.center();
        Self {
            start: transform::rotate_point(local.start, center, shape.angle),
            end: transform::rotate_point(local.end, center, shape.angle),
        }
    }

    /// Arrowhead wings follow the direction of the final segment, including diagonal bends.
    pub fn arrow_wings(self) -> [Point; 2] {
        let delta = self.end - self.start;
        let length = delta.hypot();
        if length <= 0. {
            return [self.end; 2];
        }
        let direction = delta / length;
        let perpendicular = kurbo::Vec2::new(-direction.y, direction.x);
        let head = 12_f64.min(length * 0.4);
        let base = self.end - direction * head;
        [
            base - perpendicular * (head * 0.5),
            base + perpendicular * (head * 0.5),
        ]
    }

    /// Hit-test a segment and optional arrowhead in the same coordinates as its points.
    pub fn contains_local(self, point: Point, kind: ShapeKind) -> bool {
        self.contains_at_radius(point, kind, 5.)
    }

    /// Hit-test with the caller's world radius (screen-normalized for selection).
    pub(crate) fn contains_at_radius(self, point: Point, kind: ShapeKind, radius: f64) -> bool {
        let near = |start: Point, end: Point| {
            let delta = end - start;
            let len2 = delta.hypot2();
            if len2 <= 0. {
                return false;
            }
            let t = ((point - start).dot(delta) / len2).clamp(0., 1.);
            (start + delta * t).distance(point) <= radius
        };
        near(self.start, self.end)
            || (kind == ShapeKind::Arrow
                && self
                    .arrow_wings()
                    .into_iter()
                    .any(|wing| near(wing, self.end)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scene;

    /// Clicks near a segment's stroke select it; empty space in its diagonal bounds does not.
    #[test]
    fn hit_testing_follows_rotated_stroke() {
        let mut scene = Scene::default();
        let segment = Segment {
            start: Point::new(20., 20.),
            end: Point::new(100., 100.),
        };
        let arrow = scene.add_segment(ShapeKind::Arrow, segment).unwrap();
        assert_eq!(scene.shape_at(Point::new(60., 62.)).unwrap().id, arrow.id);
        assert!(scene.shape_at(Point::new(20., 100.)).is_none());
        // A click or zero-length drag cannot create an open shape.
        assert!(
            scene
                .add_segment(
                    ShapeKind::Line,
                    Segment {
                        start: Point::ZERO,
                        end: Point::ZERO
                    }
                )
                .is_none()
        );
        assert_eq!(scene.shapes().len(), 1);
    }
}

#[cfg(test)]
mod stability_midpoint_hit_tests {
    use super::*;

    /// At low zoom the vertex radius has to respect local path spacing so the
    /// actual midpoint remains selectable instead of matching an endpoint.
    #[test]
    fn closely_spaced_midpoint_remains_its_own_target() {
        let points = [Point::new(0., 0.), Point::new(100., 0.)];
        assert_eq!(
            hit_handle_at_radius(&points, Point::new(50., 0.), 70.),
            Some(PathHandle::Midpoint(0))
        );
        assert_eq!(
            hit_handle_at_radius(&points, Point::new(25., 0.), 70.),
            None
        );
    }
}
