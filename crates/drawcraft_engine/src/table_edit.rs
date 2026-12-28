//! Shared table resize gestures use one press-time snapshot and local-axis deltas.

use crate::resize::ResizeDrag;
use drawcraft_scene::{
    Point, Rect, Scene, Shape,
    table::{Divider, MeasureText, Table},
    transform::{self, Corner, Edge, ResizeTarget},
};

/// A divider adjusts one track; an outer resize proportionally adjusts all tracks.
#[derive(Clone, Copy, Debug)]
pub(super) enum TableDragKind {
    Divider(Divider),
    Outer(ResizeDrag),
}

/// Keep the original geometry and manual track choices for reversible, drift-free dragging.
#[derive(Debug)]
pub(super) struct TableDrag {
    pub(super) original: Shape,
    pub(super) snapshot: Table,
    pub(super) kind: TableDragKind,
    anchor: Point,
    last: Point,
}

impl TableDrag {
    pub(super) fn new(
        original: Shape,
        snapshot: Table,
        anchor: Point,
        kind: TableDragKind,
    ) -> Self {
        Self {
            original,
            snapshot,
            kind,
            anchor,
            last: anchor,
        }
    }

    /// Convert pointer motion to the original local axes; the table's changing center never accumulates drift.
    pub(super) fn update(&mut self, scene: &mut Scene, point: Point, measure: MeasureText) -> bool {
        if !point.is_finite() || point == self.last {
            return false;
        }
        self.last = point;
        let original = self.original;
        match self.kind {
            TableDragKind::Divider(divider) => {
                let center = original.bounds.center();
                let local = transform::rotate_point(point, center, -original.angle);
                let anchor = transform::rotate_point(self.anchor, center, -original.angle);
                let delta = local - anchor;
                let size = self.snapshot.divider_size(divider);
                let changed = scene.update_table(original.id, |table| match divider {
                    Divider::Column(col) => table.resize_column(col, size + delta.x, measure),
                    Divider::Row(row) => table.resize_row(row, size + delta.y),
                    Divider::Left => table.resize_column(0, size - delta.x, measure),
                    Divider::Top => table.resize_row(0, size - delta.y),
                });
                if changed && matches!(divider, Divider::Left | Divider::Top) {
                    // For leading edges, anchor to the original opposite edge so every following divider stays put.
                    let Some(table) = scene.table(original.id) else {
                        return false;
                    };
                    let (w, h) = table.dimensions();
                    let bounds = original.bounds;
                    let x = if divider == Divider::Left {
                        bounds.x1 - w
                    } else {
                        bounds.x0
                    };
                    let y = if divider == Divider::Top {
                        bounds.y1 - h
                    } else {
                        bounds.y0
                    };
                    let local = Rect::from_origin_size(Point::new(x, y), (w, h));
                    let center =
                        transform::rotate_point(local.center(), bounds.center(), original.angle);
                    scene.set_shape_bounds(original.id, local + (center - local.center()));
                }
                changed
            }
            TableDragKind::Outer(resize) => {
                let desired = resize.bounds(point);
                let changed = scene.update_table(original.id, |table| {
                    table.fit_extent(&self.snapshot, desired.width(), desired.height(), measure);
                    true
                });
                if !changed {
                    return false;
                }
                let Some(table) = scene.table(original.id) else {
                    return false;
                };
                let (w, h) = table.dimensions();
                // If content enforces a larger extent, keep the opposite edge/corner fixed.
                let (left, top) = match resize.target {
                    ResizeTarget::Corner(c) => (
                        matches!(c, Corner::TopLeft | Corner::BottomLeft),
                        matches!(c, Corner::TopLeft | Corner::TopRight),
                    ),
                    ResizeTarget::Edge(e) => (e == Edge::Left, e == Edge::Top),
                };
                let x = if left { desired.x1 - w } else { desired.x0 };
                let y = if top { desired.y1 - h } else { desired.y0 };
                let local = Rect::from_origin_size(Point::new(x, y), (w, h));
                let center =
                    transform::rotate_point(local.center(), desired.center(), original.angle);
                scene.set_shape_bounds(original.id, local + (center - local.center()));
                true
            }
        }
    }
}
