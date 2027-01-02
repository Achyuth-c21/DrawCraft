//! Desktop native image picker and background decoding; the shared engine owns imported objects.

use drawcraft_render::{ImportedImage, SUPPORTED_EXTENSIONS};
use drawcraft_scene::Rect;
use eframe::egui;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// A pending result is consumed once; the desktop remains responsive while the user chooses a file.
#[derive(Default)]
pub(super) struct ImageImport {
    pending: Option<Receiver<Result<Option<ImportedImage>, String>>>,
}

impl ImageImport {
    /// Avoid overlapping an image picker and a native drawing file operation.
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some()
    }

    /// Open the native dialog once, then decode only the user-selected local image on a worker.
    pub(super) fn open(&mut self, ctx: &egui::Context, parent: &eframe::Frame) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        // Collect the real native window handle while on the UI thread. The
        // app's existing busy-close guard keeps the parent alive until this
        // worker completes, so the portal can correctly stack/focus the picker.
        let dialog = rfd::FileDialog::new()
            .set_title("Import image")
            .add_filter("Images", SUPPORTED_EXTENSIONS)
            .set_parent(parent);
        std::thread::spawn(move || {
            let path = dialog.pick_file();
            let result = path
                .map(|path| drawcraft_render::load_image(&path))
                .transpose();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    /// Capture the parent before spawning. Keep the existing import busy/close
    /// guard active until the error dialog closes, just as for the chooser.
    pub(super) fn show_error(
        &mut self,
        message: String,
        ctx: &egui::Context,
        parent: &eframe::Frame,
    ) {
        if self.pending.is_some() {
            return;
        }
        let dialog = rfd::MessageDialog::new()
            .set_parent(parent)
            .set_title("Image import")
            .set_description(message)
            .set_level(rfd::MessageLevel::Error);
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            dialog.show();
            let _ = tx.send(Ok(None));
            ctx.request_repaint();
        });
    }

    /// Poll without blocking the canvas; cancellation leaves the scene unchanged.
    pub(super) fn poll(
        &mut self,
        screen: egui::Rect,
    ) -> Option<Result<Option<ImportedImage>, String>> {
        // Placement needs a positive viewport. The old consumer opened the
        // queue even while minimized, then rejected the resulting zero-size
        // geometry and lost the decoded image. Leave it queued until drawable.
        if !screen.is_finite() || !screen.is_positive() {
            return None;
        }
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("Image import was interrupted".into()),
        };
        self.pending = None;
        Some(result)
    }
}

/// Fit a newly imported image in the center without distorting its aspect ratio or enlarging small files.
pub(super) fn placement(image: &ImportedImage, screen: egui::Rect) -> Rect {
    let width = image.logical_width.max(1.);
    let height = image.logical_height.max(1.);
    let scale = 1_f64
        .min(f64::from(screen.width()) * 0.6 / width)
        .min(f64::from(screen.height()) * 0.6 / height);
    let (w, h) = (width * scale, height * scale);
    let (x, y) = (
        (f64::from(screen.width()) - w) / 2.,
        (f64::from(screen.height()) - h) / 2.,
    );
    Rect::new(x, y, x + w, y + h)
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::ImageAsset;
    /// Imported image placement preserves aspect ratio and does not enlarge small assets.
    #[test]
    fn fit_image_to_canvas() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
        let image = ImportedImage {
            asset: ImageAsset::from_rgba(1, 1, vec![0; 4]).unwrap(),
            logical_width: 1600.,
            logical_height: 800.,
        };
        let bounds = placement(&image, screen);
        assert_eq!(bounds.width(), 480.);
        assert_eq!(bounds.height(), 240.);
        assert_eq!(bounds.center(), drawcraft_scene::Point::new(400., 300.));
        let small = ImportedImage {
            asset: ImageAsset::from_rgba(1, 1, vec![0; 4]).unwrap(),
            logical_width: 40.,
            logical_height: 20.,
        };
        assert_eq!(placement(&small, screen).width(), 40.);
    }
}

#[cfg(test)]
mod stability_import_tests {
    use super::*;

    /// A decoded result must remain pending until a drawable window is available.
    #[test]
    fn minimized_viewport_does_not_consume_import() {
        let (send, receive) = mpsc::channel();
        send.send(Ok(Some(ImportedImage {
            asset: drawcraft_scene::ImageAsset::from_rgba(1, 1, vec![255; 4]).unwrap(),
            logical_width: 20.,
            logical_height: 10.,
        })))
        .unwrap();
        let mut import = ImageImport {
            pending: Some(receive),
        };
        let empty = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::ZERO);
        assert!(import.poll(empty).is_none());
        assert!(import.busy());
        let visible = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800., 600.));
        assert!(matches!(import.poll(visible), Some(Ok(Some(_)))));
        assert!(!import.busy());
    }
}
