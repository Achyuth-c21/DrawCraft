//! Shared shape editing commands. No desktop or rendering dependency.

use drawcraft_scene::{
    Attachment, ImageAsset, Point, Rect, Scene, Shape, ShapeKind,
    segment::{PathHandle, Segment, hit_handle_at_radius},
    transform,
};
// Isolate endpoint editing; area shape resizing remains unchanged.
mod path_edit;
// Keep freehand sampling separate from the original start/end drag.
mod pen;
use path_edit::VertexDrag;
use pen::PenDraft;

mod resize;
// Table-specific track resize logic stays out of the ordinary shape dispatcher.
mod table_edit;
// Whole-object erasure reuses scene hit testing and deletion, not UI-owned geometry.
mod eraser;
// Store completed document actions in the shared headless engine.
mod history;
// The selection drag enum shares the existing movement path; it is not a second interaction system.
mod multi_selection;
// Library insertion is one shared undoable engine operation.
mod library;
// Direct object-ID operations share the scene and history with pointer gestures.
mod commands;
pub use commands::DocumentCommand;
// Test connected arrows through the same gestures as the desktop.
#[cfg(test)]
mod connector_tests;
use drawcraft_scene::table::{Divider, MeasureText};
use multi_selection::SelectionDrag;
use table_edit::{TableDrag, TableDragKind};
// Keep rotation calculation separate from the existing move and resize code.
mod rotate;
use resize::ResizeDrag;
use rotate::RotationDrag;

/// An in-progress drag, independent of committed scene objects.
#[derive(Clone, Copy, Debug)]
struct ShapeDrag {
    // Store the chosen geometry once so preview and commit always agree.
    kind: ShapeKind,
    start: Point,
    end: Point,
}

impl ShapeDrag {
    /// Normalize the bounds so drawing works in every drag direction.
    fn bounds(self) -> Rect {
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

/// Owns the scene, selection and transient drawing/editing gestures.
#[derive(Default, Debug)]
pub struct Engine {
    scene: Scene,
    // Undo and redo retain only completed edits.
    history: history::History,
    drag: Option<ShapeDrag>,
    // One live pen stroke accumulates points until release.
    pen: Option<PenDraft>,
    revision: u64,
    // Count live-preview geometry updates separately so static layers can stay cached.
    live_motion_revision: u64,
    selected: Option<u64>,
    // Multi-selection is transient; a single member uses the existing selected ID.
    multi_selected: Vec<u64>,
    // View-dependent handle metrics affect pointer hit testing only, never scene/history data.
    selection_metrics: transform::SelectionMetrics,
    // Exactly one Select gesture can be active: a multi/single move or marquee.
    movement: Option<SelectionDrag>,
    // Resize is a separate gesture so it never competes with dragging the whole object.
    resizing: Option<ResizeDrag>,
    // An independent rotation gesture cannot compete with movement or resize.
    rotating: Option<RotationDrag>,
    // Open paths edit a single real vertex at a time, separate from area resizing.
    vertex: Option<VertexDrag>,
    // Snapshot a table at the beginning of a divider or extent resize.
    table_drag: Option<TableDrag>,
    // Last pressed eraser sample bridges gaps between fast pointer events.
    erase_anchor: Option<Point>,
    // The scene remains unchanged during a reversible erase stroke. Retain
    // its starting revision for reusable local preview textures.
    erase_start_revision: Option<u64>,
    erase_marks: std::collections::HashSet<u64>,
}

impl Engine {
    /// Install a completely validated document and reset transient state and history.
    pub fn open_scene(&mut self, scene: Scene) -> Result<(), String> {
        scene.validate()?;
        // Preserve a fresh render key even if this session has the same revision as the old one.
        let revision = self.revision.wrapping_add(1);
        *self = Self {
            scene,
            revision,
            ..Self::default()
        };
        Ok(())
    }

    /// Committed scene data used by rendering and future CLI operations.
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Changes when the cached raster layer changes; live pen samples use a separate overlay.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Revision for stationary layers around a live selected object or draft.
    /// Geometry changes of the live object do not invalidate surrounding layers.
    pub fn interaction_layer_revision(&self) -> u64 {
        self.revision.wrapping_sub(self.live_motion_revision)
    }

    /// Advance the full-scene revision, preserving stationary layers when they are unchanged.
    fn transform_changed(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        // A connected arrow belongs to a surrounding render layer, not just the selected object.
        // Invalidate that layer only when an attachment actually moved.
        // Drafts no longer call this committed-transform path.
        if !self.scene.refresh_connectors() {
            self.live_motion_revision = self.live_motion_revision.wrapping_add(1);
        }
    }

    /// Report a segment draft before it has enough length for a drawable preview.
    pub fn is_segment_drawing(&self) -> bool {
        self.drag.is_some_and(|drag| drag.kind.is_segment())
    }

    /// Every pointer-drawn shape can be painted over the stationary canvas cache.
    pub fn is_shape_drawing(&self) -> bool {
        self.drag.is_some()
    }

    /// Snap arrow endpoints to the same shape anchors for preview and commit.
    /// Magnetic feedback is the endpoint movement itself; no separate marker is needed.
    fn draft_segment(&self, drag: ShapeDrag) -> (Segment, [Option<Attachment>; 2]) {
        let raw = Segment {
            start: drag.start,
            end: drag.end,
        };
        if drag.kind != ShapeKind::Arrow {
            return (raw, [None, None]);
        }
        // Use logical screen points so zoom doesn't make anchors too hard or easy to reach.
        let radius = self.selection_metrics.world_size(12.);
        let (start, from) = self.scene.snap_anchor(raw.start, radius);
        let (end, to) = self.scene.snap_anchor(raw.end, radius);
        let snapped = Segment { start, end };
        // A drag to the identical anchor must not create an invisible arrow.
        if snapped.geometry().is_some() && raw.geometry().is_some() {
            (snapped, [from, to])
        } else {
            (raw, [None, None])
        }
    }

    /// The preview includes the directed angle so open shapes face the drag direction.
    pub fn preview(&self) -> Option<(ShapeKind, Rect, f64)> {
        let drag = self.drag?;
        if drag.kind.is_segment() {
            // Use the snapped endpoints so what appears during drawing matches the saved arrow.
            let (bounds, angle) = self.draft_segment(drag).0.geometry()?;
            Some((drag.kind, bounds, angle))
        } else {
            // Area and table drafts share normalized bounds and an unrotated preview.
            Some((drag.kind, drag.bounds(), 0.))
        }
    }

    /// Place a decoded image through the shared scene and select it for immediate transforms.
    pub fn add_image(&mut self, asset: ImageAsset, bounds: Rect) -> Option<Shape> {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        let shape = self.scene.add_image(asset, bounds)?;
        self.history.record(before, &self.scene);
        // Creating a new object replaces the previous selection.
        self.clear_multi_selection();
        self.selected = Some(shape.id);
        self.revision = self.revision.wrapping_add(1);
        Some(shape)
    }

    /// Apply a completed appearance edit through the same undo/redo path as geometry.
    pub fn set_object_style(&mut self, id: u64, style: drawcraft_scene::ObjectStyle) -> bool {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        if !self.scene.set_style(id, style) {
            return false;
        }
        self.history.record(before, &self.scene);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Reflow styled standalone text through the caller's shared layout measurement.
    pub fn set_text_format(
        &mut self,
        id: u64,
        style: drawcraft_scene::ObjectStyle,
        measure: fn(&str, Option<f64>, drawcraft_scene::style::TextFormat) -> (f64, f64),
    ) -> bool {
        if !style.valid() {
            return false;
        }
        self.cancel_selection_drag();
        let Some(shape) = self
            .scene
            .shapes()
            .iter()
            .find(|s| s.id == id && s.kind == ShapeKind::Text)
            .copied()
        else {
            return false;
        };
        let Some(text) = self.scene.text(id) else {
            return false;
        };
        let wrap = self.scene.text_wraps(id).then_some(shape.bounds.width());
        let (w, h) = measure(text, wrap, style.text);
        let before = self.scene.clone();
        if !self.scene.set_style(id, style) {
            return false;
        }
        let bounds = Rect::from_origin_size(
            shape.bounds.origin(),
            (wrap.map_or(w, |width| width.max(w)), h),
        );
        // Changing dimensions moves the rotation center. Match the existing
        // table reflow policy by translating the new center so the visible
        // rotated top-left stays fixed, rather than shifting the paragraph.
        self.scene.set_shape_bounds(
            id,
            transform::reflow_bounds(shape.bounds, bounds, shape.angle),
        );
        self.history.record(before, &self.scene);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Insert a table via the same scene used by desktop and headless editing.
    pub fn add_table(&mut self, rows: usize, columns: usize, bounds: Rect) -> Option<Shape> {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        let shape = self
            .scene
            .add_table(drawcraft_scene::table::Table::new(rows, columns)?, bounds)?;
        self.history.record(before, &self.scene);
        // Creating a new object replaces the previous selection.
        self.clear_multi_selection();
        self.selected = Some(shape.id);
        self.revision = self.revision.wrapping_add(1);
        Some(shape)
    }

    /// Change table row/column counts as a single reversible engine command.
    pub fn set_table_dimensions(
        &mut self,
        id: u64,
        rows: usize,
        cols: usize,
        measure: MeasureText,
    ) -> bool {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        if !self
            .scene
            .update_table(id, |t| t.set_dimensions(rows, cols, measure))
        {
            return false;
        }
        self.history.record(before, &self.scene);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Edit one cell and reflow its column and affected row heights without changing adjacent content.
    pub fn edit_table_cell(
        &mut self,
        id: u64,
        row: usize,
        col: usize,
        text: String,
        measure: MeasureText,
    ) -> bool {
        // Native cell sessions already own a snapshot; direct engine commands record individually.
        let before = self
            .history
            .cell_start
            .is_none()
            .then(|| self.scene.clone());
        if !self
            .scene
            .update_table(id, |table| table.edit(row, col, text, measure))
        {
            return false;
        }
        if let Some(before) = before {
            self.history.record(before, &self.scene);
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Cancel a live table edit by restoring its full press-time geometry and sizing policy.
    pub fn restore_table_edit(&mut self, shape: Shape, table: drawcraft_scene::table::Table) {
        // Escape cancels only a still-active session. An unrelated recorded mutation
        // may have already closed it; restoring an obsolete cell snapshot would then
        // undo completed work outside the transaction.
        if self.history.cell_start.take().is_none() {
            return;
        }
        if self.scene.restore_table(shape, table) {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Create text through the shared scene, using measured bounds from the text layout engine.
    pub fn add_text(&mut self, text: String, bounds: Rect) -> Option<Shape> {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        let shape = self.scene.add_text(text, bounds)?;
        self.history.record(before, &self.scene);
        // Creating a new object replaces the previous selection.
        self.clear_multi_selection();
        self.selected = Some(shape.id);
        self.revision = self.revision.wrapping_add(1);
        Some(shape)
    }

    /// Edit text in place, retaining its scene ID and existing transform.
    pub fn edit_text(&mut self, id: u64, text: String, bounds: Rect) -> bool {
        self.cancel_selection_drag();
        let before = self.scene.clone();
        if !self.scene.set_text(id, text, bounds) {
            // An unchanged edit is still a completed selection gesture; restore
            // the existing object's handles without recording a fake mutation.
            if self.scene.text(id).is_some() {
                self.clear_multi_selection();
                self.selected = Some(id);
            }
            return false;
        }
        self.history.record(before, &self.scene);
        // A text edit selects the edited object, not the previous set.
        self.clear_multi_selection();
        self.selected = self.scene.text(id).map(|_| id);
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Borrow the live freehand stroke for preview without cloning the samples.
    pub fn pen_preview(&self) -> Option<&[Point]> {
        self.pen.as_ref().map(PenDraft::points)
    }

    /// A mouse press starts a transient gesture in canvas coordinates.
    pub fn begin_shape(&mut self, kind: ShapeKind, point: Point) {
        if point.is_finite() {
            // Cancel either kind of selection drag before starting a new shape.
            self.cancel_selection_drag();
            // Selection chrome and the transient draft are separate from committed ink.
            self.selected = None;
            self.clear_multi_selection();
            // Pen accumulates an entire path; other tools retain their existing single drag.
            self.cancel_shape();
            if kind == ShapeKind::Pen {
                self.pen = Some(PenDraft::new(point));
                // Freehand, like other drafts, is painted directly above the committed scene.
                return;
            }
            self.drag = Some(ShapeDrag {
                // Capture the selected geometry at press time; changing tools cannot change this draft.
                kind,
                start: point,
                end: point,
            });
        }
    }

    /// Pointer movement updates only the draft, never the saved scene.
    pub fn update_shape(&mut self, point: Point) {
        // Capture every changed sample, but never rebuild the full scene texture while writing.
        if let Some(pen) = &mut self.pen {
            pen.sample(point);
            return;
        }
        if let Some(drag) = &mut self.drag
            && point.is_finite()
            && drag.end != point
        {
            drag.end = point;
            // The preview reads this draft directly; no scene pixels or connectors change.
        }
    }

    /// A release commits exactly one shape; a click without area does not.
    pub fn finish_shape(&mut self) -> Option<Shape> {
        if let Some(pen) = self.pen.take() {
            return self.commit_pen(pen.finish());
        }
        let drag = self.drag.take()?;
        self.commit_shape(drag)
    }

    /// Commit final geometry independently of a GUI pointer session. Both a
    /// completed tool gesture and a headless creation command use this path.
    fn commit_shape(&mut self, drag: ShapeDrag) -> Option<Shape> {
        // Reject incomplete gestures before copying the committed scene for undo.
        // The scene constructors remain authoritative for insertion and ID allocation.
        let (rectangle, before) = if drag.kind.is_segment() {
            // Preserve endpoint order (including horizontal, vertical and reverse drags).
            let (segment, attachments) = self.draft_segment(drag);
            segment.geometry()?;
            let before = self.scene.clone();
            let shape = self.scene.add_segment(drag.kind, segment)?;
            // Attach both ends in the same undoable edit, never as a separate history entry.
            self.scene.set_attachments(shape.id, attachments);
            (shape, before)
        } else {
            // Shared draft bounds already encode the table default and minimum extents.
            let bounds = drag.bounds();
            if !bounds.is_finite() || bounds.width() <= 0. || bounds.height() <= 0. {
                return None;
            }
            let before = self.scene.clone();
            let shape = if drag.kind == ShapeKind::Table {
                use drawcraft_scene::table::Table;
                self.scene.add_table(
                    Table::new(Table::DEFAULT_ROWS, Table::DEFAULT_COLUMNS)?,
                    bounds,
                )?
            } else {
                self.scene.add_shape(drag.kind, bounds)?
            };
            (shape, before)
        };
        // A rejected tap never reaches here, so only actual new ink invalidates
        // the stationary texture. The new object is immediately selected.
        self.revision = self.revision.wrapping_add(1);
        self.history.record(before, &self.scene);
        self.selected = Some(rectangle.id);
        Some(rectangle)
    }

    /// Preserve uninterrupted pen writing: one stroke, one history entry,
    /// without selecting the new stroke. Direct pen commands use this too.
    fn commit_pen(&mut self, points: Vec<Point>) -> Option<Shape> {
        let before = self.scene.clone();
        let shape = self.scene.add_pen(points)?;
        self.revision = self.revision.wrapping_add(1);
        self.history.record(before, &self.scene);
        Some(shape)
    }

    /// Escape, a tool change, or loss of focus discards only the draft gesture.
    pub fn cancel_shape(&mut self) {
        // Both drafts are transient overlays; discarding them leaves committed ink unchanged.
        self.pen = None;
        self.drag = None;
    }
}

impl Engine {
    /// The selected object ID, used only for the visible selection overlay.
    pub fn selected(&self) -> Option<u64> {
        self.selected
    }

    /// Update the pointer grab geometry to match fixed screen-space handles at the current zoom.
    /// Headless callers retain the default 100% behavior without setting any viewport state.
    pub fn set_selection_zoom(&mut self, zoom: f64) {
        self.selection_metrics = transform::SelectionMetrics::for_zoom(zoom);
    }

    /// Resolve the topmost body at the current selection zoom; headless defaults to 100%.
    pub fn shape_at(&self, point: Point) -> Option<Shape> {
        self.scene
            .shape_at_with_metrics(point, self.selection_metrics)
    }

    /// Select the topmost object under the pointer and begin a potential move.
    /// Pressing an empty area clears the selection without changing the scene.
    pub fn begin_selection(&mut self, point: Point) {
        if !point.is_finite() {
            return;
        }
        self.cancel_selection_drag();
        self.begin_selection_gesture(point);
        // Press identifies the gesture, not a document mutation. Each active
        // transform captures its undo snapshot only before real movement.
    }

    /// Resolve the press without changing document geometry or history.
    fn begin_selection_gesture(&mut self, point: Point) {
        // Check handles before ordinary hit testing; they sit outside the shape itself.
        // The collective rotation handle lives above the box and must win before deselection.
        if self.start_collective_rotation(point) {
            return;
        }
        // The collective box takes priority over every individual hit area within it.
        if self
            .multi_selection_box()
            .is_some_and(|bounds| bounds.contains(point))
        {
            self.start_collective_move(point);
            return;
        }
        // Selection chrome lives above cached ink, not inside it. Replacing the
        // selected IDs must not invalidate a texture containing unchanged geometry.
        self.clear_multi_selection();
        if let Some(original) = self
            .scene
            .shapes()
            .iter()
            .find(|r| Some(r.id) == self.selected)
            .copied()
        {
            // Hit-test the fixed-size screen handles in local world axes, even after rotation.
            let local = transform::rotate_point(point, original.bounds.center(), -original.angle);
            // An interior table divider consumes the gesture before whole-object movement.
            if original.kind == ShapeKind::Table
                && self
                    .selection_metrics
                    .with_ink(original.kind, self.scene.style(original.id))
                    .hit_resize_handle(original.bounds, local)
                    .is_none()
                && let Some(table) = self.scene.table(original.id)
                && let Some(divider) = table.divider_at(original, point, self.selection_metrics)
            {
                self.table_drag = Some(TableDrag::new(
                    original,
                    point,
                    TableDragKind::Divider(divider),
                ));
                return;
            }
            // Both vertices and midpoints can be grabbed; moving a midpoint inserts a new vertex.
            if original.kind.is_segment() {
                let points = self.scene.segment_points(original);
                if let Some(handle) = hit_handle_at_radius(
                    &points,
                    point,
                    self.selection_metrics
                        .world_size(transform::HANDLE_HIT_RADIUS),
                ) {
                    // Capture the original path before either kind of drag. A real vertex
                    // responds immediately; a midpoint waits for movement before inserting.
                    self.vertex = Some(VertexDrag {
                        original,
                        points,
                        target: handle,
                        started: matches!(handle, PathHandle::Vertex(_)),
                        anchor: point,
                        // Match the native egui default maximum click distance
                        // in logical screen points, not an arbitrary world distance.
                        click_slop: self.selection_metrics.world_size(6.),
                    });
                    return;
                }
            } else if let Some(target) = self.shape_resize_target(original, local) {
                let resize = ResizeDrag {
                    original,
                    target,
                    anchor: point,
                    original_text_wrap: (original.kind == ShapeKind::Text)
                        .then(|| self.scene.text_wraps(original.id)),
                    original_text_size: (original.kind == ShapeKind::Text)
                        .then(|| self.scene.style(original.id).text.size),
                };
                if original.kind == ShapeKind::Table && self.scene.table(original.id).is_some() {
                    self.table_drag = Some(TableDrag::new(
                        original,
                        point,
                        TableDragKind::Outer(resize),
                    ));
                } else {
                    self.resizing = Some(resize);
                }
                return;
            }
            // The rotation handle starts a center-pivot rotation gesture.
            // The rotation circle remains only for closed area shapes.
            if !original.kind.is_segment()
                && self
                    .selection_metrics
                    .with_ink(original.kind, self.scene.style(original.id))
                    .rotation_handle(original.bounds)
                    .distance(local)
                    <= self
                        .selection_metrics
                        .world_size(transform::HANDLE_HIT_RADIUS)
            {
                self.rotating = Some(RotationDrag::new(original, point));
                return;
            }
        }
        // A member hit selects the whole persistent group, before the table-divider path.
        // Reuse the collective gesture instead of introducing a separate movement model.
        if let Some(group) = self
            .shape_at(point)
            .and_then(|shape| self.scene.group_of(shape.id))
        {
            self.multi_selected = group.to_vec();
            self.selected = None;
            // Persistent group selection affects only overlay chrome.
            self.start_collective_move(point);
            return;
        }
        // A border just outside an unselected table can be grabbed directly as well.
        if let Some((original, divider)) = self.table_divider_hit(point)
            && self.scene.table(original.id).is_some()
        {
            // The interaction-layer key already identifies the selected object.
            self.selected = Some(original.id);
            self.table_drag = Some(TableDrag::new(
                original,
                point,
                TableDragKind::Divider(divider),
            ));
            return;
        }
        // Use the scene's shape-aware hit test; stacking order is still last drawn wins.
        let hit = self.shape_at(point);
        let selected = hit.map(|rectangle| rectangle.id);
        self.selected = selected;
        // A normal object hit uses the same move variant as a multi-selection;
        // a press on empty canvas starts a marquee without creating scene content.
        self.movement = Some(match hit {
            Some(original) => SelectionDrag::Move {
                anchor: point,
                originals: vec![original],
                start_revision: self.revision,
            },
            None => SelectionDrag::Marquee {
                anchor: point,
                pointer: point,
            },
        });
    }

    /// Update the sole active Select gesture; all move targets share the same anchor delta.
    pub fn update_move(&mut self, point: Point) {
        if !point.is_finite() {
            return;
        }
        match &mut self.movement {
            Some(SelectionDrag::Marquee { pointer, .. }) => {
                // Only the transient outline changes; the drawing stays untouched.
                *pointer = point;
            }
            Some(SelectionDrag::Move {
                anchor, originals, ..
            }) => {
                let delta = point - *anchor;
                // A click or equal-coordinate sample cannot modify geometry.
                // Delaying the snapshot until real movement avoids a full
                // document clone on selection while retaining press-time data.
                if self.history.selection_start.is_none() {
                    if delta.x == 0. && delta.y == 0. {
                        return;
                    }
                    self.history.selection_start = Some(self.scene.clone());
                }
                // A large group previously performed one linear scene search for every member.
                // Update ordinary geometry in one pass; attached paths retain their original vertices.
                let changed = if originals.len() == 1 {
                    let shape = originals[0];
                    if self.scene.attachments(shape.id) != [None, None]
                        && let Some(before) = &self.history.selection_start
                    {
                        self.scene.translate_connected(before, shape.id, delta)
                    } else {
                        self.scene.set_shape_bounds(shape.id, shape.bounds + delta)
                    }
                } else {
                    let mut changed = self.scene.transform_unconnected_shapes(originals, |shape| {
                        (shape.bounds + delta, None)
                    });
                    if self.scene.has_connectors()
                        && let Some(before) = &self.history.selection_start
                    {
                        for shape in originals
                            .iter()
                            .filter(|s| before.attachments(s.id) != [None, None])
                        {
                            changed |= self.scene.translate_connected(before, shape.id, delta);
                        }
                    }
                    changed
                };
                if changed {
                    // Single-object rendering can reuse its surrounding layers. Multiple
                    // objects alter several layers, so invalidate the existing scene cache.
                    if originals.len() == 1 {
                        self.transform_changed();
                    } else {
                        // Refresh only after every selected object has moved, independent of order.
                        self.scene.refresh_connectors();
                        self.revision = self.revision.wrapping_add(1);
                    }
                }
            }
            Some(SelectionDrag::Rotate {
                originals,
                center,
                bearing,
                delta,
                ..
            }) => {
                let offset = point - *center;
                if offset.hypot() < self.selection_metrics.world_size(1.) {
                    return;
                }
                // Derive each frame from the initial bearing, not the last rounded angle.
                let next = offset.y.atan2(offset.x) - *bearing;
                if next == *delta {
                    return;
                }
                if next == 0. {
                    // Returning to the press bearing is an exact no-op, including connectors.
                    if let Some(before) = self.history.selection_start.take() {
                        self.scene = before;
                        self.revision = self.revision.wrapping_add(1);
                    }
                    *delta = 0.;
                    return;
                }
                let moved_bounds = |shape: &Shape| {
                    let new_center = transform::rotate_point(shape.bounds.center(), *center, next);
                    Rect::from_center_size(new_center, shape.bounds.size())
                };
                // Check the complete set before mutation, so extreme geometry cannot cause
                // a partially applied group rotation.
                if originals.iter().any(|shape| {
                    let b = moved_bounds(shape);
                    !b.is_finite()
                        || !b.center().is_finite()
                        || b.width() <= 0.
                        || b.height() <= 0.
                        || !b.width().is_finite()
                        || !b.height().is_finite()
                }) {
                    return;
                }
                let before = self
                    .history
                    .selection_start
                    .get_or_insert_with(|| self.scene.clone());
                // Rotation uses the same linear-time batch path as collective movement.
                let mut changed = self.scene.transform_unconnected_shapes(originals, |shape| {
                    (
                        moved_bounds(&shape),
                        Some((shape.angle + next).rem_euclid(std::f64::consts::TAU)),
                    )
                });
                if before.has_connectors() {
                    for shape in originals
                        .iter()
                        .filter(|s| before.attachments(s.id) != [None, None])
                    {
                        changed |= self.scene.rotate_connected(before, shape.id, *center, next);
                    }
                }
                // Refresh attached arrows only after all target shapes have rotated.
                if changed {
                    self.scene.refresh_connectors();
                    self.revision = self.revision.wrapping_add(1);
                }
                *delta = next;
            }
            None => {}
        }
    }

    /// Release resolves a marquee or commits a complete move through the existing undo snapshot.
    pub fn finish_move(&mut self) {
        if let Some(SelectionDrag::Marquee { anchor, pointer }) = self.movement.take() {
            self.complete_marquee(Rect::from_points(anchor, pointer));
        }
        if let Some(before) = self.history.selection_start.take() {
            self.history.record(before, &self.scene);
        }
    }

    /// Cancel a marquee or restore the original bounds of every moved object.
    pub fn cancel_move(&mut self) {
        // Restore all rotated members and affected connectors atomically.
        if matches!(self.movement, Some(SelectionDrag::Rotate { .. })) {
            self.movement = None;
            if let Some(before) = self.history.selection_start.take()
                && self.scene != before
            {
                self.scene = before;
                self.revision = self.revision.wrapping_add(1);
            }
            return;
        }
        // Connected paths can change more than the selected object's bounds during a move.
        // Restore the already-captured scene snapshot instead of reconstructing affected paths.
        // Verify ownership before consuming the snapshot; a direct cancel_move
        // during resize must leave that gesture's undo state intact.
        if matches!(self.movement, Some(SelectionDrag::Move { .. }))
            && let Some(before) = self.history.selection_start.take()
            && (before.has_connectors() || self.scene.has_connectors())
        {
            self.movement = None;
            self.scene = before;
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        if let Some(SelectionDrag::Move { originals, .. }) = self.movement.take() {
            // Cancel restores press-time bounds using the same linear batch path.
            let changed = if originals.len() == 1 {
                self.scene
                    .set_shape_bounds(originals[0].id, originals[0].bounds)
            } else {
                self.scene
                    .transform_unconnected_shapes(&originals, |shape| (shape.bounds, None))
            };
            if changed {
                // Match live movement's cache policy when restoring geometry.
                if originals.len() == 1 {
                    self.transform_changed();
                } else {
                    self.revision = self.revision.wrapping_add(1);
                }
            }
        }
    }

    /// A transform owns the pointer until release or cancellation. A possible
    /// move owns it even before its first mutation and therefore its snapshot;
    /// marquee selection does not take over panel hover cursors.
    pub fn selection_transform_active(&self) -> bool {
        self.history.selection_start.is_some()
            || matches!(
                self.movement,
                Some(SelectionDrag::Move { .. } | SelectionDrag::Rotate { .. })
            )
    }

    /// Escape first cancels an unfinished selection gesture; a later idle
    /// Escape dismisses the selection. Explicit deselection remains separate.
    pub fn escape_selection(&mut self) {
        // A marquee has no history snapshot, but Escape must still cancel it
        // rather than treating it as an idle selection.
        if self.selection_transform_active() || self.marquee().is_some() {
            self.cancel_selection_drag();
        } else {
            self.clear_selection();
        }
    }

    /// Deselect without changing any committed geometry.
    pub fn clear_selection(&mut self) {
        // Escape cancels whichever selection gesture is active before deselecting.
        self.cancel_selection_drag();
        // Clearing chrome cannot change the committed ink. Cancellation above
        // still invalidates real geometry changes if a drag was active.
        self.selected = None;
        self.clear_multi_selection();
    }
}

impl Engine {
    /// Return the active resize target or hovered target, for directional desktop cursors.
    pub fn resize_target_at(&self, point: Point) -> Option<transform::ResizeTarget> {
        self.resizing.map(|drag| drag.target).or_else(|| {
            self.scene
                .shapes()
                .iter()
                .find(|r| Some(r.id) == self.selected)
                .and_then(|r| {
                    // The cursor must follow the rotated handles, not the old unrotated bounds.
                    // Segment endpoints have their own cursor; no invisible rectangular targets.
                    if r.kind.is_segment() {
                        return None;
                    }
                    self.shape_resize_target(
                        *r,
                        transform::rotate_point(point, r.bounds.center(), -r.angle),
                    )
                })
        })
    }

    /// Use identical resize targets for the cursor and press: text reflows
    /// horizontally, so its unsupported vertical edges must not start a drag.
    fn shape_resize_target(&self, shape: Shape, local: Point) -> Option<transform::ResizeTarget> {
        self.selection_metrics
            .with_ink(shape.kind, self.scene.style(shape.id))
            .hit_resize_target(shape.bounds, local)
            .filter(|target| {
                shape.kind != ShapeKind::Text
                    || !matches!(
                        target,
                        transform::ResizeTarget::Edge(
                            transform::Edge::Top | transform::Edge::Bottom
                        )
                    )
            })
    }

    /// Report whether an open path handle is hovered or a vertex is being dragged.
    pub fn endpoint_handle_at(&self, point: Point) -> bool {
        self.vertex.is_some()
            || self
                .scene
                .shapes()
                .iter()
                .find(|r| Some(r.id) == self.selected)
                .is_some_and(|r| {
                    r.kind.is_segment()
                        && hit_handle_at_radius(
                            &self.scene.segment_points(*r),
                            point,
                            self.selection_metrics
                                .world_size(transform::HANDLE_HIT_RADIUS),
                        )
                        .is_some()
                })
    }

    /// Identify a completed press on a still-unmoved midpoint before releasing
    /// the selection gesture. The desktop uses this to match the two clicks.
    pub fn pending_midpoint_click(&self) -> Option<(u64, usize)> {
        let drag = self.vertex.as_ref()?;
        if drag.started {
            return None;
        }
        let PathHandle::Midpoint(index) = drag.target else {
            return None;
        };
        Some((drag.original.id, index))
    }

    /// Double-clicking a midpoint creates a real vertex without moving either existing endpoint.
    pub fn insert_path_vertex_at(&mut self, point: Point) -> bool {
        let Some(shape) = self
            .scene
            .shapes()
            .iter()
            .find(|r| Some(r.id) == self.selected && r.kind.is_segment())
            .copied()
        else {
            return false;
        };
        let mut points = self.scene.segment_points(shape);
        let Some(PathHandle::Midpoint(index)) = hit_handle_at_radius(
            &points,
            point,
            self.selection_metrics
                .world_size(transform::HANDLE_HIT_RADIUS),
        ) else {
            return false;
        };
        let midpoint = points[index].midpoint(points[index + 1]);
        points.insert(index + 1, midpoint);
        let before = self.scene.clone();
        if self.scene.set_polyline(shape.id, &points) {
            self.history.record(before, &self.scene);
            // Inserting a midpoint changes only the selected path, not its surrounding layers.
            self.transform_changed();
            true
        } else {
            false
        }
    }

    /// Whether the rotation handle is hovered or currently being dragged.
    pub fn rotation_handle_at(&self, point: Point) -> bool {
        self.rotating.is_some()
            || matches!(self.movement, Some(SelectionDrag::Rotate { .. }))
            || self.collective_rotation_handle().is_some_and(|handle| {
                handle.distance(point)
                    <= self
                        .selection_metrics
                        .world_size(transform::HANDLE_HIT_RADIUS)
            })
            || self
                .scene
                .shapes()
                .iter()
                .find(|r| Some(r.id) == self.selected)
                .is_some_and(|r| {
                    // Open shapes have no separate rotation handle.
                    if r.kind.is_segment() {
                        return false;
                    }
                    let local = transform::rotate_point(point, r.bounds.center(), -r.angle);
                    self.selection_metrics
                        .with_ink(r.kind, self.scene.style(r.id))
                        .rotation_handle(r.bounds)
                        .distance(local)
                        <= self
                            .selection_metrics
                            .world_size(transform::HANDLE_HIT_RADIUS)
                })
    }

    /// The selected angle lets the app orient the resize cursor with the shape.
    pub fn selected_angle(&self) -> f64 {
        self.scene
            .shapes()
            .iter()
            .find(|r| Some(r.id) == self.selected)
            .map_or(0., |r| r.angle)
    }

    /// Resolve the active divider or the hovered topmost table using the same hit test as pointer-down.
    fn table_divider_hit(&self, point: Point) -> Option<(Shape, Divider)> {
        if let Some(drag) = &self.table_drag
            && let TableDragKind::Divider(divider) = drag.kind
        {
            let shape = *self
                .scene
                .shapes()
                .iter()
                .find(|s| s.id == drag.original.id)?;
            return Some((shape, divider));
        }
        let selected = self
            .scene
            .shapes()
            .iter()
            .find(|s| Some(s.id) == self.selected && s.kind == ShapeKind::Table)
            .copied();
        if let Some(shape) = selected {
            let local = transform::rotate_point(point, shape.bounds.center(), -shape.angle);
            if self
                .selection_metrics
                .hit_resize_handle(shape.bounds, local)
                .is_some()
            {
                return None;
            }
            if let Some(divider) =
                self.scene
                    .table(shape.id)?
                    .divider_at(shape, point, self.selection_metrics)
            {
                return Some((shape, divider));
            }
        }
        if let Some(shape) = self.shape_at(point) {
            if shape.kind != ShapeKind::Table || self.scene.group_of(shape.id).is_some() {
                return None;
            }
            return Some((
                shape,
                self.scene
                    .table(shape.id)?
                    .divider_at(shape, point, self.selection_metrics)?,
            ));
        }
        // If no object covers the point, allow the border's small outside grab area.
        self.scene
            .shapes()
            .iter()
            .rev()
            .filter(|s| s.kind == ShapeKind::Table && self.scene.group_of(s.id).is_none())
            .find_map(|shape| {
                self.scene
                    .table(shape.id)?
                    .divider_at(*shape, point, self.selection_metrics)
                    .map(|d| (*shape, d))
            })
    }

    /// Return the active or hovered divider for hit routing.
    pub fn table_divider_at(&self, point: Point) -> Option<Divider> {
        self.table_divider_hit(point).map(|(_, d)| d)
    }

    /// One geometry source supplies both the hover highlight and correctly rotated cursor.
    pub fn table_divider_guide(&self, point: Point) -> Option<(Divider, [Point; 2], f64)> {
        let (shape, divider) = self.table_divider_hit(point)?;
        let segment = self
            .scene
            .table(shape.id)?
            .divider_segment(shape, divider)?;
        Some((divider, segment, shape.angle))
    }

    /// Resize events in a frame can be coalesced for standalone text; the drag is anchor-relative.
    pub fn is_text_resizing(&self) -> bool {
        self.resizing
            .is_some_and(|drag| drag.original.kind == ShapeKind::Text)
    }

    /// Route content-driven table and standalone text resizing through the shared text measurement.
    pub fn update_selection_with_table(&mut self, point: Point, measure: MeasureText) {
        if let Some(drag) = &mut self.table_drag {
            if !drag.needs_update(point) {
                return;
            }
            // Capture the document once on motion and borrow its original
            // table tracks for every update, avoiding a duplicate table clone.
            let before = self
                .history
                .selection_start
                .get_or_insert_with(|| self.scene.clone());
            if let Some(snapshot) = before.table(drag.original.id)
                && drag.update(&mut self.scene, snapshot, point, measure)
            {
                // Only the selected table texture needs to change as tracks reflow.
                self.transform_changed();
            }
        } else if self.is_text_resizing() {
            // The legacy callback measures default-size text; normalize its
            // width and metrics when a corner requests a different font size.
            self.update_formatted_text_resize(point, |text, width, format| {
                let scale = f64::from(format.size)
                    / f64::from(drawcraft_scene::style::TextFormat::default().size);
                let (w, h) = measure(text, width.map(|w| w / scale));
                (w * scale, h * scale)
            });
        } else {
            self.update_selection_drag(point);
        }
    }

    /// Resize a formatted paragraph using its own font metrics rather than default sizing.
    pub fn update_formatted_text_resize(
        &mut self,
        point: Point,
        measure: impl Fn(&str, Option<f64>, drawcraft_scene::style::TextFormat) -> (f64, f64),
    ) {
        if let Some(drag) = self.resizing.filter(|d| d.original.kind == ShapeKind::Text) {
            if !point.is_finite() {
                return;
            }
            let Some(text) = self.scene.text(drag.original.id) else {
                return;
            };
            let mut style = self.scene.style(drag.original.id);
            if let Some((bounds, size, wrapped)) =
                drag.text_resize(point, text, style.text, measure)
                && bounds.is_finite()
                && bounds.width().is_finite()
                && bounds.height().is_finite()
                && bounds.width() > 0.
                && bounds.height() > 0.
                && bounds.center().is_finite()
            {
                // Capture only the first real change, including the original
                // font style and wrap policy. Every sample uses press-time size.
                if self.history.selection_start.is_none() {
                    if bounds == drag.original.bounds
                        && size == drag.original_text_size.unwrap_or(style.text.size)
                        && wrapped == drag.original_text_wrap.unwrap_or(false)
                    {
                        return;
                    }
                    self.history.selection_start = Some(self.scene.clone());
                }
                style.text.size = size;
                let changed = self.scene.set_shape_bounds(drag.original.id, bounds);
                let mode = self.scene.set_text_wrap(drag.original.id, wrapped);
                let format_changed = self.scene.set_style(drag.original.id, style);
                if changed || mode || format_changed {
                    self.transform_changed();
                }
            }
        }
    }

    /// Dispatch pointer movement to the active editing gesture without mixing move and resize.
    pub fn update_selection_drag(&mut self, point: Point) {
        // Vertex edits change the path; area shapes keep their existing dispatch.
        if let Some(drag) = &mut self.vertex {
            // An endpoint back at its press position restores the exact saved
            // path and bindings, even when it was a valid frozen short segment.
            // A midpoint that has started inserting retains its existing behavior.
            if point == drag.anchor && matches!(drag.target, PathHandle::Vertex(_)) {
                self.restore_transform_snapshot();
                return;
            }
            // The midpoint may return no path until the pointer has actually moved.
            if point.is_finite()
                && let Some(mut points) = drag.points(point)
            {
                let id = drag.original.id;
                let mut anchors = self.scene.attachments(id);
                // Dragging an arrow endpoint can attach, change target or detach it.
                // Interior vertices and midpoint insertion preserve existing bindings.
                if drag.original.kind == ShapeKind::Arrow
                    && let PathHandle::Vertex(index) = drag.target
                    && (index == 0 || index + 1 == points.len())
                {
                    let end = usize::from(index != 0);
                    let (snapped, anchor) = self
                        .scene
                        .snap_anchor(points[index], self.selection_metrics.world_size(12.));
                    points[index] = snapped;
                    anchors[end] = anchor;
                }
                // Reject invalid manual paths before changing bindings; a no-op click never detaches.
                if points.iter().all(|p| p.is_finite())
                    && points.windows(2).all(|p| {
                        let distance = p[0].distance(p[1]);
                        distance.is_finite() && distance >= 2.
                    })
                {
                    // Invalid paths and unstarted midpoint clicks never copy the scene.
                    // Capture bindings and geometry together before the first valid edit.
                    if self.history.selection_start.is_none() {
                        if points == drag.points && anchors == self.scene.attachments(id) {
                            return;
                        }
                        self.history.selection_start = Some(self.scene.clone());
                    }
                    let changed = self.scene.set_polyline(id, &points)
                        | self.scene.set_attachments(id, anchors);
                    if changed {
                        self.transform_changed();
                    }
                }
            }
        } else if let Some(drag) = self.rotating {
            if let Some(angle) = drag.angle(point) {
                // The first real rotation captures the entire before-state,
                // including any attached connectors; a stationary click is free.
                if self.history.selection_start.is_none() {
                    if angle == drag.original.angle {
                        return;
                    }
                    self.history.selection_start = Some(self.scene.clone());
                }
                if self.scene.set_shape_angle(drag.original.id, angle) {
                    self.transform_changed();
                }
            }
        } else if let Some(drag) = self.resizing {
            // Text width must use update_selection_with_table with a font measurement callback.
            if drag.original.kind != ShapeKind::Text && point.is_finite() {
                let bounds = drag.bounds(point);
                // Save history only when a real resize changes the bounds.
                if self.history.selection_start.is_none() {
                    if bounds == drag.original.bounds {
                        return;
                    }
                    self.history.selection_start = Some(self.scene.clone());
                }
                if self.scene.set_shape_bounds(drag.original.id, bounds) {
                    self.transform_changed();
                }
            }
        } else {
            self.update_move(point);
        }
    }

    /// Finish either a move or resize without affecting the selected object ID.
    pub fn finish_selection_drag(&mut self) {
        self.finish_move();
        self.resizing = None;
        self.table_drag = None;
        // End the vertex drag on release, preserving the selected ID.
        self.vertex = None;
        // End rotation on the same pointer release as the other transforms.
        self.rotating = None;
    }

    /// Restore an exact saved vertex/table edit without reconstructing payloads.
    /// Local-only changes keep stationary textures; connected edits invalidate them.
    fn restore_transform_snapshot(&mut self) {
        if let Some(before) = self.history.selection_start.take()
            && self.scene != before
        {
            let connected = before.has_connectors() || self.scene.has_connectors();
            self.scene = before;
            if connected {
                self.revision = self.revision.wrapping_add(1);
            } else {
                self.transform_changed();
            }
        }
    }

    /// Restore the original bounds if the resize is canceled, just as with movement.
    pub fn cancel_selection_drag(&mut self) {
        if self.vertex.take().is_some() || self.table_drag.take().is_some() {
            // No-motion clicks have no snapshot, so cancellation cannot mutate the scene.
            self.restore_transform_snapshot();
            return;
        }
        // Text scaling changes style as well as geometry. The existing
        // transform snapshot restores both, including related connectors.
        if self.is_text_resizing() {
            self.resizing = None;
            self.restore_transform_snapshot();
            return;
        }
        // An endpoint may now reference a different object, or a target transform may have
        // changed other paths. Restore all affected data atomically from the existing snapshot.
        if self
            .history
            .selection_start
            .as_ref()
            .is_some_and(|before| before.has_connectors() || self.scene.has_connectors())
            && let Some(before) = self.history.selection_start.take()
        {
            self.movement = None;
            self.table_drag = None;
            self.vertex = None;
            self.rotating = None;
            self.resizing = None;
            if self.scene != before {
                self.scene = before;
                self.revision = self.revision.wrapping_add(1);
            }
            return;
        }
        self.cancel_move();
        // Escape or lost focus restores the original angle as well as canceling geometry edits.
        if let Some(drag) = self.rotating.take()
            && self
                .scene
                .set_shape_angle(drag.original.id, drag.original.angle)
        {
            // Canceling a live object transform also leaves the other layers unchanged.
            self.transform_changed();
        }
        // Text resize cancellation restored the complete snapshot above.
        if let Some(drag) = self.resizing.take()
            && self
                .scene
                .set_shape_bounds(drag.original.id, drag.original.bounds)
        {
            self.transform_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Existing tests explicitly choose Rectangle to preserve every previous regression case.
    /// Draw in reverse direction and commit only upon release.
    #[test]
    fn drag_preview_then_commit() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(100., 80.));
        engine.update_shape(Point::new(20., 30.));
        let bounds = Rect::new(20., 30., 100., 80.);
        // Include zero angle to preserve the original unrotated rectangle preview.
        assert_eq!(engine.preview(), Some((ShapeKind::Rectangle, bounds, 0.)));
        assert!(engine.scene().shapes().is_empty());
        assert_eq!(engine.finish_shape().unwrap().bounds, bounds);
        assert_eq!(engine.scene().shapes().len(), 1);
        assert!(engine.preview().is_none());
    }

    /// Clicks and canceled drags leave existing scene data untouched.
    #[test]
    fn click_and_cancel_do_not_create_shapes() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::ZERO);
        assert!(engine.finish_shape().is_none());
        engine.begin_shape(ShapeKind::Rectangle, Point::ZERO);
        engine.update_shape(Point::new(40., 50.));
        engine.cancel_shape();
        assert!(engine.finish_shape().is_none());
        assert!(engine.scene().shapes().is_empty());
    }

    /// Reject incomplete area and segment drafts without losing the existing redo branch.
    #[test]
    fn rejected_drawing_gestures_preserve_scene_revision_and_redo() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::ZERO);
        engine.update_shape(Point::new(100., 100.));
        engine.finish_shape().unwrap();
        engine.begin_shape(ShapeKind::Line, Point::new(200., 200.));
        engine.update_shape(Point::new(250., 200.));
        engine.finish_shape().unwrap();
        let completed = engine.scene().clone();
        assert!(engine.undo());
        let before = engine.scene().clone();
        let revision = engine.revision();
        for (kind, end) in [
            (ShapeKind::Rectangle, Point::new(300., 300.)),
            (ShapeKind::Triangle, Point::new(340., 300.)),
            (ShapeKind::Line, Point::new(301., 300.)),
            (ShapeKind::Arrow, Point::new(300., 300.)),
        ] {
            engine.begin_shape(kind, Point::new(300., 300.));
            engine.update_shape(end);
            assert!(engine.finish_shape().is_none(), "{kind:?}");
            assert_eq!(engine.scene(), &before);
            assert_eq!(engine.revision(), revision);
            assert!(engine.can_redo());
        }
        assert!(engine.redo());
        assert_eq!(engine.scene(), &completed);
    }

    /// Overlapping rectangles select the topmost ID and movement preserves dimensions.
    #[test]
    fn select_and_move_topmost_rectangle() {
        let mut engine = Engine::default();
        for (start, end) in [
            (Point::ZERO, Point::new(50., 50.)),
            (Point::new(10., 10.), Point::new(30., 30.)),
        ] {
            engine.begin_shape(ShapeKind::Rectangle, start);
            engine.update_shape(end);
            engine.finish_shape().unwrap();
        }
        let original = engine.scene().shapes()[1];
        assert_eq!(engine.selected(), Some(original.id));
        engine.begin_selection(Point::new(20., 20.));
        engine.update_move(Point::new(120., 80.));
        engine.finish_move();
        let moved = engine.scene().shapes()[1];
        assert_eq!(moved.id, original.id);
        assert_eq!(moved.bounds, Rect::new(110., 70., 130., 90.));
        assert_eq!(
            engine.scene().shapes()[0].bounds,
            Rect::new(0., 0., 50., 50.)
        );
        engine.begin_selection(Point::new(500., 500.));
        assert_eq!(engine.selected(), None);
    }

    /// Canceling a move restores the shape instead of accidentally committing it.
    #[test]
    fn cancel_move_restores_original_bounds() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::ZERO);
        engine.update_shape(Point::new(50., 50.));
        let original = engine.finish_shape().unwrap();
        engine.begin_selection(Point::new(10., 10.));
        engine.update_move(Point::new(100., 100.));
        engine.cancel_move();
        assert_eq!(engine.scene().shapes(), &[original]);
    }

    /// All four handles resize from the opposite corner; the selected ID remains unchanged.
    #[test]
    fn resize_corners_keep_opposite_corner_fixed() {
        for corner in transform::Corner::ALL {
            let mut engine = Engine::default();
            engine.begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
            engine.update_shape(Point::new(200., 200.));
            let original = engine.finish_shape().unwrap();
            let handle = transform::corner_handle(original.bounds, corner);
            let fixed = corner.opposite().point(original.bounds);
            let original_corner = corner.point(original.bounds);
            let delta = (original_corner - fixed) * 0.5;
            engine.begin_selection(handle);
            engine.update_selection_drag(handle + delta);
            engine.finish_selection_drag();
            let resized = engine.scene().shapes()[0];
            assert_eq!(resized.id, original.id);
            assert_eq!(corner.opposite().point(resized.bounds), fixed);
            assert_eq!(resized.bounds.width(), 150.);
            assert_eq!(resized.bounds.height(), 150.);
            assert_eq!(engine.selected(), Some(original.id));
        }
    }

    /// Actual corner, rotation and open-path hits use a constant seven-screen-point tolerance.
    #[test]
    fn selection_handle_hits_stay_screen_sized_at_every_zoom() {
        for zoom in [0.25, 1., 5.] {
            let mut engine = Engine::default();
            engine.set_selection_zoom(zoom);
            let metrics = transform::SelectionMetrics::for_zoom(zoom).with_ink(
                ShapeKind::Rectangle,
                drawcraft_scene::ObjectStyle::default(),
            );
            engine.begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
            engine.update_shape(Point::new(300., 240.));
            let original = engine.finish_shape().unwrap();
            let corner = transform::Corner::BottomRight;
            let center = metrics.corner_handle(original.bounds, corner);
            // Six screen points away is still a corner hit; eight is outside the grab radius.
            let within = center + (Point::new(6. / zoom, 0.) - Point::ZERO);
            let outside = center + (Point::new(8. / zoom, 0.) - Point::ZERO);
            assert_eq!(
                engine.resize_target_at(within),
                Some(transform::ResizeTarget::Corner(corner))
            );
            assert_eq!(engine.resize_target_at(outside), None);
            engine.begin_selection(within);
            engine.update_selection_drag(within + (Point::new(20., 10.) - Point::ZERO));
            engine.finish_selection_drag();
            let resized = engine.scene().shapes()[0];
            assert!((resized.bounds.width() - 220.).abs() < 1e-8);
            let rotation = metrics.rotation_handle(resized.bounds);
            assert!(
                engine.rotation_handle_at(rotation + (Point::new(6. / zoom, 0.) - Point::ZERO))
            );
            assert!(
                !engine.rotation_handle_at(rotation + (Point::new(8. / zoom, 0.) - Point::ZERO))
            );
            // Vertices and midpoint hit testing also follow screen size, not stroke width.
            engine.begin_shape(ShapeKind::Line, Point::new(400., 100.));
            engine.update_shape(Point::new(600., 100.));
            let line = engine.finish_shape().unwrap();
            for x in [400., 500., 600.] {
                assert!(engine.endpoint_handle_at(Point::new(x, 100. + 6. / zoom)));
                assert!(!engine.endpoint_handle_at(Point::new(x, 100. + 8. / zoom)));
            }
            assert!(engine.insert_path_vertex_at(Point::new(500., 100. + 6. / zoom)));
            assert_eq!(engine.scene().segment_points(line).len(), 3);
        }
    }

    /// Clicking a rotation handle only selects a possible transform; save history
    /// on actual angular motion, preserving redo, cancel, and the exact angle.
    #[test]
    fn rotation_snapshot_waits_for_angular_motion() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
        engine.update_shape(Point::new(200., 200.));
        let shape = engine.finish_shape().unwrap();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(400., 400.));
        engine.update_shape(Point::new(450., 450.));
        engine.finish_shape().unwrap();
        assert!(engine.undo());
        engine.begin_selection(shape.bounds.center());
        engine.finish_selection_drag();
        let before = engine.scene().clone();
        let revision = engine.revision();
        let handle = transform::rotation_handle(shape.bounds);
        engine.begin_selection(handle);
        assert!(engine.rotating.is_some());
        assert!(
            engine.history.selection_start.is_none(),
            "press must not snapshot"
        );
        engine.update_selection_drag(handle);
        assert!(engine.history.selection_start.is_none());
        engine.cancel_selection_drag();
        assert_eq!(engine.scene(), &before);
        assert_eq!(engine.revision(), revision);
        assert!(engine.can_redo());
        engine.begin_selection(handle);
        engine.update_selection_drag(Point::new(300., 150.));
        assert!(engine.history.selection_start.is_some());
        assert_ne!(engine.scene(), &before);
        engine.cancel_selection_drag();
        assert_eq!(engine.scene(), &before);
        assert!(engine.can_redo());
        engine.begin_selection(handle);
        engine.update_selection_drag(Point::new(300., 150.));
        engine.finish_selection_drag();
        let rotated = engine.scene().clone();
        assert!(engine.undo());
        assert_eq!(engine.scene(), &before);
        assert!(engine.redo());
        assert_eq!(engine.scene(), &rotated);
    }

    /// A stationary resize handle must preserve a valid sub-minimum shape;
    /// the drag size constraint only applies once the pointer moves.
    #[test]
    fn resize_handle_click_keeps_tiny_shape_and_redo() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
        engine.update_shape(Point::new(101., 101.));
        let shape = engine.finish_shape().unwrap();
        let before = engine.scene().clone();
        let revision = engine.revision();
        let handle = transform::corner_handle(shape.bounds, transform::Corner::BottomRight);
        engine.begin_selection(handle);
        assert!(engine.resizing.is_some());
        engine.update_selection_drag(handle);
        assert_eq!(
            engine.scene(),
            &before,
            "stationary click changed tiny shape"
        );
        assert_eq!(engine.revision(), revision);
        assert!(engine.history.selection_start.is_none());
        engine.finish_selection_drag();
        engine.begin_selection(handle);
        engine.update_selection_drag(Point::new(handle.x + 30., handle.y + 40.));
        assert!(engine.history.selection_start.is_some());
        assert_ne!(engine.scene(), &before);
        engine.update_selection_drag(handle);
        assert_eq!(
            engine.scene(),
            &before,
            "return to press must restore exact bounds"
        );
        engine.finish_selection_drag();
        assert!(engine.undo());
        assert!(engine.scene().shapes().is_empty());
        assert!(engine.redo());
        assert_eq!(engine.scene(), &before);
    }

    /// A table handle click needs neither a table copy nor a whole scene snapshot.
    #[test]
    fn table_snapshot_waits_for_pointer_motion() {
        let mut engine = Engine::default();
        let shape = engine
            .add_table(3, 3, Rect::new(100., 100., 340., 205.))
            .unwrap();
        let point = Point::new(180., 150.);
        let before = engine.scene().clone();
        let revision = engine.revision();
        let measure = |text: &str, _: Option<f64>| (text.len() as f64 * 10., 20.);
        engine.begin_selection(point);
        assert!(engine.table_drag.is_some());
        assert!(
            engine.history.selection_start.is_none(),
            "press copied scene"
        );
        engine.update_selection_with_table(point, measure);
        assert!(engine.history.selection_start.is_none());
        engine.cancel_selection_drag();
        assert_eq!(engine.scene(), &before);
        assert_eq!(engine.revision(), revision);
        engine.begin_selection(point);
        engine.update_selection_with_table(Point::new(210., 150.), measure);
        assert!(engine.history.selection_start.is_some());
        assert_ne!(engine.scene(), &before);
        engine.cancel_selection_drag();
        assert_eq!(engine.scene(), &before);
        engine.begin_selection(point);
        engine.update_selection_with_table(Point::new(210., 150.), measure);
        engine.finish_selection_drag();
        let after = engine.scene().clone();
        assert_ne!(after, before);
        assert_eq!(engine.selected(), Some(shape.id));
        assert!(engine.undo());
        assert_eq!(engine.scene(), &before);
        assert!(engine.redo());
        assert_eq!(engine.scene(), &after);
    }

    /// Escape restores a resized rectangle and cancels an unfinished rotation.
    #[test]
    fn cancel_resize_and_rotation() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(10., 10.));
        engine.update_shape(Point::new(60., 60.));
        let original = engine.finish_shape().unwrap();
        let handle = transform::corner_handle(original.bounds, transform::Corner::BottomRight);
        engine.begin_selection(handle);
        engine.update_selection_drag(Point::new(120., 120.));
        engine.cancel_selection_drag();
        assert_eq!(engine.scene().shapes(), &[original]);
        engine.begin_selection(transform::rotation_handle(original.bounds));
        engine.update_selection_drag(Point::new(300., 300.));
        // Rotation is now active, so cancel to verify that both geometry and angle restore.
        engine.cancel_selection_drag();
        assert_eq!(engine.scene().shapes(), &[original]);
        assert_eq!(engine.selected(), Some(original.id));
    }

    /// Direct move cancellation must not consume another gesture's resize snapshot.
    #[test]
    fn cancel_move_preserves_active_resize_history() {
        let mut e = Engine::default();
        e.begin_shape(ShapeKind::Rectangle, Point::new(10., 10.));
        e.update_shape(Point::new(60., 60.));
        let original = e.finish_shape().unwrap();
        e.begin_selection(transform::corner_handle(
            original.bounds,
            transform::Corner::BottomRight,
        ));
        e.update_selection_drag(Point::new(120., 120.));
        assert!(e.history.selection_start.is_some());
        e.cancel_move();
        assert!(e.history.selection_start.is_some());
        e.cancel_selection_drag();
        assert_eq!(e.scene().shapes(), &[original]);
    }

    /// Edge resize changes only the applicable dimension, with the opposite side fixed.
    #[test]
    fn edge_resize_preserves_other_dimension() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
        engine.update_shape(Point::new(200., 200.));
        engine.finish_shape().unwrap();
        let right = Point::new(204., 150.);
        assert_eq!(
            engine.resize_target_at(right),
            Some(transform::ResizeTarget::Edge(transform::Edge::Right))
        );
        engine.begin_selection(right);
        engine.update_selection_drag(Point::new(254., 180.));
        engine.finish_selection_drag();
        assert_eq!(
            engine.scene().shapes()[0].bounds,
            Rect::new(100., 100., 250., 200.)
        );
    }

    /// Turning the handle by a quarter-turn keeps the center and dimensions unchanged.
    #[test]
    fn rotate_quarter_turn_and_select_rotated_shape() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
        engine.update_shape(Point::new(200., 140.));
        let original = engine.finish_shape().unwrap();
        let center = original.bounds.center();
        let handle = transform::rotation_handle(original.bounds);
        engine.begin_selection(handle);
        engine.update_selection_drag(transform::rotate_point(
            handle,
            center,
            std::f64::consts::FRAC_PI_2,
        ));
        engine.finish_selection_drag();
        let rotated = engine.scene().shapes()[0];
        assert_eq!(rotated.bounds, original.bounds);
        assert!((rotated.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        engine.clear_selection();
        engine.begin_selection(Point::new(150., 160.));
        assert_eq!(engine.selected(), Some(original.id));
        engine.update_selection_drag(Point::new(160., 170.));
        engine.finish_selection_drag();
        assert_eq!(
            engine.scene().shapes()[0].bounds.center(),
            Point::new(160., 130.)
        );
    }

    /// Resizing a rotated rectangle retains the opposite corner in world coordinates.
    #[test]
    fn rotated_resize_keeps_world_anchor() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(100., 100.));
        engine.update_shape(Point::new(200., 160.));
        let original = engine.finish_shape().unwrap();
        let center = original.bounds.center();
        let handle = transform::rotation_handle(original.bounds);
        engine.begin_selection(handle);
        engine.update_selection_drag(transform::rotate_point(
            handle,
            center,
            std::f64::consts::FRAC_PI_2,
        ));
        engine.finish_selection_drag();
        let before = engine.scene().shapes()[0];
        let corner = transform::Corner::BottomRight;
        let fixed_before = transform::rotate_point(
            corner.opposite().point(before.bounds),
            before.bounds.center(),
            before.angle,
        );
        let handle = transform::rotate_point(
            transform::corner_handle(before.bounds, corner),
            before.bounds.center(),
            before.angle,
        );
        engine.begin_selection(handle);
        engine.update_selection_drag(Point::new(handle.x - 30., handle.y + 50.));
        engine.finish_selection_drag();
        let after = engine.scene().shapes()[0];
        let fixed_after = transform::rotate_point(
            corner.opposite().point(after.bounds),
            after.bounds.center(),
            after.angle,
        );
        assert!(fixed_before.distance(fixed_after) < 1e-8);
        assert!((after.bounds.width() - 150.).abs() < 1e-8);
        assert!((after.bounds.height() - 90.).abs() < 1e-8);
    }
}

#[cfg(test)]
mod added_shape_tests {
    use super::*;

    /// Exercise the same draw, select, move, resize, rotate and cancel path on each new shape.
    #[test]
    fn new_shapes_share_the_transform_engine() {
        for kind in [ShapeKind::Triangle, ShapeKind::Circle] {
            let mut engine = Engine::default();
            let bounds = Rect::new(100., 100., 200., 200.);
            engine.begin_shape(kind, Point::new(200., 200.));
            engine.update_shape(Point::new(100., 100.));
            // Area-shape drafts still begin unrotated after the new directed preview argument.
            assert_eq!(engine.preview(), Some((kind, bounds, 0.)));
            let original = engine.finish_shape().unwrap();
            assert_eq!(original.kind, kind);
            assert_eq!(engine.selected(), Some(original.id));
            engine.clear_selection();
            engine.begin_selection(bounds.center());
            engine.update_selection_drag(Point::new(250., 250.));
            engine.finish_selection_drag();
            let moved = engine.scene().shapes()[0];
            assert_eq!(moved.bounds, Rect::new(200., 200., 300., 300.));
            assert_eq!(moved.kind, kind);
            let handle = transform::corner_handle(moved.bounds, transform::Corner::BottomRight);
            engine.begin_selection(handle);
            engine.update_selection_drag(Point::new(handle.x + 40., handle.y + 40.));
            engine.finish_selection_drag();
            let resized = engine.scene().shapes()[0];
            assert_eq!(resized.bounds, Rect::new(200., 200., 340., 340.));
            let handle = transform::rotation_handle(resized.bounds);
            let center = resized.bounds.center();
            engine.begin_selection(handle);
            engine.update_selection_drag(transform::rotate_point(
                handle,
                center,
                std::f64::consts::FRAC_PI_2,
            ));
            engine.finish_selection_drag();
            let rotated = engine.scene().shapes()[0];
            assert!((rotated.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
            assert_eq!(rotated.id, original.id);
            assert_eq!(rotated.kind, kind);
            assert_eq!(rotated.bounds, resized.bounds);
            engine.clear_selection();
            engine.begin_selection(center);
            assert_eq!(engine.selected(), Some(original.id));
            engine.update_selection_drag(Point::new(500., 500.));
            engine.cancel_selection_drag();
            assert_eq!(engine.scene().shapes(), &[rotated]);
        }
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;

    /// Text retains its Unicode content and stable ID while using shared move, resize and rotation.
    #[test]
    fn text_creation_edit_and_transforms() {
        let mut engine = Engine::default();
        let original = engine
            .add_text("Hello తెలుగు".into(), Rect::new(100., 100., 200., 140.))
            .unwrap();
        assert_eq!(engine.scene().text(original.id), Some("Hello తెలుగు"));
        assert_eq!(engine.selected(), Some(original.id));
        engine.begin_selection(original.bounds.center());
        engine.update_selection_drag(Point::new(200., 170.));
        engine.finish_selection_drag();
        let moved = engine.scene().shapes()[0];
        assert_eq!(moved.bounds, Rect::new(150., 150., 250., 190.));
        let outline = transform::selection_bounds(moved.bounds);
        let handle = Point::new(outline.x1, outline.center().y);
        engine.begin_selection(handle);
        engine.update_selection_with_table(
            Point::new(handle.x + 50., handle.y + 20.),
            |_text, width| (width.unwrap_or(150.), 60.),
        );
        engine.finish_selection_drag();
        let resized = engine.scene().shapes()[0];
        assert_eq!(resized.bounds, Rect::new(150., 150., 300., 210.));
        assert!(engine.scene().text_wraps(original.id));
        let handle = transform::rotation_handle(resized.bounds);
        engine.begin_selection(handle);
        engine.update_selection_drag(transform::rotate_point(
            handle,
            resized.bounds.center(),
            std::f64::consts::FRAC_PI_2,
        ));
        engine.finish_selection_drag();
        let rotated = engine.scene().shapes()[0];
        assert!((rotated.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        assert!(engine.edit_text(original.id, "Edited".into(), rotated.bounds));
        assert_eq!(engine.scene().text(original.id), Some("Edited"));
        assert_eq!(engine.scene().shapes()[0], rotated);
        // Finishing an empty edit removes the now empty object rather than leaving an invisible hit box.
        assert!(engine.edit_text(original.id, String::new(), rotated.bounds));
        assert!(engine.scene().shapes().is_empty());
        assert_eq!(engine.selected(), None);
    }
}

#[cfg(test)]
mod image_tests {
    use super::*;
    /// Reuse the existing selection, movement, resize and rotation path with immutable image pixels.
    #[test]
    fn imported_image_reuses_transforms() {
        let mut engine = Engine::default();
        let asset = ImageAsset::from_rgba(2, 2, vec![255; 16]).unwrap();
        let original = engine
            .add_image(asset, Rect::new(100., 100., 200., 150.))
            .unwrap();
        assert_eq!(engine.selected(), Some(original.id));
        // Selected-image motion changes its geometry but must not invalidate the surrounding layers.
        let layers = engine.interaction_layer_revision();
        let revision = engine.revision();
        engine.begin_selection(original.bounds.center());
        engine.update_selection_drag(Point::new(200., 175.));
        assert_ne!(engine.revision(), revision);
        assert_eq!(engine.interaction_layer_revision(), layers);
        engine.finish_selection_drag();
        let moved = engine.scene().shapes()[0];
        assert_eq!(moved.bounds, Rect::new(150., 150., 250., 200.));
        let handle = transform::corner_handle(moved.bounds, transform::Corner::BottomRight);
        engine.begin_selection(handle);
        engine.update_selection_drag(Point::new(handle.x + 100., handle.y + 50.));
        engine.finish_selection_drag();
        let resized = engine.scene().shapes()[0];
        assert_eq!(resized.bounds, Rect::new(150., 150., 350., 250.));
        let handle = transform::rotation_handle(resized.bounds);
        engine.begin_selection(handle);
        engine.update_selection_drag(transform::rotate_point(
            handle,
            resized.bounds.center(),
            std::f64::consts::FRAC_PI_2,
        ));
        engine.finish_selection_drag();
        let rotated = engine.scene().shapes()[0];
        assert_eq!(rotated.id, original.id);
        assert!((rotated.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        // Resize and rotation also reuse the same static layers until another object changes.
        assert_eq!(engine.interaction_layer_revision(), layers);
        assert_eq!(
            engine.scene().image(original.id).unwrap().pixels(),
            &[255; 16]
        );
    }
}

#[cfg(test)]
mod property_tests {
    use super::*;
    #[test]
    fn style_changes_are_undoable_and_removed_with_object() {
        let mut engine = Engine::default();
        engine.begin_shape(ShapeKind::Rectangle, Point::new(10., 10.));
        engine.update_shape(Point::new(90., 90.));
        let shape = engine.finish_shape().unwrap();
        let style = drawcraft_scene::ObjectStyle {
            width: 4.,
            stroke: Some([225, 30, 40, 255]),
            fill: Some([30, 60, 150, 255]),
            opacity: 45,
            ..Default::default()
        };
        assert!(engine.set_object_style(shape.id, style));
        assert_eq!(engine.scene().style(shape.id), style);
        engine.undo();
        assert_eq!(engine.scene().style(shape.id), Default::default());
        engine.redo();
        assert_eq!(engine.scene().style(shape.id), style);
        assert!(!engine.set_object_style(
            shape.id,
            drawcraft_scene::ObjectStyle {
                width: f32::NAN,
                ..style
            }
        ));
    }
    #[test]
    fn table_counts_keep_retained_cells_and_support_undo() {
        let mut engine = Engine::default();
        let measure = |s: &str, _: Option<f64>| (s.len() as f64 * 8., 20.);
        let shape = engine
            .add_table(2, 2, Rect::new(30., 30., 200., 120.))
            .unwrap();
        assert!(engine.edit_table_cell(shape.id, 1, 1, "kept".into(), measure));
        assert!(engine.set_table_dimensions(shape.id, 4, 3, measure));
        assert_eq!(
            engine.scene().table(shape.id).unwrap().cell(1, 1),
            Some("kept")
        );
        engine.undo();
        assert_eq!(engine.scene().table(shape.id).unwrap().rows(), 2);
        engine.redo();
        assert_eq!(engine.scene().table(shape.id).unwrap().columns(), 3);
        engine.scene().validate().unwrap();
    }
}

#[cfg(test)]
mod stability_rotated_text_tests {
    use super::*;

    /// Editing the measured paragraph length must preserve its visible rotated origin.
    #[test]
    fn rotated_text_content_preserves_world_anchor() {
        let mut e = Engine::default();
        let text = e
            .add_text("Text".into(), Rect::new(100., 100., 200., 140.))
            .unwrap();
        e.scene
            .set_shape_angle(text.id, std::f64::consts::FRAC_PI_2);
        let original = e.scene.shapes()[0];
        let anchor = |shape: Shape| {
            transform::rotate_point(shape.bounds.origin(), shape.bounds.center(), shape.angle)
        };
        let before = anchor(original);
        assert!(e.edit_text(
            text.id,
            "A longer text".into(),
            Rect::new(100., 100., 300., 140.)
        ));
        let edited = e.scene.shapes()[0];
        assert!(
            anchor(edited).distance(before) < 1e-8,
            "{before:?} -> {:?}",
            anchor(edited)
        );
        assert_eq!(edited.angle, original.angle);
        assert!(e.undo());
        assert_eq!(e.scene.shapes()[0], original);
        assert!(e.redo());
        assert_eq!(e.scene.shapes()[0], edited);
    }

    /// Formatting a rotated paragraph must not move its displayed top-left anchor.
    #[test]
    fn rotated_text_format_preserves_world_anchor() {
        let mut e = Engine::default();
        let text = e
            .add_text("Text".into(), Rect::new(100., 100., 200., 140.))
            .unwrap();
        e.scene
            .set_shape_angle(text.id, std::f64::consts::FRAC_PI_2);
        let original = e.scene.shapes()[0];
        let anchor = |shape: Shape| {
            transform::rotate_point(shape.bounds.origin(), shape.bounds.center(), shape.angle)
        };
        let before = anchor(original);
        let style = drawcraft_scene::ObjectStyle {
            text: drawcraft_scene::style::TextFormat {
                size: 40.,
                ..Default::default()
            },
            ..Default::default()
        };
        let measure = |_: &str, _: Option<f64>, _: drawcraft_scene::style::TextFormat| (200., 80.);
        assert!(e.set_text_format(text.id, style, measure));
        let after = anchor(e.scene.shapes()[0]);
        assert!(before.distance(after) < 1e-8, "{before:?} -> {after:?}");
        assert!(e.undo());
        assert_eq!(e.scene.shapes()[0], original);
    }
}

#[cfg(test)]
mod stability_divider_tests {
    use super::*;

    /// Divider hit distance is a fixed screen tolerance: at 500% a pointer
    /// twenty logical points from the table border cannot grab that divider.
    #[test]
    fn table_divider_hit_respects_zoom() {
        let mut e = Engine::default();
        let table = e
            .add_table(2, 2, Rect::new(100., 100., 300., 230.))
            .unwrap();
        let y = table.bounds.y0 + table.bounds.height() * 0.25;
        e.set_selection_zoom(5.);
        assert!(
            e.table_divider_at(Point::new(table.bounds.x0 - 4., y))
                .is_none()
        );
        assert!(
            e.table_divider_at(Point::new(table.bounds.x0 + 4., y))
                .is_none()
        );
        e.set_selection_zoom(1.);
        assert_eq!(
            e.table_divider_at(Point::new(table.bounds.x0 + 3., y)),
            Some(Divider::Left)
        );
    }
}

#[cfg(test)]
mod stability_text_selection_tests {
    use super::*;

    /// Finishing an unchanged text edit should restore its selection, not create
    /// an undo step or leave the visible object's resize handles unusable.
    #[test]
    fn unchanged_text_edit_restores_selection_without_history() {
        let mut e = Engine::default();
        let text = e
            .add_text("same".into(), Rect::new(100., 100., 240., 140.))
            .unwrap();
        e.clear_selection();
        assert_eq!(e.selected(), None);
        let revision = e.revision();
        assert!(!e.edit_text(text.id, "same".into(), text.bounds));
        assert_eq!(e.selected(), Some(text.id));
        assert_eq!(e.revision(), revision);
        assert!(e.undo());
        assert!(e.scene().shapes().is_empty());
    }
}

#[cfg(test)]
mod stability_small_body_tests {
    use super::*;
    use drawcraft_scene::ImageAsset;

    /// Body drags must remain possible even when fixed-size resize hit boxes
    /// overlap tiny object geometry at a low zoom.
    #[test]
    fn tiny_area_image_and_straight_pen_body_can_move() {
        for kind in [ShapeKind::Rectangle, ShapeKind::Image, ShapeKind::Pen] {
            let mut e = Engine::default();
            let object = match kind {
                ShapeKind::Image => e
                    .add_image(
                        ImageAsset::from_rgba(1, 1, vec![255; 4]).unwrap(),
                        Rect::new(100., 100., 120., 102.),
                    )
                    .unwrap(),
                ShapeKind::Pen => {
                    e.begin_shape(kind, Point::new(100., 100.));
                    e.update_shape(Point::new(120., 100.));
                    e.finish_shape().unwrap()
                }
                _ => {
                    e.begin_shape(kind, Point::new(100., 100.));
                    e.update_shape(Point::new(120., 120.));
                    e.finish_shape().unwrap()
                }
            };
            e.set_selection_zoom(0.1);
            let center = object.bounds.center();
            // Pen creation does not select; first click selects, second moves.
            e.begin_selection(center);
            e.finish_selection_drag();
            assert_eq!(e.selected(), Some(object.id));
            e.begin_selection(center);
            e.update_selection_drag(center + Point::new(50., 30.).to_vec2());
            e.finish_selection_drag();
            let actual = e.scene().shapes()[0];
            assert_eq!(
                actual.bounds,
                object.bounds + Point::new(50., 30.).to_vec2(),
                "{kind:?}"
            );
        }
    }
}

#[cfg(test)]
mod stability_stroke_hit_tests {
    use super::*;

    /// The hit distance for unselected drawing paths is measured in screen
    /// points, rather than expanding and shrinking with zoom.
    #[test]
    fn stroke_body_hit_is_screen_sized() {
        for kind in [ShapeKind::Line, ShapeKind::Arrow, ShapeKind::Pen] {
            for zoom in [0.1, 0.25, 1., 5.] {
                let mut e = Engine::default();
                e.begin_shape(kind, Point::new(100., 100.));
                e.update_shape(Point::new(300., 100.));
                let shape = e.finish_shape().unwrap();
                e.set_selection_zoom(zoom);
                e.clear_selection();
                e.begin_selection(Point::new(200., 100. + 3. / zoom));
                e.finish_selection_drag();
                assert_eq!(e.selected(), Some(shape.id), "{kind:?} zoom={zoom}");
                e.clear_selection();
                e.begin_selection(Point::new(200., 100. + 20. / zoom));
                e.finish_selection_drag();
                assert_eq!(e.selected(), None, "far hit {kind:?} zoom={zoom}");
            }
        }
    }
}

#[cfg(test)]
mod stability_short_path_tests {
    use super::*;

    /// Closely spaced visible vertices/midpoints must leave a body-drag region.
    #[test]
    fn short_selected_path_can_move_between_handles() {
        for (length, zoom) in [(12., 1.), (100., 0.1)] {
            let mut e = Engine::default();
            e.begin_shape(ShapeKind::Line, Point::new(100., 100.));
            e.update_shape(Point::new(100. + length, 100.));
            let shape = e.finish_shape().unwrap();
            e.set_selection_zoom(zoom);
            let start = Point::new(100. + length / 4., 100.);
            let delta = Point::new(40., 30.);
            e.begin_selection(start);
            e.update_selection_drag(start + delta.to_vec2());
            e.finish_selection_drag();
            let actual = e.scene().shapes()[0];
            let points = e.scene().segment_points(actual);
            assert!(
                points[0].distance(Point::new(140., 130.)) < 1e-8,
                "{points:?}"
            );
            assert!(
                points[1].distance(Point::new(140. + length, 130.)) < 1e-8,
                "{points:?}"
            );
            assert_eq!(actual.id, shape.id);
        }
    }
}

#[cfg(test)]
mod stability_text_resize_tests {
    use super::*;

    /// Narrow legacy text must not become a 16-point wrapped box on a purely
    /// vertical side-handle motion. Corners now intentionally scale the font.
    #[test]
    fn narrow_text_vertical_only_side_drag_is_noop() {
        let mut e = Engine::default();
        let text = e
            .add_text(".".into(), Rect::new(100., 100., 106., 124.))
            .unwrap();
        let outline = transform::selection_bounds(text.bounds);
        let side = Point::new(outline.x1, outline.center().y);
        let measure = |_: &str, _: Option<f64>, _: drawcraft_scene::style::TextFormat| (16., 24.);
        e.begin_selection(side);
        e.update_formatted_text_resize(side + Point::new(0., 1.).to_vec2(), measure);
        e.finish_selection_drag();
        assert_eq!(e.scene().shapes()[0].bounds, text.bounds);
        assert!(!e.scene().text_wraps(text.id));
    }

    /// A corner changes actual font size rather than introducing paragraph wrapping.
    #[test]
    fn text_corner_scales_font_and_keeps_opposite_corner() {
        use drawcraft_scene::transform::Corner;
        let measure = |_: &str, wrap: Option<f64>, format: drawcraft_scene::style::TextFormat| {
            let scale = f64::from(format.size) / 20.;
            (wrap.unwrap_or(100. * scale), 40. * scale)
        };
        for corner in Corner::ALL {
            let mut engine = Engine::default();
            let original = engine
                .add_text("Text $V=IR$".into(), Rect::new(100., 100., 200., 140.))
                .unwrap();
            let before = engine.scene().clone();
            let anchor = transform::corner_handle(original.bounds, corner);
            let fixed = corner.opposite().point(original.bounds);
            let diagonal = corner.point(original.bounds) - fixed;
            engine.begin_selection(anchor);
            engine.update_formatted_text_resize(anchor + diagonal, measure);
            assert_eq!(engine.scene().style(original.id).text.size, 40.);
            let resized = engine.scene().shapes()[0];
            assert_eq!(resized.bounds.width(), 200.);
            assert_eq!(resized.bounds.height(), 80.);
            assert_eq!(corner.opposite().point(resized.bounds), fixed);
            assert!(!engine.scene().text_wraps(original.id));
            engine.finish_selection_drag();
            let after = engine.scene().clone();
            assert!(engine.undo());
            assert_eq!(engine.scene(), &before);
            assert!(engine.redo());
            assert_eq!(engine.scene(), &after);
        }
    }

    /// Scaling a wrapped, rotated object retains its wrap and fixed world
    /// corner; cancel and returning to the press restore every saved field.
    #[test]
    fn wrapped_rotated_text_corner_scaling_cancels_exactly_and_clamps_size() {
        use drawcraft_scene::transform::{Corner, rotate_point};
        let mut scene = Scene::default();
        let original = scene
            .add_text(
                "Wrapped text $V=IR$".into(),
                Rect::new(100., 100., 200., 140.),
            )
            .unwrap();
        scene.set_text_wrap(original.id, true);
        scene.set_shape_angle(original.id, std::f64::consts::FRAC_PI_4);
        let mut style = scene.style(original.id);
        style.text.size = 32.;
        scene.set_style(original.id, style);
        let before = scene.clone();
        let mut engine = Engine::default();
        engine.open_scene(scene).unwrap();
        let original = engine.scene().shapes()[0];
        engine.begin_selection(original.bounds.center());
        engine.finish_selection_drag();
        let world = |p| rotate_point(p, original.bounds.center(), original.angle);
        let corner = Corner::BottomRight;
        let handle = world(transform::corner_handle(original.bounds, corner));
        let fixed = world(corner.opposite().point(original.bounds));
        let diagonal = world(corner.point(original.bounds)) - fixed;
        let measure = |_: &str, wrap: Option<f64>, format: drawcraft_scene::style::TextFormat| {
            (wrap.unwrap_or(100.), 40. * f64::from(format.size) / 32.)
        };

        engine.begin_selection(handle);
        engine.update_formatted_text_resize(handle + diagonal * 100., measure);
        let scaled = engine.scene().shapes()[0];
        assert_eq!(engine.scene().style(original.id).text.size, 128.);
        assert!(engine.scene().text_wraps(original.id));
        assert!((scaled.bounds.width() - 400.).abs() < 1e-6);
        let actual_fixed = rotate_point(
            corner.opposite().point(scaled.bounds),
            scaled.bounds.center(),
            scaled.angle,
        );
        assert!(actual_fixed.distance(fixed) < 1e-6);
        engine.update_formatted_text_resize(handle - diagonal * 2., measure);
        assert_eq!(engine.scene().style(original.id).text.size, 8.);
        engine.cancel_selection_drag();
        assert_eq!(engine.scene(), &before);
        assert!(!engine.undo(), "canceled scaling must not add history");

        engine.begin_selection(handle);
        engine.update_formatted_text_resize(handle + diagonal, measure);
        assert_eq!(engine.scene().style(original.id).text.size, 64.);
        engine.update_formatted_text_resize(handle, measure);
        engine.finish_selection_drag();
        assert_eq!(engine.scene(), &before);
        assert!(
            !engine.undo(),
            "returning to the press must not create history"
        );
    }

    #[test]
    fn text_top_edge_does_not_offer_vertical_resize() {
        let mut e = Engine::default();
        let text = e
            .add_text("text".into(), Rect::new(100., 100., 240., 124.))
            .unwrap();
        let outline = transform::selection_bounds(text.bounds);
        let top = Point::new(outline.center().x, outline.y0);
        assert!(e.resize_target_at(top).is_none());
        e.begin_selection(top);
        assert!(!e.is_text_resizing());
    }
}

#[cfg(test)]
mod stability_table_placement_tests {
    use super::*;
    use drawcraft_scene::table::Table;

    /// A straight drag still requests a usable grid; preview and commit must
    /// agree on the minimum track sizes, including the existing tap default.
    #[test]
    fn table_axis_drag_preserves_requested_extent() {
        for (end, dimensions) in [
            (
                Point::new(220., 100.),
                (120., Table::MIN_ROW * Table::DEFAULT_ROWS as f64),
            ),
            (
                Point::new(100., 240.),
                (Table::MIN_COLUMN * Table::DEFAULT_COLUMNS as f64, 140.),
            ),
            (Point::new(100., 100.), (240., 105.)),
        ] {
            let mut e = Engine::default();
            e.begin_shape(ShapeKind::Table, Point::new(100., 100.));
            e.update_shape(end);
            let preview = e.preview().unwrap().1;
            let shape = e.finish_shape().expect("the grid must be placed");
            assert_eq!(shape.bounds, preview);
            assert_eq!((shape.bounds.width(), shape.bounds.height()), dimensions);
            assert!(e.undo());
            assert!(e.redo());
            assert_eq!(e.scene().shapes()[0], shape);
        }
    }
}
