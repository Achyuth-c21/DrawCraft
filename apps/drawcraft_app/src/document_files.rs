//! Desktop file dialogs and background storage operations; file schema lives in drawcraft_storage.
use drawcraft_scene::Scene;
use eframe::egui;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
};

/// Requests are shared by the menu and its keyboard shortcuts.
#[derive(Clone)]
pub(super) enum FileAction {
    New,
    Open,
    OpenPath(PathBuf),
    Save,
    SaveAs,
    Close,
}

/// A worker returns data only after the complete file operation succeeds.
pub(super) enum FileResult {
    New,
    Saved(PathBuf, Scene),
    Opened(PathBuf, Scene),
    Close,
}

/// The last saved scene is retained for accurate unsaved-change detection, even after undo.
#[derive(Default)]
pub(super) struct DocumentFiles {
    path: Option<PathBuf>,
    saved: Scene,
    pending: Option<Receiver<Result<Option<FileResult>, String>>>,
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

    /// Capture the filename and snapshot at the beginning of a native dialog operation.
    pub(super) fn start(&mut self, action: FileAction, scene: Scene, ctx: &egui::Context) {
        if self.busy() {
            return;
        }
        let current = self.path.clone();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = execute(action, current, scene);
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
        self.saved = Scene::default();
    }

    /// Update the current filename only after a verified save or open.
    pub(super) fn saved(&mut self, path: PathBuf, scene: Scene) {
        self.path = Some(path);
        self.saved = scene;
    }
    /// A named drawing deserves its own window when another file arrives from the OS.
    pub(super) fn is_named(&self) -> bool {
        self.path.is_some()
    }

    /// Compare with the saved scene, so undoing back to the saved state is clean.
    pub(super) fn dirty(&self, scene: &Scene) -> bool {
        scene != &self.saved
    }
}

/// Save uses the current file path; Save As always chooses a new name.
fn choose_save(
    current: Option<&Path>,
    scene: &Scene,
    force_dialog: bool,
) -> Result<Option<PathBuf>, String> {
    let path = if let Some(path) = current.filter(|_| !force_dialog) {
        path.to_owned()
    } else {
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save DrawCraft drawing")
            .add_filter("DrawCraft", &["drawcraft"]);
        if let Some(current) = current {
            if let Some(parent) = current.parent() {
                dialog = dialog.set_directory(parent);
            }
            dialog =
                dialog.set_file_name(current.file_name().unwrap_or_default().to_string_lossy());
        } else {
            dialog = dialog.set_file_name("Untitled.drawcraft");
        }
        let Some(chosen) = dialog.save_file() else {
            return Ok(None);
        };
        let normalized = drawcraft_storage::native_path(&chosen);
        // If the extension was appended, the native dialog may not have confirmed this actual target.
        if normalized != chosen
            && normalized.exists()
            && rfd::MessageDialog::new()
                .set_title("Replace drawing?")
                .set_description(format!("Replace {}?", normalized.display()))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                != rfd::MessageDialogResult::Yes
        {
            return Ok(None);
        }
        normalized
    };
    drawcraft_storage::save(&path, scene)?;
    Ok(Some(path))
}

/// Dialog cancellation returns no result; errors retain the original drawing.
fn execute(
    action: FileAction,
    current: Option<PathBuf>,
    scene: Scene,
) -> Result<Option<FileResult>, String> {
    match action {
        FileAction::Save | FileAction::SaveAs => Ok(choose_save(
            current.as_deref(),
            &scene,
            matches!(action, FileAction::SaveAs),
        )?
        .map(|path| FileResult::Saved(path, scene))),
        FileAction::Open => {
            let Some(path) = rfd::FileDialog::new()
                .set_title("Open DrawCraft drawing")
                .add_filter("DrawCraft", &["drawcraft"])
                .pick_file()
            else {
                return Ok(None);
            };
            open_native(path)
        }
        // A shell open is the same validated operation, minus the selector dialog.
        FileAction::OpenPath(path) => open_native(path),
        FileAction::New => Ok(Some(FileResult::New)),
        FileAction::Close => Ok(Some(FileResult::Close)),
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
    Ok(Some(FileResult::Opened(path, scene)))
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
        let result = execute(FileAction::OpenPath(path.clone()), None, Scene::default()).unwrap();
        let Some(FileResult::Opened(opened, loaded)) = result else {
            panic!("expected document")
        };
        assert_eq!(opened, path.canonicalize().unwrap());
        assert_eq!(scene, loaded);
        assert!(
            execute(
                FileAction::OpenPath(dir.join("missing.drawcraft")),
                None,
                Scene::default()
            )
            .is_err()
        );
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
            let FileResult::Opened(path, mut loaded) = opened else {
                panic!("not a drawing")
            };
            loaded
                .add_shape(ShapeKind::Circle, Rect::new(50., 50., 90., 90.))
                .unwrap();
            let result = choose_save(Some(&path), &loaded, false);
            assert_eq!(result.unwrap(), Some(target.clone()));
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
