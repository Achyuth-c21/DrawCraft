//! Bounded document history, independent of desktop input and render caches.
use crate::{Engine, Scene};
use drawcraft_scene::SceneDelta;
use std::collections::VecDeque;

/// Keep memory and undo depth bounded; immutable image and pen payloads are shared.
const HISTORY_LIMIT: usize = 100;

/// Completed edits retain only changed records, their exact ordering and ID allocation.
/// Transient selection, tools, viewport and laser state are deliberately excluded.
#[derive(Default, Debug)]
pub(super) struct History {
    undo: VecDeque<SceneDelta>,
    redo: Vec<SceneDelta>,
}
impl History {
    /// Push one committed delta and discard the previous redo branch.
    pub(super) fn record_delta(&mut self, delta: SceneDelta) {
        self.push_undo(delta);
        self.redo.clear();
    }

    pub(super) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub(super) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub(super) fn undo_scene(&mut self, scene: &mut Scene) -> bool {
        let Some(previous) = self.undo.pop_back() else {
            return false;
        };
        if !previous.apply_backward(scene) {
            self.undo.push_back(previous);
            return false;
        }
        self.redo.push(previous);
        true
    }

    pub(super) fn redo_scene(&mut self, scene: &mut Scene) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        if !next.apply_forward(scene) {
            self.redo.push(next);
            return false;
        }
        self.push_undo(next);
        true
    }

    /// Evict the oldest completed edit at the fixed undo limit.
    fn push_undo(&mut self, delta: SceneDelta) {
        if self.undo.len() == HISTORY_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(delta);
    }
}

impl Engine {
    /// Whether a completed document change can be undone.
    pub fn can_undo(&self) -> bool {
        self.session.history.can_undo()
    }

    /// Whether a previously undone change can be reapplied.
    pub fn can_redo(&self) -> bool {
        self.session.history.can_redo()
    }

    /// Begin a cell session so live layout changes become one undo entry.
    pub fn begin_table_edit(&mut self) {
        self.cancel_selection_drag();
        // Individual cell editing replaces any collective selection.
        self.clear_multi_selection();
        // A second session must not silently overwrite the first session snapshot.
        self.finish_table_edit();
        self.session.cell_start = Some(self.session.scene.clone());
    }

    /// Commit the entire cell edit as one document action.
    pub fn finish_table_edit(&mut self) {
        if let Some(before) = self.session.cell_start.take() {
            self.session.record(before);
        }
    }

    /// Revert a completed action, preserving the current scene for redo.
    pub fn undo(&mut self) -> bool {
        self.prepare_history();
        if !self.session.undo() {
            return false;
        }
        self.history_restored();
        true
    }

    /// Reapply an undone action without creating a new redo branch.
    pub fn redo(&mut self) -> bool {
        self.prepare_history();
        if !self.session.redo() {
            return false;
        }
        self.history_restored();
        true
    }

    /// Cancel unfinished pointer actions; a finished text session stays undoable.
    fn prepare_history(&mut self) {
        self.cancel_shape();
        self.cancel_selection_drag();
        self.cancel_erase();
        self.finish_table_edit();
    }

    /// Clear transient handles and invalidate every canvas layer after restoring a scene.
    fn history_restored(&mut self) {
        // Selection IDs are not part of history and cannot outlive restored geometry.
        self.clear_multi_selection();
        self.tools.selected = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::{ImageAsset, Point, Rect, Shape, ShapeKind};

    /// Draw an ordinary shape through the same gesture used on the desktop.
    fn rectangle(engine: &mut Engine, x: f64) -> Shape {
        engine.begin_shape(ShapeKind::Rectangle, Point::new(x, 20.));
        engine.update_shape(Point::new(x + 40., 60.));
        engine.finish_shape().unwrap()
    }

    /// Explicit same-fixture benchmark for retained undo memory and editing
    /// overhead. Run in a fresh release test process for before/after comparisons.
    #[test]
    #[ignore = "explicit history performance measurement"]
    fn measure_history_retention() {
        use std::time::Instant;
        fn rss_kib() -> Option<u64> {
            std::fs::read_to_string("/proc/self/status")
                .ok()?
                .lines()
                .find(|line| line.starts_with("VmRSS:"))?
                .split_whitespace()
                .nth(1)?
                .parse()
                .ok()
        }
        let mut scene = Scene::default();
        for i in 0..2_000 {
            let x = f64::from(i % 50) * 160.;
            let y = f64::from(i / 50) * 40.;
            scene
                .add_text(
                    format!("Editable engineering text {i}"),
                    Rect::new(x, y, x + 150., y + 20.),
                )
                .unwrap();
        }
        let mut engine = Engine::default();
        engine.open_scene(scene.clone()).unwrap();
        let baseline = rss_kib();
        let start = Instant::now();
        for i in 0..100 {
            rectangle(&mut engine, 10000. + f64::from(i) * 50.);
        }
        let edit_ms = start.elapsed().as_secs_f64() * 1000.;
        let retained = rss_kib();
        let final_scene = engine.scene().clone();
        let start = Instant::now();
        for _ in 0..100 {
            assert!(engine.undo());
        }
        let undo_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(engine.scene(), &scene);
        assert!(!engine.can_undo());
        let start = Instant::now();
        for _ in 0..100 {
            assert!(engine.redo());
        }
        let redo_ms = start.elapsed().as_secs_f64() * 1000.;
        assert_eq!(engine.scene(), &final_scene);
        let growth = baseline.zip(retained).map(|(a, b)| b as i64 - a as i64);
        println!(
            "objects=2000 edits=100 RSS before={baseline:?} after={retained:?} growth_KiB={growth:?} edit_ms={edit_ms:.3} undo_ms={undo_ms:.3} redo_ms={redo_ms:.3}"
        );
    }

    /// Completed selection drags produce one action; canceled and no-op edits preserve redo.
    #[test]
    fn undo_redo_move_and_branching() {
        let mut e = Engine::default();
        assert!(!e.can_undo());
        let original = rectangle(&mut e, 20.);
        let p = original.bounds.center();
        e.begin_selection(p);
        e.update_selection_drag(Point::new(p.x + 10., p.y + 10.));
        e.update_selection_drag(Point::new(p.x + 20., p.y + 30.));
        e.finish_selection_drag();
        let moved = e.session.scene.shapes()[0];
        assert_ne!(original, moved);
        assert!(e.undo());
        assert_eq!(e.session.scene.shapes(), &[original]);
        assert!(e.can_redo());
        e.begin_selection(p);
        e.finish_selection_drag();
        e.begin_selection(p);
        e.update_move(Point::new(100., 100.));
        e.cancel_selection_drag();
        assert!(e.can_redo());
        assert!(e.redo());
        assert_eq!(e.session.scene.shapes(), &[moved]);
        assert!(e.undo());
        assert!(e.undo());
        assert!(e.session.scene.shapes().is_empty());
        assert!(!e.can_undo());
        rectangle(&mut e, 200.);
        assert!(!e.can_redo());
    }

    /// Undoing a whole eraser sweep restores content, stable IDs and layer order.
    #[test]
    fn undo_erase_restores_payloads() {
        let mut e = Engine::default();
        let a = e
            .add_text("hello".into(), Rect::new(20., 20., 60., 60.))
            .unwrap();
        let b = e
            .add_image(
                ImageAsset::from_rgba(1, 1, vec![1, 2, 3, 255]).unwrap(),
                Rect::new(80., 20., 120., 60.),
            )
            .unwrap();
        let c = e.add_table(2, 2, Rect::new(140., 20., 300., 100.)).unwrap();
        let before = e.session.scene.clone();
        // Canceled fades do not alter the document.
        e.begin_erase(a.bounds.center());
        e.cancel_erase();
        assert_eq!(e.session.scene, before);
        e.begin_erase(a.bounds.center());
        e.erase_to(Point::new(290., 40.));
        e.finish_erase();
        assert!(e.session.scene.shapes().is_empty());
        assert!(e.undo());
        assert_eq!(e.session.scene, before);
        assert_eq!(e.session.scene.text(a.id), Some("hello"));
        assert_eq!(
            e.session.scene.image(b.id).unwrap().pixels(),
            &[1, 2, 3, 255]
        );
        assert!(e.session.scene.table(c.id).is_some());
        assert!(e.redo());
        assert!(e.session.scene.shapes().is_empty());
    }

    /// Live cell input coalesces into one action and restores the measured layout.
    #[test]
    fn cell_session_undo_and_cancel() {
        let mut e = Engine::default();
        let t = e.add_table(2, 2, Rect::new(20., 20., 180., 90.)).unwrap();
        let initial = e.session.scene.clone();
        let measure = |text: &str, _: Option<f64>| (text.len() as f64 * 12., 20.);
        e.begin_table_edit();
        assert!(e.edit_table_cell(t.id, 0, 0, "hello".into(), measure));
        assert!(e.edit_table_cell(
            t.id,
            0,
            0,
            "longer text that grows the column".into(),
            measure
        ));
        e.finish_table_edit();
        let edited = e.session.scene.clone();
        assert_ne!(initial, edited);
        assert!(e.undo());
        assert_eq!(e.session.scene, initial);
        assert!(e.redo());
        assert_eq!(e.session.scene, edited);
        assert!(e.undo());
        e.begin_table_edit();
        assert!(e.edit_table_cell(t.id, 0, 0, "cancel me".into(), measure));
        e.restore_table_edit(t, initial.table(t.id).unwrap().clone());
        assert_eq!(e.session.scene, initial);
        assert!(e.can_redo());
        assert!(e.redo());
        assert_eq!(e.session.scene, edited);
    }

    /// Opening a saved document resets undo/redo and selection, never importing old history.
    #[test]
    fn open_scene_resets_history() {
        let mut e = Engine::default();
        rectangle(&mut e, 20.);
        let mut saved = Scene::default();
        saved
            .add_shape(ShapeKind::Circle, Rect::new(40., 40., 90., 90.))
            .unwrap();
        let old_revision = e.revision();
        assert!(e.can_undo());
        e.open_scene(saved.clone()).unwrap();
        assert_eq!(e.session.scene, saved);
        assert_ne!(e.revision(), old_revision);
        assert!(!e.can_undo() && !e.can_redo());
        assert!(e.selected().is_none());
    }

    /// History limits the number of retained states without corrupting recent changes.
    #[test]
    fn bounded_history() {
        let mut e = Engine::default();
        for i in 0..HISTORY_LIMIT + 2 {
            rectangle(&mut e, i as f64 * 50.);
        }
        for _ in 0..HISTORY_LIMIT {
            assert!(e.undo());
        }
        assert!(!e.undo());
        assert_eq!(e.session.scene.shapes().len(), 2);
        for _ in 0..HISTORY_LIMIT {
            assert!(e.redo());
        }
        assert_eq!(e.session.scene.shapes().len(), HISTORY_LIMIT + 2);
    }
}

#[cfg(test)]
mod stability_transaction_tests {
    use super::*;
    use drawcraft_scene::Rect;

    /// A direct unrelated mutation must split the cell history transaction,
    /// rather than creating an undo entry that removes multiple unrelated edits.
    #[test]
    fn cell_session_cannot_absorb_unrelated_edits() {
        let mut e = Engine::default();
        let table = e.add_table(2, 2, Rect::new(20., 20., 180., 90.)).unwrap();
        let measure = |text: &str, _: Option<f64>| (text.len() as f64 * 12., 20.);
        e.begin_table_edit();
        assert!(e.edit_table_cell(table.id, 0, 0, "Step1".into(), measure));
        let note = e
            .add_text("Note".into(), Rect::new(300., 50., 400., 90.))
            .unwrap();
        assert!(e.edit_table_cell(table.id, 0, 0, "Step2".into(), measure));
        e.finish_table_edit();
        assert!(e.undo());
        assert_eq!(
            e.session.scene.table(table.id).unwrap().cell(0, 0),
            Some("Step1")
        );
        assert_eq!(e.session.scene.text(note.id), Some("Note"));
        assert!(e.undo());
        assert!(e.session.scene.text(note.id).is_none());
        assert_eq!(
            e.session.scene.table(table.id).unwrap().cell(0, 0),
            Some("Step1")
        );
        assert!(e.undo());
        assert_eq!(
            e.session.scene.table(table.id).unwrap().cell(0, 0),
            Some("")
        );
    }
}
