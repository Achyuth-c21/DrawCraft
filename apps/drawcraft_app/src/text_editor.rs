//! Native canvas text input, using the shared engine for committing and editing content.

use super::canvas_view::View;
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
    // A manually resized box keeps its chosen width while content determines its height.
    fixed_width: Option<f64>,
    format: drawcraft_scene::ObjectStyle,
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
            fixed_width: None,
            format: drawcraft_scene::ObjectStyle::default(),
            rect: None,
            selection_bounds: None,
        }
    }

    /// Edit a saved object at its original position; commit preserves its ID and angle.
    pub(super) fn existing(shape: Shape, content: &str, wrapped: bool) -> Self {
        // Retain the original content and measured extent for an in-place edit.
        Self {
            content: content.to_owned(),
            origin: Point::new(shape.bounds.x0, shape.bounds.y0),
            original: Some(shape),
            fixed_width: wrapped.then_some(shape.bounds.width()),
            format: drawcraft_scene::ObjectStyle::default(),
            rect: None,
            selection_bounds: None,
        }
    }

    /// Respect the selected object's stored formatting when entering editing.
    pub(super) fn with_format(mut self, format: drawcraft_scene::ObjectStyle) -> Self {
        self.format = format;
        self
    }

    /// Temporarily hide the original saved text while its editable version is shown.
    pub(super) fn hidden_id(&self) -> Option<u64> {
        self.original.map(|shape| shape.id)
    }

    /// Escape cancels, Ctrl+Enter or a click outside commits, ordinary Enter inserts a new line.
    pub(super) fn action(&self, ui: &egui::Ui, view: impl Into<View>) -> EditAction {
        let view = view.into();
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
                let point = view.unproject(pos);
                // Use the same zoom-adjusted grab geometry as the committed selection.
                let metrics = view.selection_metrics();
                if metrics.hit_resize_handle(bounds, point).is_some()
                    || metrics.rotation_handle(bounds).distance(point)
                        <= metrics.world_size(transform::HANDLE_HIT_RADIUS)
                {
                    if self.content.trim().is_empty() {
                        return EditAction::Continue;
                    }
                    // Raw LaTeX editing and rendered math have different extents. Commit first;
                    // the preview's handle position is not a valid handle on the rendered object.
                    // Existing rotated text likewise commits before exposing its rotated handles.
                    return if self.content.contains('$')
                        || self.original.is_some_and(|shape| shape.angle != 0.)
                    {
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
    pub(super) fn paint(&mut self, ui: &mut egui::Ui, view: impl Into<View>, color: Color32) {
        let view = view.into();
        let origin = view.project(self.origin);
        let font = FontId::new(
            view.length(self.format.text.size),
            match self.format.text.family {
                drawcraft_scene::style::TextFamily::Monospace => egui::FontFamily::Monospace,
                _ => egui::FontFamily::Proportional,
            },
        );
        let ink = self.format.ink(color.to_srgba_unmultiplied(), 1.);
        let ink = Color32::from_rgba_unmultiplied(ink[0], ink[1], ink[2], ink[3]);
        // Auto text has unconstrained horizontal input; manually resized boxes wrap at their width.
        // Editing uses literal source so cursor and selection offsets are never replaced by math boxes.
        let measure = if self.content.contains('$') {
            drawcraft_render::measure_source_text
        } else {
            drawcraft_render::measure_styled_text
        };
        let (w, h) = measure(&self.content, self.fixed_width, self.format.text);
        let width = self
            .fixed_width
            .map_or(view.length((w as f32 + 4.).max(24.)), |w| {
                view.length(w as f32)
            });
        let height = view.length((h as f32 + 8.).max(self.format.text.size * 1.4));
        let wrap = self
            .fixed_width
            .map(|w| view.length(w as f32))
            .unwrap_or(f32::INFINITY);
        let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _: f32| {
            let mut job =
                egui::text::LayoutJob::simple(text.as_str().to_owned(), font.clone(), ink, wrap);
            job.halign = match self.format.text.align {
                drawcraft_scene::style::TextAlign::Left => egui::Align::Min,
                drawcraft_scene::style::TextAlign::Center => egui::Align::Center,
                drawcraft_scene::style::TextAlign::Right => egui::Align::Max,
            };
            if let Some(space) = self.format.text.spacing {
                for section in &mut job.sections {
                    section.format.line_height = Some(view.length(self.format.text.size * space));
                }
            }
            ui.fonts_mut(|fonts| fonts.layout_job(job))
        };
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
                .font(font.clone())
                .text_color(ink)
                .margin(egui::Margin::ZERO)
                .frame(egui::Frame::NONE)
                .desired_width(width)
                .desired_rows(1)
                .lock_focus(true)
                .layouter(&mut layouter),
        );
        // Ordinary text shares its measured commit bounds. While editing LaTeX, the literal
        // source can be much wider than its rendered equation: follow the actual input widget
        // so the source stays inside the outline, then measure mathematical layout on commit.
        let bounds = if self.content.is_empty() || self.content.contains('$') {
            Rect::from_points(
                view.unproject(response.rect.min),
                view.unproject(response.rect.max),
            )
        } else {
            self.measured_bounds()
        };
        // Keep the editor outline and handles screen-sized, matching committed text boxes.
        let metrics = view.selection_metrics();
        let outline = metrics.selection_bounds(bounds);
        let screen_point = |point: Point| view.project(point);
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
            let point = screen_point(metrics.corner_handle(bounds, corner));
            painter.rect(
                UiRect::from_center_size(point, Vec2::splat(radius * 2.)),
                egui::CornerRadius::same(2),
                fill,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        painter.circle(
            screen_point(metrics.rotation_handle(bounds)),
            radius,
            fill,
            stroke,
        );
        self.selection_bounds = Some(bounds);
        // Text can still receive clicks within the native input widget or selection border.
        self.rect = Some(response.rect.union(outline));
    }

    /// Measure the committed drawing, including the rendered extent of any complete equation.
    fn measured_bounds(&self) -> Rect {
        let (natural_width, height) = drawcraft_render::measure_styled_text(
            &self.content,
            self.fixed_width,
            self.format.text,
        );
        // Atomic equations may need more room than the requested wrap width.
        let width = self
            .fixed_width
            .map_or(natural_width, |w| w.max(natural_width));
        Rect::from_origin_size(self.origin, (width, height))
    }

    /// Commit measured text through the engine, retaining a manually chosen wrapping width.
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

    /// A real egui clipboard paste event enters a normal canvas text widget.
    #[test]
    fn native_text_paste_event() {
        let ctx = egui::Context::default();
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut editor = TextEditor::new(Point::new(100., 100.));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| editor.paint(ui, screen, Color32::BLACK),
        );
        output.textures_delta.clear();
        let pasted = "Pasted clipboard text that should remain editable.";
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events: vec![egui::Event::Paste(pasted.into())],
                ..Default::default()
            },
            |ui| editor.paint(ui, screen, Color32::BLACK),
        );
        output.textures_delta.clear();
        assert_eq!(editor.content, pasted);
    }

    /// Horizontal resizing reflows the actual Parley paragraph, preserves text, and records one undo.
    #[test]
    fn normal_text_wraps_on_resize_and_reedit() {
        let mut engine = Engine::default();
        let original_text = "This sentence should wrap when the text box gets narrower.";
        let mut editor = TextEditor::new(Point::new(100., 100.));
        editor.content = original_text.into();
        editor.commit(&mut engine);
        let initial = engine.scene().shapes()[0];
        let outline = transform::selection_bounds(initial.bounds);
        let right = Point::new(outline.x1, outline.center().y);
        engine.begin_selection(right);
        engine.update_selection_with_table(
            Point::new(right.x - initial.bounds.width() * 0.65, right.y),
            drawcraft_render::measure_text,
        );
        engine.finish_selection_drag();
        let wrapped = engine.scene().shapes()[0];
        assert!(engine.scene().text_wraps(wrapped.id));
        assert!(wrapped.bounds.width() < initial.bounds.width());
        assert!(wrapped.bounds.height() > initial.bounds.height());
        assert_eq!(engine.scene().text(wrapped.id), Some(original_text));
        // One undo restores the old width policy and height, and redo restores both.
        assert!(engine.undo());
        assert_eq!(engine.scene().shapes(), &[initial]);
        assert!(!engine.scene().text_wraps(initial.id));
        assert!(engine.redo());
        assert_eq!(engine.scene().shapes(), &[wrapped]);
        // More input respects the chosen width and increases the height rather than stretching.
        let mut editor = TextEditor::existing(wrapped, original_text, true);
        editor.content = format!(
            "{original_text}
{original_text}
{original_text}"
        );
        editor.commit(&mut engine);
        let longer = engine.scene().shapes()[0];
        assert_eq!(longer.bounds.width(), wrapped.bounds.width());
        assert!(longer.bounds.height() > wrapped.bounds.height());
        // Widening the paragraph again removes soft line breaks and shrinks its height.
        let outline = transform::selection_bounds(longer.bounds);
        let right = Point::new(outline.x1, outline.center().y);
        engine.begin_selection(right);
        engine.update_selection_with_table(
            Point::new(right.x + initial.bounds.width(), right.y),
            drawcraft_render::measure_text,
        );
        engine.finish_selection_drag();
        let wider = engine.scene().shapes()[0];
        assert!(wider.bounds.width() > longer.bounds.width());
        assert!(wider.bounds.height() < longer.bounds.height());
    }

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
        let mut editor = TextEditor::existing(shape, "DrawCraft", false);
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

    /// Engineering labels keep their original source through reflow, edits, undo, and native files.
    #[test]
    fn latex_text_reflow_edit_and_native_round_trip() {
        let source = r"NAND output: $Y=\overline{A\cdot B}$ when powered by $V_{DD}$.";
        let mut engine = Engine::default();
        let mut editor = TextEditor::new(Point::new(100., 100.));
        editor.content = source.into();
        editor.commit(&mut engine);
        let original = engine.scene().shapes()[0];
        let outline = transform::selection_bounds(original.bounds);
        let right = Point::new(outline.x1, outline.center().y);
        engine.begin_selection(right);
        engine.update_formatted_text_resize(
            Point::new(right.x - original.bounds.width() * 0.6, right.y),
            drawcraft_render::measure_styled_text,
        );
        engine.finish_selection_drag();
        let narrow = engine.scene().shapes()[0];
        assert!(narrow.bounds.width() < original.bounds.width());
        assert!(narrow.bounds.height() > original.bounds.height());
        assert_eq!(engine.scene().text(narrow.id), Some(source));
        let mut editor = TextEditor::existing(narrow, source, true);
        editor.content = source.replace("V_{DD}", "V_{SS}");
        editor.commit(&mut engine);
        assert!(engine.undo());
        assert_eq!(engine.scene().text(narrow.id), Some(source));
        let folder = std::env::temp_dir().join(format!("drawcraft-latex-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let path = folder.join("engineering.drawcraft");
        drawcraft_storage::save(&path, engine.scene()).unwrap();
        let restored = drawcraft_storage::load(&path).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(&restored, engine.scene());
        // Re-entering a half-typed formula must preserve the literal source, not drop it.
        let mut editor = TextEditor::existing(narrow, source, true);
        editor.content = r"Incomplete $\frac{a".into();
        editor.commit(&mut engine);
        assert_eq!(engine.scene().text(narrow.id), Some(r"Incomplete $\frac{a"));
    }

    /// The literal integral source must fit the live editing outline, then commit at the rendered extent.
    #[test]
    fn latex_source_stays_inside_live_editor_outline() {
        let source = r"$\displaystyle\int_{1}^{0} \sin(x)\, dx=-\cos(x)+C$";
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        let mut editor = TextEditor::new(Point::new(100., 100.));
        editor.content = source.into();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| editor.paint(ui, screen, Color32::BLACK),
        );
        output.textures_delta.clear();
        let source_width =
            drawcraft_render::measure_source_text(source, None, editor.format.text).0;
        let bounds = editor.selection_bounds.unwrap();
        assert!(
            bounds.width() >= source_width - 1.,
            "live outline {} is narrower than the source {}",
            bounds.width(),
            source_width
        );
        let mut engine = Engine::default();
        editor.commit(&mut engine);
        let rendered = engine.scene().shapes()[0];
        assert!(rendered.bounds.width() < bounds.width());
        assert_eq!(engine.scene().text(rendered.id), Some(source));
    }
}
