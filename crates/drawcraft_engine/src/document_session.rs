//! Persistent document session and completed transaction history. No pointer,
//! widget or rendering dependencies.
use super::history::History;
use drawcraft_scene::{
    ObjectStyle, Rect, Scene, SceneDelta, Shape, ShapeKind, style::TextFormat, table::Table,
    transform,
};

#[derive(Default, Debug)]
pub(super) struct DocumentSession {
    pub(super) scene: Scene,
    pub(super) history: History,
    // The two temporary baselines are for cancellation and coalescing only.
    // Completed history never retains full scene snapshots.
    pub(super) selection_start: Option<Scene>,
    pub(super) cell_start: Option<Scene>,
    pub(super) revision: u64,
    // Group membership changes do not invalidate rendered pixels.
    pub(super) committed_revision: u64,
    pub(super) live_motion_revision: u64,
    // A staged batch retains no intermediate undo entries. Its caller records
    // the final validated scene once in the original live session.
    pub(super) staging: bool,
}

impl DocumentSession {
    /// Close an interrupted live cell edit at the independent edit's
    /// before-state, then record the independent committed change itself.
    pub(super) fn record(&mut self, before: Scene) {
        if self.staging {
            return;
        }
        if let Some(delta) = SceneDelta::between(&before, &self.scene) {
            if let Some(cell_before) = self.cell_start.take()
                && let Some(cell_delta) = SceneDelta::between(&cell_before, &before)
            {
                self.history.record_delta(cell_delta);
            }
            self.history.record_delta(delta);
            self.committed_revision = self.committed_revision.wrapping_add(1);
        }
    }

    /// One completed, validated scene edit. The caller supplies only the
    /// model operation; selection and tool state never enter the history.
    pub(super) fn edit<T>(&mut self, apply: impl FnOnce(&mut Scene) -> Option<T>) -> Option<T> {
        let before = self.scene.clone();
        let result = match apply(&mut self.scene) {
            Some(result) => result,
            None => {
                // Defend against a future compound operation rejecting after
                // partially mutating the document. Failure leaves no history.
                if self.scene != before {
                    self.scene = before;
                }
                return None;
            }
        };
        self.record(before);
        self.revision = self.revision.wrapping_add(1);
        Some(result)
    }

    pub(super) fn set_text_format(
        &mut self,
        id: u64,
        style: ObjectStyle,
        measure: impl Fn(&str, Option<f64>, TextFormat) -> (f64, f64),
    ) -> bool {
        if !style.valid() {
            return false;
        }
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
        let (width, height) = measure(text, wrap, style.text);
        // Reject a failed/invalid measurement before committing style alone.
        if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
            return false;
        }
        let bounds = Rect::from_origin_size(
            shape.bounds.origin(),
            (wrap.map_or(width, |w| w.max(width)), height),
        );
        let bounds = transform::reflow_bounds(shape.bounds, bounds, shape.angle);
        if !bounds.is_finite()
            || !bounds.center().is_finite()
            || !bounds.width().is_finite()
            || !bounds.height().is_finite()
            || bounds.width() <= 0.
            || bounds.height() <= 0.
        {
            return false;
        }
        self.edit(|scene| {
            if !scene.set_style(id, style) {
                return None;
            }
            // Preserve the rotated top-left; unchanged geometry is a valid style-only edit.
            scene.set_shape_bounds(id, bounds);
            Some(())
        })
        .is_some()
    }

    pub(super) fn edit_table_cell(
        &mut self,
        id: u64,
        row: usize,
        col: usize,
        text: String,
        measure: impl Fn(&str, Option<f64>) -> (f64, f64) + Copy,
    ) -> bool {
        // Native cell sessions already own a transaction baseline. Avoid another
        // full-scene clone per keystroke; direct commands record individually.
        let before = self.cell_start.is_none().then(|| self.scene.clone());
        if !self
            .scene
            .update_table(id, |table| table.edit(row, col, text, measure))
        {
            return false;
        }
        if let Some(before) = before {
            self.record(before);
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Escape may restore only a still-active cell session, never an older
    /// snapshot after an unrelated committed operation closed that session.
    pub(super) fn restore_table_edit(&mut self, shape: Shape, table: Table) {
        if self.cell_start.take().is_some() && self.scene.restore_table(shape, table) {
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub(super) fn undo(&mut self) -> bool {
        if !self.history.undo_scene(&mut self.scene) {
            return false;
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub(super) fn redo(&mut self) -> bool {
        if !self.history.redo_scene(&mut self.scene) {
            return false;
        }
        self.revision = self.revision.wrapping_add(1);
        true
    }
}
