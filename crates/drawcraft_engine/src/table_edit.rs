//! Shared table resize gestures use one press-time snapshot and local-axis deltas.

use crate::resize::ResizeDrag;
use drawcraft_scene::{
    Point, Rect, Scene, Shape,
    table::{Divider, Table},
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
    pub(super) kind: TableDragKind,
    anchor: Point,
    last: Point,
}

impl TableDrag {
    pub(super) fn new(original: Shape, anchor: Point, kind: TableDragKind) -> Self {
        Self {
            original,
            kind,
            anchor,
            last: anchor,
        }
    }

    /// A stationary or invalid sample needs no document snapshot or table work.
    pub(super) fn needs_update(&self, point: Point) -> bool {
        point.is_finite() && point != self.last
    }

    /// Convert pointer motion to the original local axes; borrow the original
    /// tracks from undo history instead of keeping a second table copy.
    pub(super) fn update(
        &mut self,
        scene: &mut Scene,
        snapshot: &Table,
        point: Point,
        measure: impl Fn(&str, Option<f64>) -> (f64, f64) + Copy,
    ) -> bool {
        if !self.needs_update(point) {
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
                let size = snapshot.divider_size(divider);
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
                    table.fit_extent(snapshot, desired.width(), desired.height(), measure);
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
                // The pointer may cross the original fixed edge. Use the desired
                // center in press-time local axes to identify the side it moved to,
                // not the original handle side, which is reversed after a flip.
                let original_bounds = original.bounds;
                let fixed_x = if left {
                    original_bounds.x1
                } else {
                    original_bounds.x0
                };
                let fixed_y = if top {
                    original_bounds.y1
                } else {
                    original_bounds.y0
                };
                let desired_local = transform::rotate_point(
                    desired.center(),
                    original_bounds.center(),
                    -original.angle,
                );
                let x = if desired_local.x < fixed_x {
                    fixed_x - w
                } else {
                    fixed_x
                };
                let y = if desired_local.y < fixed_y {
                    fixed_y - h
                } else {
                    fixed_y
                };
                let local = Rect::from_origin_size(Point::new(x, y), (w, h));
                let center = transform::rotate_point(
                    local.center(),
                    original_bounds.center(),
                    original.angle,
                );
                scene.set_shape_bounds(original.id, local + (center - local.center()));
                true
            }
        }
    }
}

#[cfg(test)]
mod stability_outer_resize_tests {
    use super::*;
    use drawcraft_scene::ShapeKind;

    /// Flipping through the fixed corner while clamped by minimum track sizes
    /// must not move that corner, including for a rotated table.
    #[test]
    fn flipped_table_resize_preserves_fixed_corner() {
        for angle in [0., std::f64::consts::FRAC_PI_4] {
            let mut scene = Scene::default();
            let shape = scene
                .add_table(Table::new(3, 3).unwrap(), Rect::new(200., 200., 440., 305.))
                .unwrap();
            assert_eq!(shape.kind, ShapeKind::Table);
            scene.set_shape_angle(shape.id, angle);
            let original = scene.shapes()[0];
            let local = original.bounds;
            let world = |p| transform::rotate_point(p, local.center(), angle);
            let anchor = world(Point::new(local.x1, local.y1));
            let resize = ResizeDrag {
                original,
                target: ResizeTarget::Corner(Corner::BottomRight),
                anchor,
                original_text_wrap: None,
                original_text_size: None,
            };
            let snapshot = scene.table(shape.id).unwrap().clone();
            let mut drag = TableDrag::new(original, anchor, TableDragKind::Outer(resize));
            let measure = |text: &str, _: Option<f64>| (text.len() as f64 * 10., 20.);
            assert!(drag.update(
                &mut scene,
                &snapshot,
                world(Point::new(local.x0 - 12., local.y1 + 15.)),
                measure
            ));
            let after = scene.shapes()[0];
            // The moving corner crossed the original left edge, so the unchanged
            // anchor is now the top-right corner of the resized rectangle.
            let fixed = world(Point::new(local.x0, local.y0));
            let actual = transform::rotate_point(
                Point::new(after.bounds.x1, after.bounds.y0),
                after.bounds.center(),
                angle,
            );
            assert!(
                fixed.distance(actual) < 1e-8,
                "angle={angle}: {fixed:?} -> {actual:?}"
            );
        }
    }
}
