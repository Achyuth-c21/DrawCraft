//! Desktop adapter for shape gestures and CPU-rendered scene presentation.
//! Renamed from rectangle_canvas because all three shapes share this adapter.

use drawcraft_engine::Engine;
use drawcraft_scene::{Point, ShapeKind};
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
pub(super) struct ShapeCanvas {
    engine: Engine,
    texture: Option<egui::TextureHandle>,
    key: Option<RasterKey>,
}

impl ShapeCanvas {
    /// Forward canvas-origin gestures; return true only after committing a shape.
    pub(super) fn interact(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        // None means the selected tool is not a drawing shape.
        kind: Option<ShapeKind>,
    ) -> bool {
        // Replace the rectangle-only enable flag with the chosen shape; non-shape tools cancel drafts.
        let Some(kind) = kind else {
            self.engine.cancel_shape();
            return false;
        };
        if !ui.input(|i| i.focused) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.engine.cancel_shape();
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
                        // Forward the chosen shape kind with the same starting canvas point.
                        self.engine.begin_shape(kind, canvas_point(*pos, screen));
                    }
                    // The same draft update handles all three shapes, retaining original drag behavior.
                    egui::Event::PointerMoved(pos) => {
                        self.engine.update_shape(canvas_point(*pos, screen))
                    }
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        self.engine.update_shape(canvas_point(*pos, screen));
                        // A valid shape finishes the one-shot shape tool.
                        if self.engine.finish_shape().is_some() {
                            return true;
                        }
                    }
                    _ => {}
                }
            }
            // Avoid a stale draft when the window misses the release outside its surface.
            if !input.pointer.primary_down() {
                self.engine.cancel_shape();
            }
            false
        })
    }

    /// Route Select-tool clicks, movement and resizing without changing toolbar hit areas.
    pub(super) fn interact_selection(
        &mut self,
        ui: &egui::Ui,
        screen: Rect,
        occupied: &[Rect],
        enabled: bool,
    ) {
        if !enabled || !ui.input(|i| i.focused) {
            // Cancel either a move or resize, not just movement.
            self.engine.cancel_selection_drag();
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
                    // Use the shared selection dispatcher instead of movement alone.
                    egui::Event::PointerMoved(pos) => self
                        .engine
                        .update_selection_drag(canvas_point(*pos, screen)),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => {
                        self.engine
                            .update_selection_drag(canvas_point(*pos, screen));
                        // Finish the active gesture, whether it moves or resizes the shape.
                        self.engine.finish_selection_drag();
                    }
                    _ => {}
                }
            }
            // A double-click on a path midpoint inserts a vertex only after the release.
            // Respect the same panel exclusions as ordinary drawing/selection.
            if input
                .pointer
                .button_double_clicked(egui::PointerButton::Primary)
                && let Some(pos) = input.pointer.interact_pos()
                && screen.contains(pos)
                && !occupied.iter().any(|r| r.contains(pos))
            {
                self.engine.insert_path_vertex_at(canvas_point(pos, screen));
            }
            // Losing the release must not leave a movement gesture stuck to the pointer.
            if !input.pointer.primary_down() {
                // Cancel either a move or resize, not just movement.
                self.engine.cancel_selection_drag();
            }
        });
        // Use the rotated handle geometry to choose a cursor, while leaving panel cursors alone.
        if let Some(pos) = ui.input(|i| i.pointer.hover_pos())
            && screen.contains(pos)
            && !occupied.iter().any(|r| r.contains(pos))
        {
            let point = canvas_point(pos, screen);
            // Path vertices and midpoint insertion handles do not use rectangular resize axes.
            if self.engine.endpoint_handle_at(point) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
            } else if self.engine.rotation_handle_at(point) {
                // The formerly inactive top dot now shows a grab cursor while rotating.
                ui.ctx()
                    .set_cursor_icon(if ui.input(|i| i.pointer.primary_down()) {
                        egui::CursorIcon::Grabbing
                    } else {
                        egui::CursorIcon::Grab
                    });
            } else if let Some(target) = self.engine.resize_target_at(point) {
                // Adjust the previous fixed resize arrows according to the selected object's angle.
                ui.ctx()
                    .set_cursor_icon(resize_cursor(target, self.engine.selected_angle()));
            }
        }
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
            // Render all three shape kinds through the existing cached drawing layer.
            self.texture = drawcraft_render::render_shapes(
                self.engine.scene(),
                // Draft includes the shape kind and angle, preserving the arrow drag direction.
                self.engine.preview(),
                // Tell the renderer which shape needs its selection outline.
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
                        // The same texture now contains every shape, not only rectangles.
                        "drawcraft.canvas.shapes",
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

/// Quantize the rotated resize axis to the nearest native double-arrow cursor.
fn resize_cursor(target: drawcraft_scene::transform::ResizeTarget, angle: f64) -> egui::CursorIcon {
    use drawcraft_scene::transform::{Corner, Edge, ResizeTarget};
    let axis = match target {
        ResizeTarget::Corner(Corner::TopLeft | Corner::BottomRight) => std::f64::consts::FRAC_PI_4,
        ResizeTarget::Corner(Corner::TopRight | Corner::BottomLeft) => -std::f64::consts::FRAC_PI_4,
        ResizeTarget::Edge(Edge::Left | Edge::Right) => 0.,
        ResizeTarget::Edge(Edge::Top | Edge::Bottom) => std::f64::consts::FRAC_PI_2,
    };
    match (((axis + angle) / std::f64::consts::FRAC_PI_4).round() as i32).rem_euclid(4) {
        0 => egui::CursorIcon::ResizeHorizontal,
        1 => egui::CursorIcon::ResizeNwSe,
        2 => egui::CursorIcon::ResizeVertical,
        _ => egui::CursorIcon::ResizeNeSw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drawcraft_scene::transform::{Edge, ResizeTarget};
    /// A horizontal local resize becomes vertical when the rectangle turns 90 degrees.
    #[test]
    fn resize_cursor_rotates_with_object() {
        assert_eq!(
            resize_cursor(ResizeTarget::Edge(Edge::Right), 0.),
            egui::CursorIcon::ResizeHorizontal
        );
        assert_eq!(
            resize_cursor(ResizeTarget::Edge(Edge::Right), std::f64::consts::FRAC_PI_2),
            egui::CursorIcon::ResizeVertical
        );
    }
}
