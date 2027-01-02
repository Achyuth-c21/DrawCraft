//! Approved Export Image dialog (Toolbar frame 1879); file writing remains in drawcraft_export.
use super::{Palette, panel};
use drawcraft_export::{Format, Options};
use drawcraft_scene::Scene;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, TryRecvError},
};

/// Native chooser success may still require explicit confirmation if the
/// extension changed the destination. Preserve the chosen options through it.
struct ExportRequest {
    path: PathBuf,
    format: Format,
    options: Options,
}
enum ExportResult {
    Saved,
    ConfirmReplace(ExportRequest),
}

/// A transient export snapshot, cached preview and background native save dialog.
#[derive(Default)]
pub(super) struct ExportPanel {
    scene: Option<Scene>,
    name: String,
    options: Options,
    preview: Option<egui::TextureHandle>,
    // Visual options and the actual preview allocation width.
    preview_key: Option<(bool, bool, u32)>,
    pending: Option<Receiver<Result<Option<ExportResult>, String>>>,
    overwrite: Option<ExportRequest>,
    notice: Option<String>,
    dialogs: super::native_dialogs::NativeDialogs,
}
impl ExportPanel {
    pub fn open(&self) -> bool {
        self.scene.is_some()
    }
    /// Start from a stable drawing snapshot. User changes to export options never affect the scene.
    pub fn show(&mut self, scene: Scene, name: String) {
        self.scene = Some(scene);
        self.name = name;
        self.preview = None;
        self.preview_key = None;
        self.notice = None;
        self.overwrite = None;
        self.options = Options::default();
    }
    pub(super) fn set_dialogs(&mut self, dialogs: super::native_dialogs::NativeDialogs) {
        self.dialogs = dialogs;
    }
    /// Keep the file picker and encoding off the UI thread; canceling is harmless.
    fn start(&mut self, format: Format, ctx: &egui::Context) {
        if self.pending.is_some() || self.overwrite.is_some() {
            return;
        }
        let Some(scene) = self.scene.clone() else {
            return;
        };
        if scene.shapes().is_empty() {
            self.notice = Some("Select at least one object before exporting".into());
            return;
        }
        let opts = self.options;
        let name = std::path::Path::new(&self.name)
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        self.notice = None;
        let ctx = ctx.clone();
        let dialogs = self.dialogs.clone();
        std::thread::spawn(move || {
            let result = (|| {
                let ext = format.extension();
                let Some(chosen) = dialogs
                    .file
                    .clone()
                    .set_title("Export DrawCraft image")
                    .add_filter(ext.to_uppercase(), &[ext])
                    .set_file_name(format!("{name}.{ext}"))
                    .save_file()
                else {
                    return Ok(None);
                };
                let path = drawcraft_export::export_path(&chosen, format);
                if super::native_dialogs::needs_replace_confirmation(&chosen, &path) {
                    return Ok(Some(ExportResult::ConfirmReplace(ExportRequest {
                        path,
                        format,
                        options: opts,
                    })));
                }
                drawcraft_export::save(&path, &scene, format, opts)?;
                Ok(Some(ExportResult::Saved))
            })();
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn resolve_overwrite(&mut self, replace: bool, ctx: &egui::Context) {
        let Some(request) = self.overwrite.take() else {
            return;
        };
        if !replace {
            return;
        }
        let Some(scene) = self.scene.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result =
                drawcraft_export::save(&request.path, &scene, request.format, request.options)
                    .map(|_| Some(ExportResult::Saved));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    fn poll(&mut self) {
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => Err("Export interrupted".into()),
            };
            self.pending = None;
            self.notice = match result {
                // A confirmed write completes the export workflow; keeping the preview open
                // with a saved-path notice previously forced the user to dismiss it again.
                Ok(Some(ExportResult::Saved)) => {
                    self.scene = None;
                    self.preview = None;
                    None
                }
                Ok(Some(ExportResult::ConfirmReplace(request))) => {
                    self.overwrite = Some(request);
                    None
                }
                // Cancellation and write errors keep the selection and options available to retry.
                Ok(None) => None,
                Err(e) => Some(e),
            };
        }
    }

    /// Center the measured 760×323 Toolbar dialog, scaling only when a smaller window needs it.
    pub fn paint(&mut self, ui: &mut egui::Ui, screen: Rect, colors: Palette) {
        self.poll();
        let Some(scene) = &self.scene else {
            return;
        };
        let ctx = ui.ctx().clone();
        if let Some(request) = &self.overwrite {
            // This owned confirmation cannot be hidden behind the desktop
            // window. No export controls or document gestures run underneath.
            let mut choice = ui
                .input(|i| i.key_pressed(egui::Key::Escape))
                .then_some(false);
            egui::Window::new("Replace exported image?")
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(&ctx, |ui| {
                    ui.label(format!("Replace {}?", request.path.display()));
                    ui.horizontal(|ui| {
                        if ui.button("Replace").clicked() {
                            choice = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            choice = Some(false);
                        }
                    });
                });
            if let Some(replace) = choice {
                self.resolve_overwrite(replace, &ctx);
            }
            return;
        }
        if self.pending.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.scene = None;
            return;
        }
        let scale = ((screen.width() - 24.) / 760.)
            .min((screen.height() - 24.) / 323.)
            .min(1.);
        // Clamping up to the minimum manufactured an oversized modal on
        // forced tiny surfaces. Suspend painting until the existing design
        // fits; retain the export snapshot and keep Escape available.
        if !scale.is_finite() || scale < 0.1 {
            return;
        }
        let r = Rect::from_center_size(screen.center(), Vec2::new(760., 323.) * scale);
        let mut close = false;
        let mut export = None;
        // Preserve the approved preview proportion, but bound its actual
        // texture allocation by the backend. This is display-only, not
        // the export file scale or scene geometry.
        let limit = ui.input(|i| u32::try_from(i.max_texture_side).unwrap_or(u32::MAX));
        let preview_width = limit.clamp(1, 1140);
        let preview_height = (480 * preview_width / 1140).max(1);
        let key = (self.options.background, self.options.dark, preview_width);
        if self.preview_key != Some(key) {
            self.preview_key = Some(key);
            self.preview =
                drawcraft_export::preview(scene, self.options, preview_width, preview_height)
                    .ok()
                    .map(|pix| {
                        ctx.load_texture(
                            "export-preview",
                            egui::ColorImage::from_rgba_premultiplied(
                                [pix.width() as usize, pix.height() as usize],
                                pix.data(),
                            ),
                            egui::TextureOptions::LINEAR,
                        )
                    });
        }
        egui::Area::new(egui::Id::unique("native-export-panel"))
            .order(egui::Order::Foreground)
            .fixed_pos(r.min)
            .movable(false)
            .fade_in(false)
            .show(&ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(r.size(), Sense::hover());
                panel(ui.painter(), r, colors, scale);
                let rect = |x: f32, y: f32, w: f32, h: f32| {
                    Rect::from_min_size(r.min + Vec2::new(x, y) * scale, Vec2::new(w, h) * scale)
                };
                ui.painter().text(
                    rect(280., 6., 200., 32.).center(),
                    Align2::CENTER_CENTER,
                    "Export Image",
                    FontId::new(16. * scale, egui::FontFamily::Name("Inter SemiBold".into())),
                    colors.text,
                );
                let cross = rect(722., 6., 32., 32.);
                let response = ui.interact(
                    cross,
                    ui.scope_id().with("export-close"),
                    if self.pending.is_none() {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                // Icon-only close needs a label and the same keyboard focus
                // border as the other export controls.
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        self.pending.is_none() && ui.is_enabled(),
                        "Close export panel",
                    )
                });
                ui.painter().rect_filled(
                    cross,
                    8. * scale,
                    if response.hovered() {
                        colors.active
                    } else {
                        colors.button
                    },
                );
                if response.has_focus() && self.pending.is_none() {
                    ui.painter().rect_stroke(
                        cross,
                        8. * scale,
                        Stroke::new(scale, colors.active_border),
                        StrokeKind::Inside,
                    );
                }
                for (a, b) in [
                    (Vec2::new(-5., -5.), Vec2::new(5., 5.)),
                    (Vec2::new(-5., 5.), Vec2::new(5., -5.)),
                ] {
                    ui.painter().line_segment(
                        [cross.center() + a * scale, cross.center() + b * scale],
                        Stroke::new(1.6 * scale, colors.text),
                    );
                }
                close = response.clicked();
                ui.painter()
                    .rect_filled(rect(6., 43., 748., 1.), 0., colors.border);
                let preview = rect(6., 49., 599., 268.);
                // Checkerboard identifies genuinely transparent exports; opaque previews use chosen surface.
                let background = if self.options.dark {
                    Color32::from_rgb(23, 24, 27)
                } else {
                    Color32::WHITE
                };
                ui.painter().rect(
                    preview,
                    8. * scale,
                    background,
                    Stroke::new(1., colors.border),
                    StrokeKind::Inside,
                );
                let inner = preview.shrink(8. * scale);
                if !self.options.background {
                    let tile = 10. * scale;
                    for y in 0..(inner.height() / tile).ceil() as usize {
                        for x in 0..(inner.width() / tile).ceil() as usize {
                            let cell = Rect::from_min_size(
                                inner.min + Vec2::new(x as f32, y as f32) * tile,
                                Vec2::splat(tile),
                            )
                            .intersect(inner);
                            if (x + y) % 2 == 0 {
                                ui.painter().rect_filled(
                                    cell,
                                    0.,
                                    if self.options.dark {
                                        Color32::from_rgb(48, 50, 55)
                                    } else {
                                        Color32::from_rgb(232, 233, 235)
                                    },
                                );
                            }
                        }
                    }
                }
                if let Some(tex) = &self.preview {
                    let size = tex.resolution_vec2();
                    let size = size * (inner.width() / size.x).min(inner.height() / size.y);
                    ui.painter().image(
                        tex.id(),
                        Rect::from_center_size(inner.center(), size),
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().text(
                        inner.center(),
                        Align2::CENTER_CENTER,
                        "Nothing to export",
                        FontId::proportional(14. * scale),
                        colors.secondary,
                    );
                }
                let enabled = self.pending.is_none();
                if text_button(
                    ui,
                    rect(610., 49., 144., 36.),
                    "With background",
                    self.options.background,
                    enabled,
                    colors,
                    scale,
                ) {
                    self.options.background = !self.options.background;
                    ctx.request_repaint();
                }
                if text_button(
                    ui,
                    rect(610., 90., 144., 36.),
                    "Dark mode",
                    self.options.dark,
                    enabled,
                    colors,
                    scale,
                ) {
                    self.options.dark = !self.options.dark;
                    ctx.request_repaint();
                }
                if text_button(
                    ui,
                    rect(610., 131., 144., 36.),
                    "Embed scene",
                    self.options.embed_scene,
                    enabled,
                    colors,
                    scale,
                ) {
                    self.options.embed_scene = !self.options.embed_scene;
                }
                ui.painter().text(
                    rect(610., 172., 144., 22.).center(),
                    Align2::CENTER_CENTER,
                    "Scale",
                    FontId::proportional(12. * scale),
                    colors.secondary,
                );
                for n in 1..=3 {
                    if text_button(
                        ui,
                        rect(610. + (n - 1) as f32 * (44.6667 + 5.), 199., 44.6667, 36.),
                        &format!("{n}x"),
                        self.options.scale == n,
                        enabled,
                        colors,
                        scale,
                    ) {
                        self.options.scale = n;
                    }
                }
                let can_export = enabled && !scene.shapes().is_empty();
                if text_button(
                    ui,
                    rect(610., 240., 144., 36.),
                    "Export PNG",
                    false,
                    can_export,
                    colors,
                    scale,
                ) {
                    export = Some(Format::Png);
                }
                if text_button(
                    ui,
                    rect(610., 281., 144., 36.),
                    "Export SVG",
                    false,
                    can_export,
                    colors,
                    scale,
                ) {
                    export = Some(Format::Svg);
                }
                if let Some(notice) = &self.notice {
                    super::title_label(
                        ui.painter(),
                        Pos2::new(preview.center().x, preview.bottom() - 12. * scale),
                        notice,
                        FontId::proportional(11. * scale),
                        colors.secondary,
                        preview.width() - 16. * scale,
                    );
                } else if self.pending.is_some() {
                    ui.painter().text(
                        Pos2::new(preview.center().x, preview.bottom() - 12. * scale),
                        Align2::CENTER_CENTER,
                        "Exporting…",
                        FontId::proportional(11. * scale),
                        colors.secondary,
                    );
                }
            });
        if close && self.pending.is_none() {
            self.scene = None;
            self.preview = None;
        }
        if let Some(format) = export {
            self.start(format, &ctx);
        }
    }
}

/// The grouped export controls share the approved button fills, selected border and typography.
fn text_button(
    ui: &mut egui::Ui,
    r: Rect,
    label: &str,
    selected: bool,
    enabled: bool,
    colors: Palette,
    scale: f32,
) -> bool {
    let response = ui.interact(
        r,
        ui.scope_id().with(label),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    // Expose real button semantics for keyboard and assistive input.
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::Role::Button,
            enabled && ui.is_enabled(),
            selected,
            label,
        )
    });
    ui.painter().rect(
        r,
        8. * scale,
        if selected || response.hovered() && enabled {
            colors.active
        } else {
            colors.button
        },
        if selected || (enabled && response.has_focus()) {
            Stroke::new(scale, colors.active_border)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );
    ui.painter().text(
        r.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(13. * scale),
        if enabled {
            colors.text
        } else {
            colors.disabled
        },
    );
    response.clicked() && enabled
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::{Rect as WorldRect, ShapeKind};
    /// Export controls must expose a visible focus outline and their real
    /// button label when activated via a keyboard.
    #[test]
    fn export_button_keyboard_focus_and_label() {
        let ctx = egui::Context::default();
        let r = Rect::from_min_size(Pos2::new(50., 50.), Vec2::new(144., 36.));
        let palette = Palette::new(false);
        let frame = |events, focus| {
            let mut activated = false;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    if focus {
                        ui.memory_mut(|m| m.request_focus(ui.scope_id().with("PNG")));
                    }
                    activated = text_button(ui, r, "PNG", false, true, palette, 1.);
                },
            );
            let outline=out.shapes.iter().any(|s|matches!(&s.shape,egui::Shape::Rect(shape) if shape.rect==r && shape.stroke.width>0. && shape.stroke.color==palette.active_border));
            let label = out.platform_output.events.iter().any(|e| {
                e.widget_info().role == egui::Role::Button
                    && e.widget_info().label.as_deref() == Some("PNG")
            });
            out.textures_delta.clear();
            (activated, outline, label)
        };
        let (_, outline, label) = frame(vec![], true);
        assert!(outline && label);
        let (activated, _, label) = frame(
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            false,
        );
        assert!(activated && label);
    }

    /// Export preview is a display texture, not the final export. It must
    /// respect the backend limit without changing the original document.
    #[test]
    fn export_preview_respects_backend_limit() {
        let ctx = egui::Context::default();
        crate::configure_fonts(&ctx);
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(0., 0., 2000., 200.))
            .unwrap();
        let mut panel = ExportPanel::default();
        panel.show(scene.clone(), "test".into());
        for limit in [1024, 2048, 1024] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    max_texture_side: Some(limit),
                    ..Default::default()
                },
                |ui| panel.paint(ui, screen, Palette::new(false)),
            );
            out.textures_delta.clear();
            assert!(
                panel
                    .preview
                    .as_ref()
                    .unwrap()
                    .resolution()
                    .iter()
                    .all(|n| *n <= limit)
            );
            assert_eq!(panel.scene.as_ref(), Some(&scene));
        }
    }

    /// A compositor-forced tiny surface cannot hold the approved dialog at
    /// even its minimum size. Keep its state until resize, without allocating.
    #[test]
    fn export_panel_suspends_when_tiny_and_resumes() {
        let ctx = egui::Context::default();
        crate::configure_fonts(&ctx);
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(10., 10., 80., 80.))
            .unwrap();
        let mut panel = ExportPanel::default();
        panel.show(scene.clone(), "test".into());
        let tiny = Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.));
        let frame = |panel: &mut ExportPanel, screen, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| panel.paint(ui, screen, Palette::new(false)),
            );
            out.textures_delta.clear();
        };
        frame(&mut panel, tiny, vec![]);
        assert!(panel.open());
        assert!(
            panel.preview.is_none(),
            "tiny dialog must not allocate an unusable texture"
        );
        let normal = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        frame(&mut panel, normal, vec![]);
        assert!(panel.preview.is_some());
        frame(
            &mut panel,
            tiny,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(!panel.open());
    }

    /// Exercise the real toolbar: with no selection it must not open, and a selected
    /// group must exclude a distant unselected object from preview and file output.
    #[test]
    fn toolbar_exports_only_selected_objects() {
        use crate::{BUTTON_H, DrawCraft, GAP, PAD, toolbar_button_width, toolbar_layout};
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 700.));
        let utility = toolbar_layout(screen)[2];
        let width = toolbar_button_width(screen.width());
        let scale = utility.height() / 60.;
        let pos = utility.min
            + Vec2::new(PAD + 3. * (width + GAP) + width / 2., PAD + BUTTON_H / 2.) * scale;
        let mut app = DrawCraft::default();
        let mut scene = Scene::default();
        let outside = scene
            .add_shape(
                ShapeKind::Circle,
                WorldRect::new(-500., -500., -450., -450.),
            )
            .unwrap();
        app.shape_canvas.open_document(scene.clone()).unwrap();
        let frame = |app: &mut DrawCraft, events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    app.paint_utility_panel(ui, utility, Palette::new(false), width, scale);
                },
            );
            output.textures_delta.clear();
        };
        let click = |app: &mut DrawCraft| {
            frame(app, vec![egui::Event::PointerMoved(pos)]);
            for pressed in [true, false] {
                frame(
                    app,
                    vec![egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
        };
        frame(&mut app, vec![]);
        click(&mut app);
        assert!(
            !app.export.open(),
            "without a selection there is nothing to export"
        );
        let mut group = Scene::default();
        let a = group
            .add_shape(ShapeKind::Rectangle, WorldRect::new(0., 0., 40., 40.))
            .unwrap();
        let b = group
            .add_text("$x^2$".into(), WorldRect::new(50., 0., 100., 40.))
            .unwrap();
        assert!(group.group_shapes(&[a.id, b.id]));
        app.shape_canvas
            .insert_library(&group, screen, screen)
            .unwrap();
        click(&mut app);
        let snapshot = app
            .export
            .scene
            .as_ref()
            .expect("selected group opens export");
        assert_eq!(snapshot.shapes().len(), 2);
        assert!(snapshot.shapes().iter().all(|s| s.id != outside.id));
        assert!(snapshot.group_of(snapshot.shapes()[0].id).is_some());
        assert_eq!(app.shape_canvas.document_snapshot().shapes().len(), 3);
    }

    /// A completed write dismisses the dialog, unlike cancellation or a failed write.
    #[test]
    fn successful_write_closes_export_dialog() {
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(0., 0., 40., 40.))
            .unwrap();
        let mut panel = ExportPanel::default();
        panel.show(scene, "Test.drawcraft".into());
        for result in [
            Ok(None),
            Err("Unable to write".into()),
            Ok(Some(ExportResult::Saved)),
        ] {
            let success = matches!(&result, Ok(Some(_)));
            let (tx, rx) = mpsc::channel();
            panel.pending = Some(rx);
            tx.send(result).unwrap();
            panel.poll();
            assert_eq!(panel.open(), !success);
            assert!(panel.pending.is_none());
        }
    }

    #[test]
    fn normalized_export_requires_explicit_replacement() {
        let dir =
            std::env::temp_dir().join(format!("drawcraft-export-confirm-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(dir.clone());
        let chosen = dir.join("old");
        let path = drawcraft_export::export_path(&chosen, Format::Png);
        std::fs::write(&path, b"original image").unwrap();
        assert!(super::super::native_dialogs::needs_replace_confirmation(
            &chosen, &path
        ));
        assert!(!super::super::native_dialogs::needs_replace_confirmation(
            &path, &path
        ));
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(10., 10., 70., 70.))
            .unwrap();
        let mut panel = ExportPanel::default();
        panel.show(scene, "test".into());
        let ctx = egui::Context::default();
        for replace in [false, true] {
            let (tx, rx) = mpsc::channel();
            panel.pending = Some(rx);
            tx.send(Ok(Some(ExportResult::ConfirmReplace(ExportRequest {
                path: path.clone(),
                format: Format::Png,
                options: Options::default(),
            }))))
            .unwrap();
            panel.poll();
            assert_eq!(std::fs::read(&path).unwrap(), b"original image");
            assert!(panel.open() && panel.overwrite.is_some());
            panel.resolve_overwrite(replace, &ctx);
            if replace {
                let started = std::time::Instant::now();
                while panel.pending.is_some() {
                    panel.poll();
                    assert!(started.elapsed() < std::time::Duration::from_secs(10));
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                assert!(!panel.open());
                assert!(
                    std::fs::read(&path)
                        .unwrap()
                        .starts_with(b"\x89PNG\r\n\x1a\n")
                );
            } else {
                assert!(panel.open() && panel.pending.is_none());
                assert_eq!(std::fs::read(&path).unwrap(), b"original image");
            }
        }
    }

    #[test]
    fn export_panel_controls_change_only_export_options() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1000., 700.));
        let mut scene = Scene::default();
        scene
            .add_shape(ShapeKind::Rectangle, WorldRect::new(20., 20., 120., 70.))
            .unwrap();
        let mut panel = ExportPanel::default();
        panel.show(scene.clone(), "Test.drawcraft".into());
        let frame = |panel: &mut ExportPanel, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| panel.paint(ui, screen, Palette::new(false)),
            );
            out.textures_delta.clear();
        };
        frame(&mut panel, vec![]);
        frame(&mut panel, vec![]);
        let r = ctx
            .memory(|m| m.area_rect(egui::Id::unique("native-export-panel")))
            .unwrap();
        assert!((r.width() - 760.).abs() < 1.);
        let click = |panel: &mut ExportPanel, pos: Pos2| {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(panel, vec![egui::Event::PointerMoved(pos)]);
            frame(panel, vec![button(true)]);
            frame(panel, vec![button(false)]);
        };
        click(&mut panel, r.min + Vec2::new(680., 67.));
        assert!(!panel.options.background);
        click(&mut panel, r.min + Vec2::new(680., 108.));
        assert!(panel.options.dark);
        click(&mut panel, r.min + Vec2::new(680., 149.));
        assert!(panel.options.embed_scene);
        click(&mut panel, r.min + Vec2::new(732., 216.));
        assert_eq!(panel.options.scale, 3);
        assert_eq!(panel.scene.as_ref(), Some(&scene));
        click(&mut panel, r.min + Vec2::new(738., 22.));
        assert!(!panel.open());
    }
}
