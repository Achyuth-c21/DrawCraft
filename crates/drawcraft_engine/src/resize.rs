//! Shape resize gesture. Keep the opposite corner fixed and the pointer offset stable.

use drawcraft_scene::{
    Point, Rect, Shape,
    transform::{Edge, ResizeTarget},
};

/// Original object and pointer position are captured once per drag.
#[derive(Clone, Copy, Debug)]
pub(super) struct ResizeDrag {
    // Use the general shape snapshot instead of Rectangle; the existing bounds math is unchanged.
    pub(super) original: Shape,
    // The target replaces a corner-only field so edges can resize a single axis.
    pub(super) target: ResizeTarget,
    pub(super) anchor: Point,
    // Standalone text restores its original wrapping policy if the drag is canceled.
    pub(super) original_text_wrap: Option<bool>,
}

impl ResizeDrag {
    /// Compute new bounds from the original shape, not accumulated pointer deltas.
    pub(super) fn bounds(self, point: Point) -> Rect {
        // The minimum extent constrains actual dragging, not valid smaller
        // existing objects. Returning to the press must restore exact geometry.
        if point == self.anchor {
            return self.original.bounds;
        }
        // Convert screen-space drag motion into local object axes before resizing.
        let center = self.original.bounds.center();
        let point = drawcraft_scene::transform::rotate_point(point, center, -self.original.angle);
        let anchor =
            drawcraft_scene::transform::rotate_point(self.anchor, center, -self.original.angle);
        let local_bounds = self.local_bounds(point, anchor);
        // Correct the translated center so the opposite rotated corner/edge stays fixed.
        let desired_center = drawcraft_scene::transform::rotate_point(
            local_bounds.center(),
            center,
            self.original.angle,
        );
        local_bounds + (desired_center - local_bounds.center())
    }

    /// Text resizing changes only paragraph width. Height follows the measured content.
    /// Keep the opposite horizontal edge and original top edge fixed in rotated local space.
    pub(super) fn text_bounds(
        self,
        point: Point,
        text: &str,
        measure: impl Fn(&str, Option<f64>) -> (f64, f64),
    ) -> Option<Rect> {
        use drawcraft_scene::transform::{Corner, rotate_point};
        let original = self.original.bounds;
        let center = original.center();
        let delta = rotate_point(point, center, -self.original.angle)
            - rotate_point(self.anchor, center, -self.original.angle);
        let left = match self.target {
            ResizeTarget::Corner(Corner::TopLeft | Corner::BottomLeft)
            | ResizeTarget::Edge(Edge::Left) => true,
            ResizeTarget::Corner(Corner::TopRight | Corner::BottomRight)
            | ResizeTarget::Edge(Edge::Right) => false,
            ResizeTarget::Edge(Edge::Top | Edge::Bottom) => return None,
        };
        // Vertical-only motion must preserve even legacy text narrower than the
        // minimum wrap width. Clamping first would create an unintended edit.
        if delta.x.abs() < 1e-6 {
            return Some(original);
        }
        let width = (original.width() + if left { -delta.x } else { delta.x }).max(16.);
        // A return to the original width restores the press-time geometry.
        if (width - original.width()).abs() < 1e-6 {
            return Some(original);
        }
        // The measurement may widen an atomic inline equation rather than clip it.
        let (required_width, height) = measure(text, Some(width));
        let width = width.max(required_width);
        let x = if left {
            original.x1 - width
        } else {
            original.x0
        };
        let local = Rect::from_origin_size(Point::new(x, original.y0), (width, height.max(2.)));
        let target_center = rotate_point(local.center(), center, self.original.angle);
        Some(local + (target_center - local.center()))
    }

    /// Existing edge and corner resize calculations operate in unrotated local axes.
    fn local_bounds(self, point: Point, anchor: Point) -> Rect {
        let corner = match self.target {
            ResizeTarget::Corner(corner) => corner,
            ResizeTarget::Edge(edge) => {
                let b = self.original.bounds;
                let delta = point - anchor;
                return match edge {
                    Edge::Left => Rect::from_points(
                        Point::new(clamp_axis(b.x0 + delta.x, b.x0, b.x1), b.y0),
                        Point::new(b.x1, b.y1),
                    ),
                    Edge::Right => Rect::from_points(
                        Point::new(b.x0, b.y0),
                        Point::new(clamp_axis(b.x1 + delta.x, b.x1, b.x0), b.y1),
                    ),
                    Edge::Top => Rect::from_points(
                        Point::new(b.x0, clamp_axis(b.y0 + delta.y, b.y0, b.y1)),
                        Point::new(b.x1, b.y1),
                    ),
                    Edge::Bottom => Rect::from_points(
                        Point::new(b.x0, b.y0),
                        Point::new(b.x1, clamp_axis(b.y1 + delta.y, b.y1, b.y0)),
                    ),
                };
            }
        };
        let fixed = corner.opposite().point(self.original.bounds);
        let original_corner = corner.point(self.original.bounds);
        let mut moving = original_corner + (point - anchor);
        // Retain at least two points per dimension; crossing the fixed corner flips the shape.
        for (axis, origin, fixed) in [
            (&mut moving.x, original_corner.x, fixed.x),
            (&mut moving.y, original_corner.y, fixed.y),
        ] {
            let delta = *axis - fixed;
            if delta.abs() < 2. {
                let direction = if delta == 0. {
                    (origin - fixed).signum()
                } else {
                    delta.signum()
                };
                *axis = fixed + direction * 2.;
            }
        }
        Rect::from_points(fixed, moving)
    }
}

/// Preserve minimum width/height when an edge approaches its fixed opposite side.
fn clamp_axis(moving: f64, original: f64, fixed: f64) -> f64 {
    let delta = moving - fixed;
    if delta.abs() >= 2. {
        moving
    } else {
        fixed
            + if delta == 0. {
                (original - fixed).signum()
            } else {
                delta.signum()
            } * 2.
    }
}
