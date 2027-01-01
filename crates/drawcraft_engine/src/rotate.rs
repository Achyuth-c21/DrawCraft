//! Rotation gesture around the shape's center, preserving original dimensions.

use drawcraft_scene::{Point, Shape};

/// Store the starting angle and pointer bearing to avoid jumps at the first drag event.
#[derive(Clone, Copy, Debug)]
pub(super) struct RotationDrag {
    // Any shape supplies the same starting center and angle; no separate rotation algorithm.
    pub(super) original: Shape,
    pub(super) bearing: f64,
}

impl RotationDrag {
    /// Record the initial pointer direction relative to any shape's center.
    pub(super) fn new(original: Shape, point: Point) -> Self {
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
        let delta = offset.y.atan2(offset.x) - self.bearing;
        // A stationary pointer (or a return to its original bearing) owns
        // the exact saved angle, even if imported geometry is not normalized.
        if delta == 0. {
            return Some(self.original.angle);
        }
        Some((self.original.angle + delta).rem_euclid(std::f64::consts::TAU))
    }
}
