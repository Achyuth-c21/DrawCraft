//! Shape resize gesture. Keep the opposite corner fixed and the pointer offset stable.

use drawcraft_scene::{
    Point, Rect, Shape,
    style::TextFormat,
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
    // Corner scaling is always relative to the press-time font size.
    pub(super) original_text_size: Option<f32>,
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

    /// Side handles resize only paragraph width; height follows measured content.
    /// Keep the opposite horizontal edge and original top edge fixed in rotated local space.
    pub(super) fn text_bounds(
        self,
        point: Point,
        text: &str,
        measure: impl Fn(&str, Option<f64>) -> (f64, f64),
    ) -> Option<Rect> {
        use drawcraft_scene::transform::rotate_point;
        let original = self.original.bounds;
        let center = original.center();
        let delta = rotate_point(point, center, -self.original.angle)
            - rotate_point(self.anchor, center, -self.original.angle);
        let left = match self.target {
            ResizeTarget::Edge(Edge::Left) => true,
            ResizeTarget::Edge(Edge::Right) => false,
            _ => return None,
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

    /// Scale the real font on a corner drag, retaining natural width or the
    /// existing wrap policy. Side drags keep the press-time font size.
    pub(super) fn text_resize(
        self,
        point: Point,
        text: &str,
        mut format: TextFormat,
        measure: impl Fn(&str, Option<f64>, TextFormat) -> (f64, f64),
    ) -> Option<(Rect, f32, bool)> {
        use drawcraft_scene::transform::{Corner, rotate_point};
        let original = self.original.bounds;
        let original_size = self.original_text_size?;
        let original_wrap = self.original_text_wrap.unwrap_or(false);
        format.size = original_size;
        let ResizeTarget::Corner(corner) = self.target else {
            let bounds =
                self.text_bounds(point, text, |text, width| measure(text, width, format))?;
            let wrapped = original_wrap || (bounds.width() - original.width()).abs() >= 1e-6;
            return Some((bounds, original_size, wrapped));
        };

        // Project anchor-relative pointer motion onto the object's local diagonal.
        // This yields one uniform scale without flipping text if the pointer
        // crosses the fixed corner. Use the existing supported font-size range.
        let center = original.center();
        let fixed = corner.opposite().point(original);
        let diagonal = corner.point(original) - fixed;
        let length = diagonal.x.hypot(diagonal.y);
        if !length.is_finite() || length <= 0. {
            return None;
        }
        let delta = rotate_point(point, center, -self.original.angle)
            - rotate_point(self.anchor, center, -self.original.angle);
        let scale = 1.
            + (delta.x / length) * (diagonal.x / length)
            + (delta.y / length) * (diagonal.y / length);
        if !scale.is_finite() {
            return None;
        }
        format.size = (f64::from(original_size) * scale).clamp(8., 128.) as f32;
        // Returning to the press (or a clamped no-op) restores exact original
        // geometry instead of creating a subtly remeasured history entry.
        if format.size == original_size {
            return Some((original, original_size, original_wrap));
        }
        let scale = f64::from(format.size) / f64::from(original_size);
        let wrap = original_wrap.then_some(original.width() * scale);
        if wrap.is_some_and(|w| !w.is_finite() || w <= 0.) {
            return None;
        }
        let (width, height) = measure(text, wrap, format);
        let width = wrap.map_or(width, |w| w.max(width));
        if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
            return None;
        }
        let origin = Point::new(
            if matches!(corner, Corner::TopLeft | Corner::BottomLeft) {
                fixed.x - width
            } else {
                fixed.x
            },
            if matches!(corner, Corner::TopLeft | Corner::TopRight) {
                fixed.y - height
            } else {
                fixed.y
            },
        );
        let local = Rect::from_origin_size(origin, (width, height));
        let target_center = rotate_point(local.center(), center, self.original.angle);
        Some((
            local + (target_center - local.center()),
            format.size,
            original_wrap,
        ))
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
