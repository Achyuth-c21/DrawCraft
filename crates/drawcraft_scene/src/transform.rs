//! Shared selection and handle geometry. Rendering and hit testing use the same positions.

use crate::{Point, Rect};

/// Retain the approved four-point separation from the actual rectangle.
pub const SELECTION_PADDING: f64 = 4.;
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

/// Selection outline lies outside the shape; it does not modify the shape dimensions.
pub fn selection_bounds(bounds: Rect) -> Rect {
    bounds.inflate(SELECTION_PADDING, SELECTION_PADDING)
}

/// A corner dot is centered exactly on the visible selection outline.
pub fn corner_handle(bounds: Rect, corner: Corner) -> Point {
    corner.point(selection_bounds(bounds))
}

/// Position of the future rotation handle, measured from the selection outline.
pub fn rotation_handle(bounds: Rect) -> Point {
    let outline = selection_bounds(bounds);
    Point::new(outline.center().x, outline.y0 - ROTATION_OFFSET)
}

/// Find the closest visible handle inside the hit radius, even on small rectangles.
pub fn hit_resize_handle(bounds: Rect, point: Point) -> Option<Corner> {
    Corner::ALL
        .into_iter()
        .filter_map(|corner| {
            let distance = corner_handle(bounds, corner).distance(point);
            (distance <= HANDLE_HIT_RADIUS).then_some((corner, distance))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(corner, _)| corner)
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
    if let Some(corner) = hit_resize_handle(bounds, point) {
        return Some(ResizeTarget::Corner(corner));
    }
    let r = selection_bounds(bounds);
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
        .filter(|(_, distance, within)| *within && *distance <= 5.)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(edge, _, _)| ResizeTarget::Edge(edge))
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
