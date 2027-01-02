//! Desktop file dialogs and background storage operations; file schema lives in drawcraft_storage.
use drawcraft_scene::Scene;
use eframe::egui;
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, TryRecvError},
    },
};

/// Requests are shared by the menu and its keyboard shortcuts.
#[derive(Clone)]
pub(super) enum FileAction {
    New,
    Open,
    OpenPath(PathBuf),
    Save,
    SaveAs,
    // Internal second stage: the native picker has confirmed this destination.
    SaveTo(PathBuf),
    Close,
}

/// A worker returns data only after the complete file operation succeeds.
pub(super) enum FileResult {
    New,
    // The chooser has accepted a path; only now may the UI commit its live editor.
    SaveDestination(PathBuf),
    ConfirmSaveDestination(PathBuf),
    Saved(PathBuf, Scene),
    // The worker prepares the saved baseline as well as the scene, so the UI
    // can install a large drawing without copying all its objects on that frame.
    Opened(PathBuf, Scene, Box<Scene>),
    Close,
}

/// The last saved scene is retained for accurate unsaved-change detection, even after undo.
#[derive(Default)]
pub(super) struct DocumentFiles {
    path: Option<PathBuf>,
    saved: Arc<Scene>,
    dirty_cache: Cell<Option<(drawcraft_engine::DocumentStamp, bool)>>,
    pending: Option<Receiver<Result<Option<FileResult>, String>>>,
    dialogs: super::native_dialogs::NativeDialogs,
}

impl DocumentFiles {
    /// The canvas waits for the file operation instead of accepting edits behind a dialog.
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Display the exact native filename and real parent directory in the existing title panel.
    pub(super) fn title(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Untitled".into())
    }
    pub(super) fn folder(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.parent())
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Not saved".into())
    }

    pub(super) fn set_dialogs(&mut self, dialogs: super::native_dialogs::NativeDialogs) {
        self.dialogs = dialogs;
    }

    /// Capture the filename and snapshot at the beginning of a native dialog operation.
    pub(super) fn start(&mut self, action: FileAction, scene: Scene, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let current = self.path.clone();
        let saved = Arc::clone(&self.saved);
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        let dialogs = self.dialogs.clone();
        std::thread::spawn(move || {
            let result = execute(action, current, scene, &dialogs, Some(&saved));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    /// A canceled or failed dialog never changes the current path or saved baseline.
    pub(super) fn poll(&mut self) -> Option<Result<Option<FileResult>, String>> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(r) => r,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("File operation was interrupted".into()),
        };
        self.pending = None;
        Some(result)
    }

    /// A fresh blank document has no filename and no unsaved changes.
    pub(super) fn new_document(&mut self) {
        self.path = None;
        self.saved = Arc::new(Scene::default());
        self.dirty_cache.set(None);
    }

    /// Update the current filename only after a verified save or open.
    pub(super) fn saved(&mut self, path: PathBuf, scene: Scene) {
        self.path = Some(path);
        self.saved = Arc::new(scene);
        self.dirty_cache.set(None);
    }
    /// A named drawing deserves its own window when another file arrives from the OS.
    pub(super) fn is_named(&self) -> bool {
        self.path.is_some()
    }

    /// An exact comparison is still required after each actual document change
    /// (including undo). Repeated queries of the same state reuse its answer.
    pub(super) fn dirty_at(&self, scene: &Scene, stamp: drawcraft_engine::DocumentStamp) -> bool {
        if let Some((previous, dirty)) = self.dirty_cache.get()
            && previous == stamp
        {
            return dirty;
        }
        let dirty = self.dirty(scene);
        self.dirty_cache.set(Some((stamp, dirty)));
        dirty
    }

    /// Compare with the saved scene, so undoing back to the saved state is clean.
    pub(super) fn dirty(&self, scene: &Scene) -> bool {
        scene != self.saved.as_ref()
    }
}

/// Choose and confirm a native destination without touching the live document.
/// Cancellation returns no path; the caller has not committed its draft yet.
fn choose_save_path(
    current: Option<&Path>,
    dialogs: &super::native_dialogs::NativeDialogs,
) -> Result<Option<FileResult>, String> {
    let mut dialog = dialogs
        .file
        .clone()
        .set_title("Save DrawCraft drawing")
        .add_filter("DrawCraft", &["drawcraft"]);
    if let Some(current) = current {
        if let Some(parent) = current.parent() {
            dialog = dialog.set_directory(parent);
        }
        dialog = dialog.set_file_name(current.file_name().unwrap_or_default().to_string_lossy());
    } else {
        dialog = dialog.set_file_name("Untitled.drawcraft");
    }
    let Some(chosen) = dialog.save_file() else {
        return Ok(None);
    };
    let normalized = drawcraft_storage::native_path(&chosen);
    // Do not commit the live editor or write the normalized target until
    // its distinct replacement is explicitly confirmed in DrawCraft.
    Ok(Some(
        if super::native_dialogs::needs_replace_confirmation(&chosen, &normalized) {
            FileResult::ConfirmSaveDestination(normalized)
        } else {
            FileResult::SaveDestination(normalized)
        },
    ))
}

/// Dialog cancellation returns no result; errors retain the original drawing.
fn execute(
    action: FileAction,
    current: Option<PathBuf>,
    scene: Scene,
    dialogs: &super::native_dialogs::NativeDialogs,
    saved: Option<&Scene>,
) -> Result<Option<FileResult>, String> {
    match (action, current) {
        (FileAction::Save, Some(path)) => {
            drawcraft_storage::save_checked(&path, &scene, saved)?;
            Ok(Some(FileResult::Saved(path, scene)))
        }
        (FileAction::SaveTo(path), current) => {
            let same = current.as_ref().is_some_and(|old| {
                old == &path
                    || old
                        .canonicalize()
                        .ok()
                        .zip(path.canonicalize().ok())
                        .is_some_and(|(a, b)| a == b)
            });
            // A new/explicitly confirmed Save As destination uses the shared
            // lock; saving the same document still checks the saved baseline.
            drawcraft_storage::save_checked(&path, &scene, if same { saved } else { None })?;
            Ok(Some(FileResult::Saved(path, scene)))
        }
        (FileAction::Save, None) => choose_save_path(None, dialogs),
        (FileAction::SaveAs, current) => choose_save_path(current.as_deref(), dialogs),
        (FileAction::Open, _) => {
            let Some(path) = dialogs
                .file
                .clone()
                .set_title("Open DrawCraft drawing")
                .add_filter("DrawCraft", &["drawcraft"])
                .pick_file()
            else {
                return Ok(None);
            };
            open_native(path)
        }
        // A shell open is the same validated operation, minus the selector dialog.
        (FileAction::OpenPath(path), _) => open_native(path),
        (FileAction::New, _) => Ok(Some(FileResult::New)),
        (FileAction::Close, _) => Ok(Some(FileResult::Close)),
    }
}

/// One validated loading route for file picker and file-manager requests.
fn open_native(path: PathBuf) -> Result<Option<FileResult>, String> {
    let path = path
        .canonicalize()
        .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    // Keep the file manager's actual filename and content; never rebuild an unknown format.
    let scene = drawcraft_storage::load(&path)
        .map_err(|e| format!("Cannot open {}: {e}", path.display()))?;
    Ok(Some(FileResult::Opened(
        path,
        scene.clone(),
        Box::new(scene),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::{Rect, ShapeKind};

    /// External open requests skip only the picker, never storage validation or baseline tracking.
    #[test]
    fn opens_native_shell_path() {
        let dir =
            std::env::temp_dir().join(format!("drawcraft-native-open-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Circuit γ.drawcraft");
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, Rect::new(2., 3., 60., 90.))
            .unwrap();
        drawcraft_storage::save(&path, &scene).unwrap();
        let result = execute(
            FileAction::OpenPath(path.clone()),
            None,
            Scene::default(),
            &Default::default(),
            None,
        )
        .unwrap();
        let Some(FileResult::Opened(opened, loaded, baseline)) = result else {
            panic!("expected document")
        };
        assert_eq!(opened, path.canonicalize().unwrap());
        assert_eq!(scene, loaded);
        assert_eq!(loaded, *baseline);
        assert!(
            execute(
                FileAction::OpenPath(dir.join("missing.drawcraft")),
                None,
                Scene::default(),
                &Default::default(),
                None
            )
            .is_err()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A confirmed chooser destination writes the actual snapshot through
    /// the same native storage path as Save, without changing the old file.
    #[test]
    fn confirmed_save_destination_writes_exact_snapshot() {
        let dir =
            std::env::temp_dir().join(format!("drawcraft-confirmed-save-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(dir.clone());
        let old = dir.join("old.drawcraft");
        let new = dir.join("new.drawcraft");
        let original = Scene::default();
        drawcraft_storage::save(&old, &original).unwrap();
        let mut snapshot = original.clone();
        snapshot
            .add_text("Completed draft".into(), Rect::new(1., 1., 120., 30.))
            .unwrap();
        let result = execute(
            FileAction::SaveTo(new.clone()),
            Some(old.clone()),
            snapshot.clone(),
            &Default::default(),
            None,
        )
        .unwrap();
        assert!(
            matches!(result,Some(FileResult::Saved(path,scene)) if path==new && scene==snapshot)
        );
        assert_eq!(drawcraft_storage::load(&new).unwrap(), snapshot);
        assert_eq!(drawcraft_storage::load(&old).unwrap(), original);
    }

    #[test]
    fn cached_dirty_state_tracks_nonvisual_groups_and_undo_to_saved() {
        let mut files = DocumentFiles::default();
        let mut engine = drawcraft_engine::Engine::default();
        let bounds = Rect::new(1., 1., 10., 10.);
        let a = engine.add_text("a".into(), bounds).unwrap();
        let b = engine.add_text("b".into(), bounds).unwrap();
        files.saved(PathBuf::from("test.drawcraft"), engine.scene().clone());
        assert!(!files.dirty_at(engine.scene(), engine.document_stamp()));
        let previous_render = engine.revision();
        let previous_stamp = engine.document_stamp();
        assert!(engine.group_objects(&[a.id, b.id]));
        assert_eq!(engine.revision(), previous_render);
        assert_ne!(engine.document_stamp(), previous_stamp);
        assert!(files.dirty_at(engine.scene(), engine.document_stamp()));
        assert!(files.dirty_at(engine.scene(), engine.document_stamp()));
        assert!(engine.undo());
        assert!(!files.dirty_at(engine.scene(), engine.document_stamp()));
        assert!(engine.redo());
        assert!(files.dirty_at(engine.scene(), engine.document_stamp()));
        files.saved(PathBuf::from("test.drawcraft"), engine.scene().clone());
        assert!(!files.dirty_at(engine.scene(), engine.document_stamp()));
        engine.open_scene(Scene::default()).unwrap();
        files.new_document();
        assert!(!files.dirty_at(engine.scene(), engine.document_stamp()));
    }

    #[test]
    fn named_desktop_save_reports_external_change_and_keeps_dirty_baseline() {
        let dir =
            std::env::temp_dir().join(format!("drawcraft-desktop-conflict-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("drawing.drawcraft");
        let mut original = Scene::default();
        original
            .add_shape(ShapeKind::Rectangle, Rect::new(1., 1., 20., 20.))
            .unwrap();
        drawcraft_storage::save(&path, &original).unwrap();
        let mut files = DocumentFiles::default();
        files.saved(path.clone(), original.clone());
        let mut ours = original.clone();
        ours.add_text("unsaved".into(), Rect::new(5., 30., 80., 50.))
            .unwrap();
        let mut external = original.clone();
        external
            .add_shape(ShapeKind::Circle, Rect::new(100., 100., 130., 130.))
            .unwrap();
        drawcraft_storage::save_checked(&path, &external, Some(&original)).unwrap();
        let ctx = egui::Context::default();
        files.start(FileAction::Save, ours.clone(), &ctx);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let error = loop {
            if let Some(result) = files.poll() {
                match result {
                    Err(error) => break error,
                    Ok(_) => panic!("stale save succeeded"),
                }
            }
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert!(error.contains("changed on disk"));
        assert!(files.dirty(&ours));
        assert!(!files.dirty(&original));
        assert_eq!(drawcraft_storage::load(&path).unwrap(), external);
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Dirty state follows content rather than selection or history changes.
    #[test]
    fn saved_document_baseline() {
        let mut files = DocumentFiles::default();
        let mut scene = Scene::default();
        assert!(!files.dirty(&scene));
        scene
            .add_shape(ShapeKind::Rectangle, Rect::new(1., 1., 10., 10.))
            .unwrap();
        assert!(files.dirty(&scene));
        files.saved(PathBuf::from("test.drawcraft"), scene.clone());
        assert!(!files.dirty(&scene));
        assert_eq!(files.title(), "test.drawcraft");
    }
}

#[cfg(test)]
mod stability_path_tests {
    use super::*;
    use drawcraft_scene::{Rect, ShapeKind};

    /// A validated native document must save back to its real opened target,
    /// whether the suffix is uppercase or the shell used an alias to a suffixless file.
    #[cfg(unix)]
    #[test]
    fn reopened_native_paths_can_save_without_replacing_alias() {
        let dir =
            std::env::temp_dir().join(format!("drawcraft-path-stability-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        // Remove only this test's files even if an assertion fails.
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(dir.clone());
        let original = dir.join("original.drawcraft");
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, Rect::new(0., 0., 40., 40.))
            .unwrap();
        for name in ["UPPER.DRAWCRAFT", "without-extension"] {
            drawcraft_storage::save(&original, &scene).unwrap();
            let target = dir.join(name);
            std::fs::rename(&original, &target).unwrap();
            let alias = dir.join(format!("{name}.alias.drawcraft"));
            std::os::unix::fs::symlink(&target, &alias).unwrap();
            let opened = open_native(alias.clone()).unwrap().unwrap();
            let FileResult::Opened(path, mut loaded, baseline) = opened else {
                panic!("not a drawing")
            };
            assert_eq!(loaded, *baseline);
            loaded
                .add_shape(ShapeKind::Circle, Rect::new(50., 50., 90., 90.))
                .unwrap();
            let result = execute(
                FileAction::Save,
                Some(path),
                loaded.clone(),
                &Default::default(),
                Some(&baseline),
            )
            .unwrap();
            assert!(
                matches!(result, Some(FileResult::Saved(path, saved)) if path == target && saved == loaded)
            );
            assert_eq!(drawcraft_storage::load(&target).unwrap(), loaded);
            assert!(
                std::fs::symlink_metadata(&alias)
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
