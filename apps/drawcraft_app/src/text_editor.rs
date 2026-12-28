//! Native canvas text input, using the shared engine for committing and editing content.

use drawcraft_engine::Engine;
use drawcraft_scene::{Point, Rect, Shape, transform};
use eframe::egui::{self, Color32, FontId, Pos2, Rect as UiRect, Vec2};

/// Keep an edit separate from the saved scene so Escape restores the original text.
pub(super) struct TextEditor {
    // Uncommitted text stays here until the user finishes editing.
    content: String,
    // Canvas-local origin stays fixed as the text grows.
    origin: Point,
    // Existing geometry is retained so editing does not change ID or angle.
    original: Option<Shape>,
    // Track natural size to preserve prior nonuniform scaling when the text changes.
    original_size: (f64, f64),
    // Last widget bounds tell outside clicks apart from clicks inside the editor.
    rect: Option<UiRect>,
    // Keep the geometry used to draw the visible handles for matching pointer hit tests.
    selection_bounds: Option<Rect>,
}

impl TextEditor {
    /// New text starts at the clicked canvas location and waits for typing.
    pub(super) fn new(origin: Point) -> Self {
        // Fresh text has no saved object; its first commit assigns a scene ID.
        Self {
            content: String::new(),
            origin,
            original: None,
            original_size: (1., 1.),
            rect: None,
            selection_bounds: None,
        }
    }

    /// Edit a saved object at its original position; commit preserves its ID and angle.
    pub(super) fn existing(shape: Shape, content: &str) -> Self {
        // Retain the original content and measured extent for an in-place edit.
        Self {
            content: content.to_owned(),
            origin: Point::new(shape.bounds.x0, shape.bounds.y0),
            original: Some(shape),
            original_size: drawcraft_render::text_size(content),
            rect: None,
            selection_bounds: None,
        }
    }

    /// Temporarily hide the original saved text while its editable version is shown.
    pub(super) fn hidden_id(&self) -> Option<u64> {
        self.original.map(|shape| shape.id)
    }

    /// Escape cancels, Ctrl+Enter or a click outside commits, ordinary Enter inserts a new line.
    pub(super) fn action(&self, ui: &egui::Ui, screen: UiRect) -> EditAction {
        ui.input(|input| {
            if input.key_pressed(egui::Key::Escape) {
                return EditAction::Cancel;
            }
            if input.modifiers.command && input.key_pressed(egui::Key::Enter) {
                return EditAction::Commit;
            }
            // Clicking a visible handle finishes typing and passes the same press to the shared transform engine.
            if input.pointer.button_pressed(egui::PointerButton::Primary)
                && let (Some(bounds), Some(pos)) =
                    (self.selection_bounds, input.pointer.interact_pos())
            {
                let delta = pos - screen.min;
                let point = Point::new(f64::from(delta.x), f64::from(delta.y));
                if transform::hit_resize_handle(bounds, point).is_some()
                    || transform::rotation_handle(bounds).distance(point)
                        <= transform::HANDLE_HIT_RADIUS
                {
                    if self.content.trim().is_empty() {
                        return EditAction::Continue;
                    }
                    // Existing rotated text edits upright; commit before exposing its actual rotated handles.
                    return if self.original.is_some_and(|shape| shape.angle != 0.) {
                        EditAction::Commit
                    } else {
                        EditAction::Transform(point)
                    };
                }
            }
            if input.pointer.any_pressed()
                && let (Some(rect), Some(pos)) = (self.rect, input.pointer.interact_pos())
                && !rect.contains(pos)
            {
                // Clicking blank canvas finishes editing and clears the selection box.
                return EditAction::CommitAndDeselect;
            }
            EditAction::Continue
        })
    }

    /// Present the editor at the canvas origin, not as a separate floating toolbar or dialog.
    pub(super) fn paint(&mut self, ui: &mut egui::Ui, screen: UiRect, color: Color32) {
        let origin = screen.min + egui::vec2(self.origin.x as f32, self.origin.y as f32);
        let font = FontId::proportional(drawcraft_render::TEXT_SIZE);
        // Grow with typed content, using the existing screen area rather than a fixed panel.
        let measured = ui
            .painter()
            .layout_no_wrap(self.content.clone(), font.clone(), color)
            .size();
        // Start with a compact text box and grow it with the content, not a fixed 100-point field.
        let width = (measured.x + 12.)
            .max(24.)
            .min((screen.right() - origin.x).max(30.));
        let height = (measured.y + 8.).max(drawcraft_render::TEXT_SIZE * 1.4);
        let rect = UiRect::from_min_size(Pos2::new(origin.x, origin.y), Vec2::new(width, height));
        // Stable widget ID preserves the cursor and selection across frames.
        let id = ui.scope_id().with("canvas-text-edit");
        // The opening canvas click can clear egui focus at the end of that frame.
        // While editing is active, restore focus before processing the next keyboard event.
        if !ui.memory(|memory| memory.has_focus(id)) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let response = ui.put(
            rect,
            egui::TextEdit::multiline(&mut self.content)
                .id(id)
                .font(font)
                .text_color(color)
                .margin(egui::Margin::ZERO)
                .frame(egui::Frame::NONE)
                .desired_width(width)
                .desired_rows(1)
                .lock_focus(true),
        );
        // Use the same measured text bounds as the committed object so its handles stay put
        // when typing ends. An empty editor uses its minimal input rectangle until text exists.
        let bounds = if self.content.is_empty() {
            let min = response.rect.min - screen.min;
            let max = response.rect.max - screen.min;
            Rect::new(min.x as f64, min.y as f64, max.x as f64, max.y as f64)
        } else {
            self.measured_bounds()
        };
        let outline = transform::selection_bounds(bounds);
        let screen_point = |point: Point| screen.min + egui::vec2(point.x as f32, point.y as f32);
        let outline = UiRect::from_min_max(
            screen_point(Point::new(outline.x0, outline.y0)),
            screen_point(Point::new(outline.x1, outline.y1)),
        );
        let painter = ui.painter();
        let stroke = egui::Stroke::new(1., color);
        painter.rect_stroke(outline, 0., stroke, egui::StrokeKind::Middle);
        // Match the existing outlined squares and separate rotation circle in both themes.
        let surface = if color.r() > 128 { 23 } else { 255 };
        let fill = Color32::from_gray(surface);
        let radius = transform::HANDLE_RADIUS as f32;
        for corner in transform::Corner::ALL {
            let point = screen_point(transform::corner_handle(bounds, corner));
            painter.rect(
                UiRect::from_center_size(point, Vec2::splat(radius * 2.)),
                egui::CornerRadius::same(2),
                fill,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        painter.circle(
            screen_point(transform::rotation_handle(bounds)),
            radius,
            fill,
            stroke,
        );
        self.selection_bounds = Some(bounds);
        // Text can still receive clicks within the native input widget or selection border.
        self.rect = Some(response.rect.union(outline));
    }

    /// Measure text in exactly the same bounds used by the live selection and final scene object.
    fn measured_bounds(&self) -> Rect {
        let (width, height) = drawcraft_render::text_size(&self.content);
        let (sx, sy) = self.original.map_or((1., 1.), |shape| {
            (
                shape.bounds.width() / self.original_size.0,
                shape.bounds.height() / self.original_size.1,
            )
        });
        Rect::new(
            self.origin.x,
            self.origin.y,
            self.origin.x + width * sx,
            self.origin.y + height * sy,
        )
    }

    /// Commit measured text through the engine, retaining existing width/height scale on re-edit.
    pub(super) fn commit(self, engine: &mut Engine) {
        let bounds = self.measured_bounds();
        if let Some(original) = self.original {
            engine.edit_text(original.id, self.content, bounds);
        } else {
            engine.add_text(self.content, bounds);
        }
    }
}

/// The desktop decides when to commit, while the engine owns saved content and selection.
pub(super) enum EditAction {
    Continue,
    Commit,
    // A blank-canvas click commits the text and deselects, unlike keyboard completion.
    CommitAndDeselect,
    // The pointer started on a live handle, so transfer it to the finished object.
    Transform(Point),
    Cancel,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Empty new drafts create nothing; completed text can be edited under the original ID.
    #[test]
    fn commit_and_edit_text() {
        let mut engine = Engine::default();
        TextEditor::new(Point::new(20., 30.)).commit(&mut engine);
        assert!(engine.scene().shapes().is_empty());
        let mut editor = TextEditor::new(Point::new(20., 30.));
        editor.content = "DrawCraft".into();
        editor.commit(&mut engine);
        let shape = engine.scene().shapes()[0];
        assert_eq!(engine.scene().text(shape.id), Some("DrawCraft"));
        assert_eq!(shape.bounds.x0, 20.);
        assert_eq!(shape.bounds.y0, 30.);
        let mut editor = TextEditor::existing(shape, "DrawCraft");
        assert_eq!(editor.hidden_id(), Some(shape.id));
        editor.content = "DrawCraft text
Second line"
            .into();
        editor.commit(&mut engine);
        let edited = engine.scene().shapes()[0];
        assert_eq!(edited.id, shape.id);
        assert_eq!(
            engine.scene().text(edited.id),
            Some(
                "DrawCraft text
Second line"
            )
        );
        assert!(edited.bounds.height() > shape.bounds.height());
    }
}
