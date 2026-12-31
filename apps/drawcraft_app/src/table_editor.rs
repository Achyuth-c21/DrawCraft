//! Native multiline cell input; the engine owns live content and derived bounds.
use super::canvas_view::View;
use drawcraft_engine::Engine;
use drawcraft_scene::{Point, Shape, table::Table, transform};
use eframe::egui::{self, Color32, Rect, Vec2};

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
        })
    }

    /// Read current geometry each frame, so an auto-grown column and row also grow the editor.
    fn cell_rect(engine: &Engine, id: u64, row: usize, col: usize, view: View) -> Option<Rect> {
        let shape = *engine.scene().shapes().iter().find(|s| s.id == id)?;
        let cell = engine
            .scene()
            .table(id)?
            .cell_bounds(shape.bounds, row, col)?;
        let center = transform::rotate_point(cell.center(), shape.bounds.center(), shape.angle);
        let center = view.project(center);
        Some(
            Rect::from_center_size(
                center,
                Vec2::new(
                    view.length(cell.width() as f32),
                    view.length(cell.height() as f32),
                ),
            )
            .shrink(view.length(Table::PADDING as f32)),
        )
    }

    /// Enter inserts a newline; Ctrl+Enter or an outside click saves, Escape cancels.
    pub(super) fn finish(&mut self, engine: &Engine, ui: &egui::Ui, view: View) -> Option<bool> {
        self.rect = Self::cell_rect(engine, self.id, self.row, self.col, view)?;
        ui.input(|input| {
            if input.key_pressed(egui::Key::Escape) {
                Some(false)
            } else if (input.modifiers.command && input.key_pressed(egui::Key::Enter))
                || (input.pointer.any_pressed()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|p| !self.rect.contains(p)))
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
        // Reflow only on actual edits, not idle frames or cursor movement.
        if response.changed()
            && engine.edit_table_cell(
                self.id,
                self.row,
                self.col,
                self.text.clone(),
                drawcraft_render::measure_text,
            )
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
