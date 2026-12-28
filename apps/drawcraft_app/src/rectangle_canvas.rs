//! Desktop adapter for rectangle gestures and CPU-rendered scene presentation.

use drawcraft_engine::Engine;
use drawcraft_scene::Point;
use eframe::egui::{self, Color32, Pos2, Rect};

/// The raster cache is reused until drawing, size, scale, or theme changes.
#[derive(Clone, Copy, PartialEq, Eq)]
struct RasterKey {
    revision: u64,
    size: [u32; 2],
    density: u32,
    color: Color32,
}

/// Owns the shared engine and the desktop-only GPU texture for the canvas.
#[derive(Default)]
pub(super) struct RectangleCanvas {
    engine: Engine,
    texture: Option<egui::TextureHandle>,
    key: Option<RasterKey>,
}

impl RectangleCanvas {
    /// Forward canvas-origin gestures; return true only after committing a rectangle.
    pub(super) fn interact(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
    ) -> bool {
        if !enabled || !ui.input(|i| i.focused) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.engine.cancel_rectangle();
            return false;
        }
        ui.input(|input| {
            // Read actual press/release positions, keeping a drag anchored to its first point.
            for event in &input.events {
                match event {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        ..
                    } if screen.contains(*pos) && !occupied.iter().any(|r| r.contains(*pos)) => {
                        self.engine.begin_rectangle(canvas_point(*pos, screen));
                    }
                    egui::Event::PointerMoved(pos) => {
                        self.engine.update_rectangle(canvas_point(*pos, screen))
                    }
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        self.engine.update_rectangle(canvas_point(*pos, screen));
                        // A valid shape finishes the one-shot rectangle tool.
                        if self.engine.finish_rectangle().is_some() {
                            return true;
                        }
                    }
                    _ => {}
                }
            }
            // Avoid a stale draft when the window misses the release outside its surface.
            if !input.pointer.primary_down() {
                self.engine.cancel_rectangle();
            }
            false
        })
    }

    /// Route Select-tool gestures to the engine without changing toolbar hit areas.
    pub(super) fn interact_selection(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
    ) {
        if !enabled || !ui.input(|i| i.focused) {
            self.engine.cancel_move();
            return;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.engine.clear_selection();
            return;
        }
        ui.input(|input| {
            for event in &input.events {
                match event {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        ..
                    } if screen.contains(*pos) && !occupied.iter().any(|r| r.contains(*pos)) => {
                        self.engine.begin_selection(canvas_point(*pos, screen));
                    }
                    egui::Event::PointerMoved(pos) => {
                        self.engine.update_move(canvas_point(*pos, screen))
                    }
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        self.engine.update_move(canvas_point(*pos, screen));
                        self.engine.finish_move();
                    }
                    _ => {}
                }
            }
            // Losing the release must not leave a movement gesture stuck to the pointer.
            if !input.pointer.primary_down() {
                self.engine.cancel_move();
            }
        });
    }

    /// Paint the transparent drawing layer between the background and floating panels.
    pub(super) fn paint(&mut self, ui: &egui::Ui, screen: Rect, color: Color32) {
        let density = ui.ctx().pixels_per_point();
        let size = [
            (screen.width() * density).ceil() as u32,
            (screen.height() * density).ceil() as u32,
        ];
        let key = RasterKey {
            revision: self.engine.revision(),
            size,
            density: density.to_bits(),
            color,
        };
        // Re-render only if the scene revision (including selection), viewport size,
        // display density, or theme color changed; otherwise reuse the previous texture.
        if self.key != Some(key) {
            self.texture = drawcraft_render::render_rectangles(
                self.engine.scene(),
                self.engine.preview(),
                // Tell the renderer which rectangle needs its selection outline.
                self.engine.selected(),
                size[0],
                size[1],
                density,
                color.to_array(),
            )
            .map(|pixmap| {
                // tiny-skia returns premultiplied RGBA; preserve alpha when composing in egui.
                let image = egui::ColorImage::from_rgba_premultiplied(
                    [size[0] as usize, size[1] as usize],
                    pixmap.data(),
                );
                match self.texture.take() {
                    Some(mut texture) => {
                        texture.set(image, egui::TextureOptions::LINEAR);
                        texture
                    }
                    None => ui.ctx().load_texture(
                        "drawcraft.canvas.rectangles",
                        image,
                        egui::TextureOptions::LINEAR,
                    ),
                }
            });
            self.key = Some(key);
        }
        if let Some(texture) = &self.texture {
            ui.painter().image(
                texture.id(),
                screen,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                Color32::WHITE,
            );
        }
    }
}

/// Translate screen points into the current origin-relative canvas coordinates.
fn canvas_point(pos: Pos2, screen: Rect) -> Point {
    let offset = pos - screen.min;
    Point::new(f64::from(offset.x), f64::from(offset.y))
}
