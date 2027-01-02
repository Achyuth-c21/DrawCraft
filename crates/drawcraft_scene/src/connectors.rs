//! Persistent, shape-local arrow anchors. No UI or renderer dependencies.
use crate::{Point, Scene, Shape, ShapeKind, transform};

/// A stable target ID and a continuous position along its outline.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Attachment {
    /// Scene-local ID of a rectangle, circle, or triangle.
    pub target: u64,
    /// Edge or quarter-ellipse index: top, right, bottom, left.
    pub anchor: u8,
    /// Fraction along that edge or quarter curve; resizing preserves this relative position.
    /// Documents from the previous four-anchor preview default to the midpoint.
    #[serde(default = "midpoint")]
    pub offset: f64,
}

/// Preserve the previous four-anchor preview's midpoint bindings on decode.
fn midpoint() -> f64 {
    0.5
}

/// Local polygon edges in clockwise order. The triangle's top is just its apex.
fn edge(kind: ShapeKind, index: u8) -> Option<([f64; 2], [f64; 2])> {
    match (kind, index) {
        (ShapeKind::Rectangle, 0) => Some(([0., 0.], [1., 0.])),
        (ShapeKind::Rectangle, 1) => Some(([1., 0.], [1., 1.])),
        (ShapeKind::Rectangle, 2) => Some(([1., 1.], [0., 1.])),
        (ShapeKind::Rectangle, 3) => Some(([0., 1.], [0., 0.])),
        (ShapeKind::Triangle, 0) => Some(([0.5, 0.], [0.5, 0.])),
        (ShapeKind::Triangle, 1) => Some(([0.5, 0.], [1., 1.])),
        (ShapeKind::Triangle, 2) => Some(([1., 1.], [0., 1.])),
        (ShapeKind::Triangle, 3) => Some(([0., 1.], [0.5, 0.])),
        _ => None,
    }
}

/// Convert a normalized local coordinate to the object's unrotated canvas position.
fn local_point(shape: Shape, [x, y]: [f64; 2]) -> Point {
    let b = shape.bounds;
    Point::new(b.x0 + x * b.width(), b.y0 + y * b.height())
}

impl Attachment {
    /// Resolve the saved fraction against current dimensions and rotation.
    fn position(self, shape: Shape) -> Option<Point> {
        if shape.id != self.target || self.anchor > 3 || !(0. ..=1.).contains(&self.offset) {
            return None;
        }
        let p = if shape.kind == ShapeKind::Circle {
            // Each quarter is centered on the old midpoint; 0.5 is exactly the old anchor.
            let angle = (f64::from(self.anchor) + self.offset - 0.5) * std::f64::consts::FRAC_PI_2;
            local_point(shape, [0.5 + angle.sin() * 0.5, 0.5 - angle.cos() * 0.5])
        } else {
            let (start, end) = edge(shape.kind, self.anchor)?;
            local_point(shape, start).lerp(local_point(shape, end), self.offset)
        };
        let p = transform::rotate_point(p, shape.bounds.center(), shape.angle);
        p.is_finite().then_some(p)
    }

    /// Project the cursor to the true outline, not a discrete set of side midpoints.
    fn closest(shape: Shape, point: Point, radius: f64) -> Option<Self> {
        // Rotate the pointer into the object's local axes. Reject distant objects before
        // computing edge projections or the ellipse solution.
        let local = transform::rotate_point(point, shape.bounds.center(), -shape.angle);
        if !shape.bounds.inflate(radius, radius).contains(local) {
            return None;
        }
        let (anchor, offset) = if shape.kind == ShapeKind::Circle {
            closest_ellipse(shape, local)
        } else {
            // Orthogonal projection in canvas units finds the closest point on each real edge.
            // Clamping to the finite edge also permits exact corner attachments.
            (0..4)
                .filter_map(|anchor| {
                    let (a, b) = edge(shape.kind, anchor)?;
                    let (a, b) = (local_point(shape, a), local_point(shape, b));
                    let delta = b - a;
                    let t = if delta.hypot2() > 0. {
                        ((local - a).dot(delta) / delta.hypot2()).clamp(0., 1.)
                    } else {
                        0.5
                    };
                    Some((anchor, t, local.distance(a.lerp(b, t))))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(index, t, _)| (index, t))?
        };
        // Only remove sub-pixel numerical noise at a midpoint; all other positions are continuous.
        let offset = if (offset - 0.5).abs() < 1e-10 {
            0.5
        } else {
            offset
        };
        Some(Self {
            target: shape.id,
            anchor,
            offset,
        })
    }
}

/// Closest point on an ellipse. Work in the first quadrant, then reflect into the real quadrant.
/// The derivative divided by sin(theta)*cos(theta) is monotonic on that quadrant, so bisection
/// finds the nearest boundary even for an elongated ellipse or a cursor inside the shape.
fn closest_ellipse(shape: Shape, point: Point) -> (u8, f64) {
    let relative = point - shape.bounds.center();
    // Normalize by the longest radius to keep the derivative well-scaled.
    let (rx, ry) = (shape.bounds.width() * 0.5, shape.bounds.height() * 0.5);
    let scale = rx.max(ry);
    let (a, b) = (rx / scale, ry / scale);
    let (x, y) = (relative.x.abs() / scale, relative.y.abs() / scale);
    let (mut lo, mut hi) = (0., std::f64::consts::FRAC_PI_2);
    // Fixed, bounded work is needed only for ellipses near the cursor.
    for _ in 0..44 {
        let mid = (lo + hi) * 0.5;
        let (sin, cos) = mid.sin_cos();
        let slope = (b * b - a * a) * sin * cos + a * x * sin - b * y * cos;
        if slope < 0. {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (sin, cos) = ((lo + hi) * 0.5).sin_cos();
    let nx = cos.copysign(relative.x);
    let ny = sin.copysign(relative.y);
    // Encode a full turn as four quarter curves, retaining the old cardinal midpoint encoding.
    let quarter =
        nx.atan2(-ny).rem_euclid(std::f64::consts::TAU) / std::f64::consts::FRAC_PI_2 + 0.5;
    ((quarter.floor() as u8) % 4, quarter.fract())
}

impl Scene {
    /// Find the nearest point anywhere along a real outline within the world-space snap tolerance.
    pub fn snap_anchor(&self, point: Point, radius: f64) -> (Point, Option<Attachment>) {
        let mut nearest = (point, None);
        let mut distance = radius;
        // Search topmost first; equal-distance ties respect stacking order.
        for shape in self.shapes.iter().rev() {
            if let Some(attachment) = Attachment::closest(*shape, point, distance)
                && let Some(p) = attachment.position(*shape)
            {
                let d = point.distance(p);
                if d <= radius && (nearest.1.is_none() || d < distance) {
                    nearest = (p, Some(attachment));
                    distance = d;
                }
            }
        }
        nearest
    }

    /// Read endpoint bindings; unconnected arrows need no payload.
    pub fn attachments(&self, id: u64) -> [Option<Attachment>; 2] {
        self.connectors.get(&id).copied().unwrap_or_default()
    }

    /// Whether a scene has any connected paths (ordinary drawings retain the existing fast path).
    pub fn has_connectors(&self) -> bool {
        !self.connectors.is_empty()
    }

    /// Store a pair of bindings only when both refer to valid supported shape anchors.
    pub fn set_attachments(&mut self, id: u64, anchors: [Option<Attachment>; 2]) -> bool {
        if !self.shape(id).is_some_and(|s| s.kind == ShapeKind::Arrow)
            || anchors
                .iter()
                .flatten()
                .any(|a| self.anchor_position(*a).is_none())
            || self.attachments(id) == anchors
        {
            return false;
        }
        // Keep feature-free documents byte-compatible with their previous scene fields.
        if anchors == [None, None] {
            self.connectors.remove(&id);
        } else {
            self.connectors.insert(id, anchors);
        }
        self.runtime.adjacency.take();
        self.runtime.changed(id);
        true
    }

    /// Resolve a reference without exposing mutable shape storage.
    fn anchor_position(&self, a: Attachment) -> Option<Point> {
        self.shape(a.target).and_then(|s| a.position(*s))
    }

    /// Recompute attached endpoints after all edited bodies have their final geometry.
    /// Keep bends and free endpoints in place; only the attached vertices follow their targets.
    pub fn refresh_connectors(&mut self) -> bool {
        let ids: Vec<_> = self.connectors.keys().copied().collect();
        self.refresh_connector_ids(ids)
    }

    /// Recompute only attached paths that depend on changed objects or were
    /// directly edited. Full refresh remains available at generic boundaries.
    pub fn refresh_connectors_for(&mut self, changed: &[u64]) -> bool {
        if self.connectors.is_empty() || changed.is_empty() {
            return false;
        }
        let adjacency = self.runtime.adjacency.get_or_init(|| {
            let mut map: std::collections::HashMap<u64, Vec<u64>> =
                std::collections::HashMap::new();
            for (&arrow, anchors) in &self.connectors {
                for anchor in anchors.iter().flatten() {
                    map.entry(anchor.target).or_default().push(arrow);
                }
            }
            map
        });
        let mut ids = std::collections::HashSet::new();
        for id in changed {
            if self.connectors.contains_key(id) {
                ids.insert(*id);
            }
            if let Some(arrows) = adjacency.get(id) {
                ids.extend(arrows.iter().copied());
            }
        }
        self.refresh_connector_ids(ids)
    }

    fn refresh_connector_ids(&mut self, ids: impl IntoIterator<Item = u64>) -> bool {
        // Compute every affected path against the final body geometry before
        // mutating it. No target can be an arrow, so path order is immaterial.
        let updates: Vec<_> = ids
            .into_iter()
            .filter_map(|id| {
                let shape = *self.shape(id)?;
                let anchors = self.attachments(id);
                let mut points = self.segment_points(shape);
                let last = points.len() - 1;
                let mut moved = false;
                for (index, anchor) in [0, last].into_iter().zip(anchors) {
                    if let Some(p) = anchor.and_then(|a| self.anchor_position(a))
                        && points[index].distance(p) > 1e-9
                    {
                        points[index] = p;
                        moved = true;
                    }
                }
                moved.then_some((id, points))
            })
            .collect();
        let mut changed = false;
        for (id, points) in updates {
            // Coincident anchors remain exact and can separate automatically.
            changed |= self.write_polyline(id, &points, true);
        }
        changed
    }

    /// Translate a connected path from its press-time geometry, not its already updated endpoints.
    /// This prevents accumulating movement when the arrow and target are moved as one group.
    pub fn translate_connected(&mut self, original: &Self, id: u64, delta: kurbo::Vec2) -> bool {
        let Some(shape) = original.shape(id) else {
            return false;
        };
        let points: Vec<_> = original
            .segment_points(*shape)
            .into_iter()
            .map(|p| p + delta)
            .collect();
        self.write_polyline(id, &points, true)
    }

    /// Rotate a connected arrow from its original points. Its current endpoints
    /// may already have been refreshed by moving targets, so never accumulate motion.
    pub fn rotate_connected(
        &mut self,
        original: &Self,
        id: u64,
        center: Point,
        delta: f64,
    ) -> bool {
        let Some(shape) = original.shape(id) else {
            return false;
        };
        let points: Vec<_> = original
            .segment_points(*shape)
            .into_iter()
            .map(|p| crate::transform::rotate_point(p, center, delta))
            .collect();
        self.write_polyline(id, &points, true)
    }

    /// When an object disappears, freeze any attached endpoints instead of deleting surviving arrows.
    pub(crate) fn remove_connector_references(&mut self, id: u64) {
        self.connectors.remove(&id);
        self.runtime.adjacency.take();
        self.connectors.retain(|arrow, anchors| {
            let before = *anchors;
            for anchor in anchors.iter_mut() {
                if anchor.is_some_and(|a| a.target == id) {
                    *anchor = None;
                }
            }
            if *anchors != before {
                self.runtime.changed(*arrow);
            }
            *anchors != [None, None]
        });
    }

    /// Reject dangling or unsupported anchor references before opening an untrusted document.
    pub(crate) fn connectors_valid(&self) -> bool {
        self.connectors.iter().all(|(&id, anchors)| {
            let Some(shape) = self.shape(id).filter(|s| s.kind == ShapeKind::Arrow) else {
                return false;
            };
            if *anchors == [None, None] {
                return false;
            }
            let points = self.segment_points(*shape);
            // A bound endpoint has two representations: visible path geometry
            // and target-local anchor. Reject disagreement on load rather than
            // silently jumping to the target when the first edit refreshes it.
            // Permit only negligible floating-point coordinate/rotation noise.
            [points.first(), points.last()]
                .into_iter()
                .zip(anchors)
                .all(|(point, anchor)| {
                    anchor.is_none_or(|anchor| {
                        point
                            .zip(self.anchor_position(anchor))
                            .is_some_and(|(point, expected)| {
                                let scale = point
                                    .x
                                    .abs()
                                    .max(point.y.abs())
                                    .max(expected.x.abs())
                                    .max(expected.y.abs());
                                let tolerance = 1e-8_f64.max(scale * f64::EPSILON * 32.);
                                point.distance(expected) <= tolerance
                            })
                    })
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;

    /// Every edge and exact corner can snap, not just four fixed midpoints.
    #[test]
    fn rectangle_entire_perimeter() {
        let mut scene = Scene::default();
        let shape = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 100., 80.))
            .unwrap();
        for (query, expected) in [
            ((23., -5.), (23., 0.)),
            ((104., 17.), (100., 17.)),
            ((68., 84.), (68., 80.)),
            ((-4., 61.), (0., 61.)),
            ((-3., -4.), (0., 0.)),
        ] {
            let (p, a) = scene.snap_anchor(Point::new(query.0, query.1), 12.);
            assert_eq!(p, Point::new(expected.0, expected.1));
            assert_eq!(a.unwrap().target, shape.id);
        }
        assert!(scene.snap_anchor(Point::new(50., 40.), 12.).1.is_none());
    }

    /// The actual curve is nearest even for a highly elongated ellipse and a rotated target.
    #[test]
    fn ellipse_and_rotation() {
        let mut scene = Scene::default();
        let shape = scene
            .add_shape(ShapeKind::Circle, Rect::new(0., 0., 320., 60.))
            .unwrap();
        let angle: f64 = 0.73;
        let (rx, ry) = (160., 30.);
        let expected = Point::new(160. + rx * angle.cos(), 30. + ry * angle.sin());
        // Move five units along the outward unit normal, not along the ellipse's radius.
        let normal = kurbo::Vec2::new(angle.cos() / rx, angle.sin() / ry).normalize();
        let query = expected + normal * 5.;
        let (point, a) = scene.snap_anchor(query, 12.);
        assert!(point.distance(expected) < 1e-8);
        let a = a.unwrap();
        scene.set_shape_angle(shape.id, 0.9);
        let rotated = transform::rotate_point(expected, shape.bounds.center(), 0.9);
        let rotated_query = transform::rotate_point(query, shape.bounds.center(), 0.9);
        let (point, rotated_a) = scene.snap_anchor(rotated_query, 12.);
        assert!(point.distance(rotated) < 1e-8);
        assert_eq!(rotated_a.unwrap().anchor, a.anchor);
        assert!((rotated_a.unwrap().offset - a.offset).abs() < 1e-8);
    }
}

#[cfg(test)]
mod stability_attachment_tests {
    use super::*;
    use crate::{Rect, segment::Segment};

    /// A native document with endpoint geometry inconsistent with its binding
    /// must not validate and then jump to a different location on the first edit.
    #[test]
    fn validation_rejects_stale_bound_endpoint() {
        let mut scene = Scene::default();
        let target = scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 100., 100.))
            .unwrap();
        let arrow = scene
            .add_segment(
                ShapeKind::Arrow,
                Segment {
                    start: Point::new(100., 50.),
                    end: Point::new(200., 50.),
                },
            )
            .unwrap();
        assert!(scene.set_attachments(
            arrow.id,
            [
                Some(Attachment {
                    target: target.id,
                    anchor: 1,
                    offset: 0.5
                }),
                None
            ]
        ));
        assert!(scene.validate().is_ok());
        assert!(scene.set_shape_bounds(target.id, target.bounds + Point::new(20., 30.).to_vec2()));
        assert!(scene.validate().is_err());
        assert!(scene.refresh_connectors());
        assert!(scene.validate().is_ok());
    }
}
