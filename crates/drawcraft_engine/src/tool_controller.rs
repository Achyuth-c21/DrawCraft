//! Transient editing tools and selection: never serialized or retained in undo.
use super::{PenDraft, ResizeDrag, RotationDrag, SelectionDrag, TableDrag, VertexDrag};
use drawcraft_scene::{Point, Rect, ShapeKind, transform};

/// An in-progress drag, independent of committed scene objects.
#[derive(Clone, Copy, Debug)]
pub(super) struct ShapeDrag {
    // Store the chosen geometry once so preview and commit always agree.
    pub(super) kind: ShapeKind,
    pub(super) start: Point,
    pub(super) end: Point,
}

impl ShapeDrag {
    /// Normalize the bounds so drawing works in every drag direction.
    pub(super) fn bounds(self) -> Rect {
        let bounds = Rect::from_points(self.start, self.end);
        if self.kind != ShapeKind::Table {
            return bounds;
        }
        use drawcraft_scene::table::Table;
        // A tap keeps its approved default grid. A straight drag still needs
        // positive track extents; use the scene's existing per-track minima
        // for both the preview and commit rather than rejecting the zero axis.
        if self.start.distance(self.end) < 4. {
            Rect::from_origin_size(self.start, (240., 105.))
        } else {
            Rect::from_origin_size(
                bounds.origin(),
                (
                    bounds
                        .width()
                        .max(Table::MIN_COLUMN * Table::DEFAULT_COLUMNS as f64),
                    bounds
                        .height()
                        .max(Table::MIN_ROW * Table::DEFAULT_ROWS as f64),
                ),
            )
        }
    }
}

/// Tool state is separate from persistent document content and history.
#[derive(Default, Debug)]
pub(super) struct ToolController {
    pub(super) drag: Option<ShapeDrag>,
    // One live pen stroke accumulates points until release.
    pub(super) pen: Option<PenDraft>,
    pub(super) selected: Option<u64>,
    // Multi-selection is transient; a single member uses the existing selected ID.
    pub(super) multi_selected: Vec<u64>,
    // View-dependent handle metrics affect pointer hit testing only, never scene/history data.
    pub(super) selection_metrics: transform::SelectionMetrics,
    // Exactly one Select gesture can be active: a multi/single move or marquee.
    pub(super) movement: Option<SelectionDrag>,
    // Resize is a separate gesture so it never competes with dragging the whole object.
    pub(super) resizing: Option<ResizeDrag>,
    // An independent rotation gesture cannot compete with movement or resize.
    pub(super) rotating: Option<RotationDrag>,
    // Open paths edit a single real vertex at a time, separate from area resizing.
    pub(super) vertex: Option<VertexDrag>,
    // Snapshot a table at the beginning of a divider or extent resize.
    pub(super) table_drag: Option<TableDrag>,
    // Last pressed eraser sample bridges gaps between fast pointer events.
    pub(super) erase_anchor: Option<Point>,
    // The scene remains unchanged during a reversible erase stroke. Retain
    // its starting revision for reusable local preview textures.
    pub(super) erase_start_revision: Option<u64>,
    pub(super) erase_marks: std::collections::HashSet<u64>,
}

impl ToolController {
    /// Start a fresh draft; the facade handles selection cancellation first.
    pub(super) fn begin_shape(&mut self, kind: ShapeKind, point: Point) {
        self.cancel_shape();
        if kind == ShapeKind::Pen {
            self.pen = Some(PenDraft::new(point));
        } else {
            self.drag = Some(ShapeDrag {
                kind,
                start: point,
                end: point,
            });
        }
    }

    /// Pointer samples only affect the draft, never committed scene pixels.
    pub(super) fn update_shape(&mut self, point: Point) {
        if let Some(pen) = &mut self.pen {
            pen.sample(point);
        } else if let Some(drag) = &mut self.drag
            && point.is_finite()
            && drag.end != point
        {
            drag.end = point;
        }
    }

    pub(super) fn cancel_shape(&mut self) {
        self.pen = None;
        self.drag = None;
    }
}
