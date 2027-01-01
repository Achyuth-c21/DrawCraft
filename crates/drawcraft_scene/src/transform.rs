//! Shared selection and handle geometry. Rendering and hit testing use the same positions.

use crate::{ObjectStyle, Point, Rect, ShapeKind, style::Roughness};

/// Six document units of clearance at normal zoom; the outline follows object scale.
pub const SELECTION_PADDING: f64 = 6.;
/// A small screen-space floor prevents the outline from touching ink at low zoom.
pub const MIN_SELECTION_GAP: f64 = 4.;
/// Handle half-size is four points; the hit tolerance is slightly more forgiving.
pub const HANDLE_RADIUS: f64 = 4.;
pub const HANDLE_HIT_RADIUS: f64 = 7.;
/// The future rotation handle sits above the middle of the top edge.
pub const ROTATION_OFFSET: f64 = 16.;

/// The four independently draggable corners of a rectangular selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    /// Iterate in a fixed order so the renderer and hit tester agree.
    pub const ALL: [Self; 4] = [
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    /// Position of this corner on the supplied rectangle.
    pub fn point(self, bounds: Rect) -> Point {
        match self {
            Self::TopLeft => Point::new(bounds.x0, bounds.y0),
            Self::TopRight => Point::new(bounds.x1, bounds.y0),
            Self::BottomLeft => Point::new(bounds.x0, bounds.y1),
            Self::BottomRight => Point::new(bounds.x1, bounds.y1),
        }
    }

    /// The opposite corner remains stationary while resizing.
    pub fn opposite(self) -> Self {
        match self {
            Self::TopLeft => Self::BottomRight,
            Self::TopRight => Self::BottomLeft,
            Self::BottomLeft => Self::TopRight,
            Self::BottomRight => Self::TopLeft,
        }
    }
}

/// Selection adornments use logical screen points, converted back into world units for hit tests.
/// The default keeps the headless renderer and existing 100% editing behavior unchanged.
#[derive(Clone, Copy, Debug)]
pub struct SelectionMetrics {
    world_per_point: f64,
    // Ink extends beyond the geometric boundary in world units, unlike the screen gap.
    ink_outset: f64,
}
impl Default for SelectionMetrics {
    fn default() -> Self {
        Self {
            world_per_point: 1.,
            ink_outset: 0.,
        }
    }
}
impl SelectionMetrics {
    /// The desktop camera supplies its zoom, never the monitor's physical-pixel density.
    pub fn for_zoom(zoom: f64) -> Self {
        if zoom.is_finite() && zoom > 0. {
            Self {
                world_per_point: 1. / zoom,
                ink_outset: 0.,
            }
        } else {
            Self::default()
        }
    }
    /// Include the visible stroke before adding screen-space padding. Text and
    /// images have no centered boundary stroke; their actual bounds suffice.
    pub fn with_ink(mut self, kind: ShapeKind, style: ObjectStyle) -> Self {
        self.ink_outset = Self::ink_outset(kind, style);
        self
    }
    /// Conservative world-space ink extent for stroked geometry, including the
    /// bounded sketch displacement; this also keeps group outlines off the ink.
    pub fn ink_outset(kind: ShapeKind, style: ObjectStyle) -> f64 {
        if matches!(kind, ShapeKind::Text | ShapeKind::Image) {
            return 0.;
        }
        let half = f64::from(style.width) * 0.5;
        let rough = match (kind, style.roughness) {
            (_, Roughness::Architect) => 0.,
            (ShapeKind::Circle, Roughness::Artist) => 3.22,
            (ShapeKind::Circle, Roughness::Cartoonist) => 6.9,
            (_, Roughness::Artist) => 1.4,
            (_, Roughness::Cartoonist) => 3.,
        };
        half + rough
    }
    /// Convert a fixed screen length into the document coordinates used by geometry.
    pub fn world_size(self, points: f64) -> f64 {
        points * self.world_per_point
    }
    /// Keep the gap proportional to the object when zooming in, but never
    /// let it shrink below the visible screen-space floor when zooming out.
    pub fn selection_bounds(self, bounds: Rect) -> Rect {
        let padding = self.ink_outset + SELECTION_PADDING.max(self.world_size(MIN_SELECTION_GAP));
        bounds.inflate(padding, padding)
    }
    /// Corner dots are centered on the visible selection outline.
    pub fn corner_handle(self, bounds: Rect, corner: Corner) -> Point {
        corner.point(self.selection_bounds(bounds))
    }
    /// Rotation dot stays the same screen distance above the top edge.
    pub fn rotation_handle(self, bounds: Rect) -> Point {
        let outline = self.selection_bounds(bounds);
        Point::new(
            outline.center().x,
            outline.y0 - self.world_size(ROTATION_OFFSET),
        )
    }
    /// Find the nearest handle within the fixed screen-space grab radius.
    pub fn hit_resize_handle(self, bounds: Rect, point: Point) -> Option<Corner> {
        // Preserve the visible outline's constant size, but never let the
        // enlarged external hit region consume the object's own interior.
        // Small/zoomed-out objects must remain movable and text editable.
        if bounds.contains(point) {
            return None;
        }
        Corner::ALL
            .into_iter()
            .filter_map(|corner| {
                let distance = self.corner_handle(bounds, corner).distance(point);
                (distance <= self.world_size(HANDLE_HIT_RADIUS)).then_some((corner, distance))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(corner, _)| corner)
    }
}

/// Preserve the original 100% geometry API for headless and renderer callers.
pub fn selection_bounds(bounds: Rect) -> Rect {
    SelectionMetrics::default().selection_bounds(bounds)
}
/// Return a corner handle at the default zoom.
pub fn corner_handle(bounds: Rect, corner: Corner) -> Point {
    SelectionMetrics::default().corner_handle(bounds, corner)
}
/// Return the rotation handle at the default zoom.
pub fn rotation_handle(bounds: Rect) -> Point {
    SelectionMetrics::default().rotation_handle(bounds)
}
/// Hit-test the default zoom's resize handles.
pub fn hit_resize_handle(bounds: Rect, point: Point) -> Option<Corner> {
    SelectionMetrics::default().hit_resize_handle(bounds, point)
}

/// The four outline edges allow one-axis resizing without adding extra visible handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// Corners change both dimensions; edges change only the corresponding axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeTarget {
    Corner(Corner),
    Edge(Edge),
}

/// Check corners first, then the nearest outline edge, using the same bounds as rendering.
pub fn hit_resize_target(bounds: Rect, point: Point) -> Option<ResizeTarget> {
    SelectionMetrics::default().hit_resize_target(bounds, point)
}

impl SelectionMetrics {
    /// Check corners first, then the nearest edge within a five-point screen tolerance.
    pub fn hit_resize_target(self, bounds: Rect, point: Point) -> Option<ResizeTarget> {
        // The same interior priority applies to the outline edges.
        if bounds.contains(point) {
            return None;
        }
        if let Some(corner) = self.hit_resize_handle(bounds, point) {
            return Some(ResizeTarget::Corner(corner));
        }
        let r = self.selection_bounds(bounds);
        let candidates = [
            (
                Edge::Left,
                (point.x - r.x0).abs(),
                point.y >= r.y0 && point.y <= r.y1,
            ),
            (
                Edge::Right,
                (point.x - r.x1).abs(),
                point.y >= r.y0 && point.y <= r.y1,
            ),
            (
                Edge::Top,
                (point.y - r.y0).abs(),
                point.x >= r.x0 && point.x <= r.x1,
            ),
            (
                Edge::Bottom,
                (point.y - r.y1).abs(),
                point.x >= r.x0 && point.x <= r.x1,
            ),
        ];
        candidates
            .into_iter()
            .filter(|(_, distance, within)| *within && *distance <= self.world_size(5.))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(edge, _, _)| ResizeTarget::Edge(edge))
    }
}

/// Rotate a point about a fixed center; use a negative angle for local hit testing.
pub fn rotate_point(point: Point, center: Point, angle: f64) -> Point {
    let v = point - center;
    let (sin, cos) = angle.sin_cos();
    Point::new(
        center.x + v.x * cos - v.y * sin,
        center.y + v.x * sin + v.y * cos,
    )
}

/// Convert remeasured local bounds to the rotated object's new center.
/// This preserves the visible origin when text reflows or its formatting changes.
pub fn reflow_bounds(original: Rect, measured: Rect, angle: f64) -> Rect {
    if angle == 0. || original == measured {
        return measured;
    }
    let center = rotate_point(measured.center(), original.center(), angle);
    measured + (center - measured.center())
}

#[cfg(test)]
mod selection_padding_tests {
    use super::*;

    /// Previously the outline crossed a two-unit stroke at 500% zoom:
    /// its five-point half-width exceeded the old four-point padding.
    #[test]
    fn selection_outline_retains_gap_outside_visible_strokes() {
        let bounds = Rect::new(20., 20., 180., 140.);
        for zoom in [0.25, 1., 5., 20.] {
            for width in [0.5, 2., 32.] {
                let style = ObjectStyle {
                    width,
                    ..Default::default()
                };
                let metrics =
                    SelectionMetrics::for_zoom(zoom).with_ink(ShapeKind::Rectangle, style);
                let outline = metrics.selection_bounds(bounds);
                let gap = (bounds.x0 - outline.x0 - f64::from(width) / 2.) * zoom;
                assert!((gap - (SELECTION_PADDING * zoom).max(MIN_SELECTION_GAP)).abs() < 1e-8);
                let corner = metrics.corner_handle(bounds, Corner::TopLeft);
                assert_eq!(
                    metrics.hit_resize_handle(bounds, corner),
                    Some(Corner::TopLeft)
                );
            }
        }
    }
}
