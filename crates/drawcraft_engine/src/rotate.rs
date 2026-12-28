//! Rotation gesture around the rectangle's center, preserving original dimensions.

use drawcraft_scene::{Point, Rectangle};

/// Store the starting angle and pointer bearing to avoid jumps at the first drag event.
#[derive(Clone, Copy, Debug)]
pub(super) struct RotationDrag {
    pub(super) original: Rectangle,
    pub(super) bearing: f64,
}

impl RotationDrag {
    /// Record the initial pointer direction relative to the object's center.
    pub(super) fn new(original: Rectangle, point: Point) -> Self {
        let offset = point - original.bounds.center();
        Self {
            original,
            bearing: offset.y.atan2(offset.x),
        }
    }

    /// The pointer's angular change is applied to the original angle.
    pub(super) fn angle(self, point: Point) -> Option<f64> {
        let offset = point - self.original.bounds.center();
        // Ignore the center itself, where the direction is undefined.
        if !point.is_finite() || offset.hypot() < 1. {
            return None;
        }
        Some(
            (self.original.angle + offset.y.atan2(offset.x) - self.bearing)
                .rem_euclid(std::f64::consts::TAU),
        )
    }
}
