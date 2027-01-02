//! Native multiline cell input; the engine owns live content and derived bounds.
use super::canvas_view::View;
use drawcraft_engine::Engine;
use drawcraft_scene::{Point, Shape, table::Table, transform};
#[cfg(test)]
use eframe::egui::Vec2;
use eframe::egui::{self, Color32, Rect};

/// Editing updates the shared grid immediately; retain the original string for Escape.
pub(super) struct TableEditor {
    pub(super) id: u64,
    pub(super) row: usize,
    pub(super) col: usize,
    text: String,
    // Escape restores both the original content and manual sizing choices.
    original: (Shape, Table),
    rect: Rect,
    // A reopened or ID-reused cell must start with its own local undo state.
    first_paint: bool,
    // Native font fallback discovery is needed only on open or text change.
    fallback_pending: bool,
}

impl TableEditor {
    pub(super) fn new(engine: &Engine, shape: Shape, point: Point, view: View) -> Option<Self> {
        let table = engine.scene().table(shape.id)?;
        let (row, col) = table.cell_at(shape, point)?;
        let text = table.cell(row, col)?.to_owned();
        let rect = Self::cell_rect(engine, shape.id, row, col, view)?;
        Some(Self {
            id: shape.id,
            row,
            col,
            original: (shape, table.clone()),
            text,
            rect,
            first_paint: true,
            fallback_pending: true,
        })
    }

    /// Read current geometry each frame, so an auto-grown column and row also grow the editor.
    fn cell_rect(engine: &Engine, id: u64, row: usize, col: usize, view: View) -> Option<Rect> {
        let shape = *engine.scene().shapes().iter().find(|s| s.id == id)?;
        let cell = engine
            .scene()
            .table(id)?
            .cell_bounds(shape.bounds, row, col)?;
        // The native source editor remains upright. Its screen extent must
        // follow all four rotated inner cell corners, not only the center.
        // Inset in table-local coordinates before rotation, as the renderer does.
        let inner = cell.inset(-Table::PADDING);
        if inner.width() <= 0. || inner.height() <= 0. {
            return None;
        }
        let corners = [
            Point::new(inner.x0, inner.y0),
            Point::new(inner.x1, inner.y0),
            Point::new(inner.x1, inner.y1),
            Point::new(inner.x0, inner.y1),
        ]
        .map(|p| {
            view.project(transform::rotate_point(
                p,
                shape.bounds.center(),
                shape.angle,
            ))
        });
        Some(Rect::from_points(&corners))
    }

    /// Enter inserts a newline; Ctrl+Enter or an outside click saves, Escape cancels.
    pub(super) fn finish(&mut self, engine: &Engine, ui: &egui::Ui, view: View) -> Option<bool> {
        self.rect = Self::cell_rect(engine, self.id, self.row, self.col, view)?;
        let shape = *engine.scene().shapes().iter().find(|s| s.id == self.id)?;
        let cell = engine
            .scene()
            .table(self.id)?
            .cell_bounds(shape.bounds, self.row, self.col)?;
        // The upright source editor omits the cell padding and uses the
        // rotated inner extent. Also test the actual cell, so clicking its
        // padding cannot unexpectedly close the edit.
        let inside = |p| {
            self.rect.contains(p)
                || cell.contains(transform::rotate_point(
                    view.unproject(p),
                    shape.bounds.center(),
                    -shape.angle,
                ))
        };
        ui.input(|input| {
            if input.key_pressed(egui::Key::Escape) {
                Some(false)
            } else if (input.modifiers.command && input.key_pressed(egui::Key::Enter))
                || (input.pointer.any_pressed()
                    && input.pointer.interact_pos().is_some_and(|p| !inside(p)))
            {
                Some(true)
            } else {
                None
            }
        })
    }

    /// Native multiline input supports selection and text undo; the same engine updates track geometry.
    pub(super) fn paint(
        &mut self,
        engine: &mut Engine,
        ui: &mut egui::Ui,
        color: Color32,
        view: View,
    ) {
        let id = ui
            .scope_id()
            .with(("table-cell", self.id, self.row, self.col));
        // Scene IDs can be reused after undo/open. Do not inherit a prior edit's
        // native widget undo history, while preserving it throughout this session.
        if self.first_paint {
            egui::widgets::text_edit::TextEditState::default().store(ui.ctx(), id);
            self.first_paint = false;
        }
        // A disabled editor is visible behind a modal but cannot reclaim focus.
        if ui.is_enabled() && !ui.memory(|memory| memory.has_focus(id)) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let rect = self.rect;
        if self.fallback_pending {
            super::text_editor::ensure_native_fallbacks(
                ui,
                &egui::FontId::proportional(view.length(drawcraft_render::TEXT_SIZE)),
                &self.text,
                Default::default(),
            );
            self.fallback_pending = false;
        }
        let wraps = engine
            .scene()
            .table(self.id)
            .is_some_and(|t| t.column_wraps(self.col));
        // egui defaults multiline widgets to wrapping at the widget width. Override that for auto columns.
        // Explicit newlines remain valid in both modes; soft wrapping is permitted only in constrained columns.
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, width: f32| {
            cell_galley_scaled(
                ui,
                text.as_str(),
                width,
                wraps,
                color,
                view.length(drawcraft_render::TEXT_SIZE),
            )
        };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        child.set_clip_rect(rect.intersect(ui.clip_rect()));
        let response = child.put(
            rect,
            egui::TextEdit::multiline(&mut self.text)
                .id(id)
                .font(egui::FontId::proportional(
                    view.length(drawcraft_render::TEXT_SIZE),
                ))
                .text_color(color)
                .margin(egui::Margin::ZERO)
                .frame(egui::Frame::NONE)
                .desired_rows(1)
                .desired_width(rect.width().max(1.))
                .lock_focus(true)
                .layouter(&mut layouter),
        );
        if response.changed() {
            self.fallback_pending = true;
            ui.ctx().request_repaint();
        }
        // Reflow only on actual edits, not idle frames or cursor movement.
        if response.changed()
            && engine
                .execute_command(
                    drawcraft_engine::DocumentCommand::Cell {
                        id: self.id,
                        row: self.row,
                        column: self.col,
                        text: self.text.clone(),
                    },
                    drawcraft_render::measure_text,
                    drawcraft_render::measure_styled_text,
                )
                .is_ok()
        {
            ui.ctx().request_repaint();
        }
    }

    /// Save is already reflected in the scene; cancel reflows back from the old text.
    pub(super) fn close(self, engine: &mut Engine, save: bool) {
        if save {
            engine.finish_table_edit();
        } else {
            engine.restore_table_edit(self.original.0, self.original.1);
        }
    }
}

/// Native editing uses the same automatic-vs-constrained policy as saved glyph rendering.
#[cfg(test)]
fn cell_galley(
    ui: &egui::Ui,
    text: &str,
    width: f32,
    wraps: bool,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    cell_galley_scaled(ui, text, width, wraps, color, drawcraft_render::TEXT_SIZE)
}

/// Fit the native cell widget to the same zoom as saved canvas text.
fn cell_galley_scaled(
    ui: &egui::Ui,
    text: &str,
    width: f32,
    wraps: bool,
    color: Color32,
    font_size: f32,
) -> std::sync::Arc<egui::Galley> {
    let width = if wraps { width.max(1.) } else { f32::INFINITY };
    let job = egui::text::LayoutJob::simple(
        text.to_owned(),
        egui::FontId::proportional(font_size),
        color,
        width,
    );
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Reopening the same scene/cell ID must clear native widget history;
    /// Ctrl+Z cannot restore text from the previously opened drawing.
    #[test]
    fn reopened_cell_does_not_inherit_native_undo_history() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800., 600.));
        let view = super::super::canvas_view::Camera::default().view(screen);
        let mut engine = Engine::default();
        let shape = engine
            .add_table(1, 1, drawcraft_scene::Rect::new(100., 100., 260., 160.))
            .unwrap();
        let mut editor = TableEditor::new(&engine, shape, shape.bounds.center(), view).unwrap();
        engine.begin_table_edit();
        let frame = |editor: &mut TableEditor, engine: &mut Engine, time, events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| editor.paint(engine, ui, Color32::BLACK, view),
            );
            out.textures_delta.clear();
        };
        frame(&mut editor, &mut engine, 0., vec![]);
        frame(
            &mut editor,
            &mut engine,
            0.1,
            vec![egui::Event::Text("Old drawing".into())],
        );
        frame(&mut editor, &mut engine, 1., vec![]);
        assert_eq!(
            engine.scene().table(shape.id).unwrap().cell(0, 0),
            Some("Old drawing")
        );
        editor.close(&mut engine, true);
        let mut next = drawcraft_scene::Scene::default();
        let same = next
            .add_table(Table::new(1, 1).unwrap(), shape.bounds)
            .unwrap();
        assert_eq!(same.id, shape.id);
        assert!(next.set_cell(same.id, 0, 0, "New drawing".into()));
        engine.open_scene(next).unwrap();
        let mut editor = TableEditor::new(&engine, same, same.bounds.center(), view).unwrap();
        engine.begin_table_edit();
        frame(&mut editor, &mut engine, 2., vec![]);
        let undo = egui::Event::Key {
            key: egui::Key::Z,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                command: true,
                ctrl: true,
                ..Default::default()
            },
        };
        frame(&mut editor, &mut engine, 2.1, vec![undo]);
        assert_eq!(
            engine.scene().table(same.id).unwrap().cell(0, 0),
            Some("New drawing")
        );
        assert_eq!(editor.text, "New drawing");
    }

    #[test]
    fn auto_column_does_not_soft_wrap_native_editor() {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let text = "A very long line of text that should grow its column";
            assert_eq!(
                cell_galley(ui, text, 60., false, Color32::BLACK).rows.len(),
                1
            );
            assert!(cell_galley(ui, text, 60., true, Color32::BLACK).rows.len() > 1);
            assert_eq!(
                cell_galley(ui, "First\nSecond", 60., false, Color32::BLACK)
                    .rows
                    .len(),
                2
            );
        });
        output.textures_delta.clear();
    }
}

#[cfg(test)]
mod stability_rotated_cell_hit_tests {
    use super::super::canvas_view::Camera;
    use super::*;

    /// Cell source input shares the same on-demand system fallback as standalone text.
    #[test]
    fn table_editor_recovers_available_telugu_glyph() {
        if drawcraft_render::resolve_native_fallback_faces("త", Default::default()).is_empty() {
            eprintln!("Telugu fallback unavailable on this test host");
            return;
        }
        let ctx = egui::Context::default();
        crate::configure_fonts(&ctx);
        let mut scene = drawcraft_scene::Scene::default();
        let shape = scene
            .add_table(
                Table::new(1, 1).unwrap(),
                drawcraft_scene::Rect::new(100., 100., 330., 150.),
            )
            .unwrap();
        scene.set_cell(shape.id, 0, 0, "తెలుగు".into());
        let mut engine = Engine::default();
        engine.open_scene(scene.clone()).unwrap();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800., 600.));
        let view = Camera::default().view(screen);
        let mut editor = TableEditor::new(&engine, shape, shape.bounds.center(), view).unwrap();
        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| editor.paint(&mut engine, ui, Color32::BLACK, view),
            );
            out.textures_delta.clear();
        }
        let mut available = false;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                available =
                    ui.fonts_mut(|fonts| fonts.has_glyph(&egui::FontId::proportional(20.), 'త'))
            },
        );
        out.textures_delta.clear();
        assert!(available);
        assert_eq!(engine.scene(), &scene);
    }

    /// At a quarter-turn the visible cell is narrow and tall. The upright
    /// native input must not retain the old horizontal hit rectangle.
    #[test]
    fn quarter_turn_cell_editor_uses_visible_extent() {
        let mut engine = Engine::default();
        let table = engine
            .add_table(1, 1, drawcraft_scene::Rect::new(100., 100., 330., 140.))
            .unwrap();
        let mut scene = engine.scene().clone();
        scene.set_shape_angle(table.id, std::f64::consts::FRAC_PI_2);
        engine.open_scene(scene).unwrap();
        let shape = engine.scene().shapes()[0];
        let view =
            Camera::default().view(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800., 600.)));
        let center = shape.bounds.center();
        let mut editor = TableEditor::new(&engine, shape, center, view).unwrap();
        assert!(
            editor.rect.height() > editor.rect.width(),
            "90-degree cell editor must be tall"
        );
        let inside = view.project(Point::new(center.x, center.y + 60.));
        let outside = view.project(Point::new(center.x + 60., center.y));
        assert!(editor.rect.contains(inside));
        assert!(!editor.rect.contains(outside));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(view.screen),
                focused: true,
                events: vec![
                    egui::Event::PointerMoved(outside),
                    egui::Event::PointerButton {
                        pos: outside,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| assert_eq!(editor.finish(&engine, ui, view), Some(true)),
        );
        out.textures_delta.clear();
    }

    /// A click in the actual rotated cell padding must not close the edit,
    /// even though it lies outside the inset native input rectangle.
    #[test]
    fn rotated_cell_interior_click_does_not_close() {
        let mut engine = Engine::default();
        let table = engine
            .add_table(1, 1, drawcraft_scene::Rect::new(100., 100., 330., 140.))
            .unwrap();
        let mut scene = engine.scene().clone();
        scene.set_shape_angle(table.id, std::f64::consts::FRAC_PI_2);
        engine.open_scene(scene).unwrap();
        let shape = engine.scene().shapes()[0];
        let screen = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(800., 600.));
        let view = Camera::default().view(screen);
        let center = shape.bounds.center();
        let mut editor = TableEditor::new(&engine, shape, center, view).unwrap();
        let actual = transform::rotate_point(
            Point::new(shape.bounds.x1 - 1., center.y),
            center,
            shape.angle,
        );
        let pos = view.project(actual);
        assert!(!editor.rect.contains(pos));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                focused: true,
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| {
                assert_eq!(editor.finish(&engine, ui, view), None);
            },
        );
        out.textures_delta.clear();
    }
}
