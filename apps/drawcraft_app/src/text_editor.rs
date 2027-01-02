//! Native canvas text input, using the shared engine for committing and editing content.

use super::{canvas_view::View, latex_autocomplete::Autocomplete};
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
    // Check the native fallback chain only on open or genuine source changes.
    fallback_pending: bool,
    // Suggestions live only while this source editor is active.
    autocomplete: Autocomplete,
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
            fallback_pending: true,
            autocomplete: Autocomplete::default(),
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
            fallback_pending: true,
            autocomplete: Autocomplete::default(),
        }
    }

    /// Respect the selected object's stored formatting when entering editing.
    pub(super) fn with_format(mut self, format: drawcraft_scene::ObjectStyle) -> Self {
        self.format = format;
        self
    }

    /// Check the draft without committing it merely to open a file confirmation.
    pub(super) fn has_changes(&self, scene: &drawcraft_scene::Scene) -> bool {
        match self.original {
            Some(shape) => scene.text(shape.id) != Some(self.content.as_str()),
            None => !self.content.trim().is_empty(),
        }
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
                // Escape dismisses the suggestion menu first, not the entire math edit.
                return if self.autocomplete.open {
                    EditAction::Continue
                } else {
                    EditAction::Cancel
                };
            }
            if input.pointer.any_pressed()
                && let Some(pos) = input.pointer.interact_pos()
                && self.autocomplete.contains(pos)
            {
                // A click on a completion must reach the popup instead of committing/deselecting.
                return EditAction::Continue;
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
                    return if drawcraft_render::contains_rendered_equations(
                        &self.content,
                        self.fixed_width,
                        self.format.text,
                    ) || self.original.is_some_and(|shape| shape.angle != 0.)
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
        // Keep the native source editor upright, but start it where the saved
        // rotated text actually begins. The unrotated origin remains the
        // document measurement anchor used by commit and the engine reflow.
        let display_origin = self.original.map_or(self.origin, |shape| {
            transform::rotate_point(self.origin, shape.bounds.center(), shape.angle)
        });
        let origin = view.project(display_origin);
        // Source editing uses the same primary face as saved text; retain
        // ordinary egui defaults in isolated contexts without configured fonts.
        let (family, fallback) = match self.format.text.family {
            drawcraft_scene::style::TextFamily::Serif => (
                egui::FontFamily::Name("DrawCraft Serif".into()),
                egui::FontFamily::Proportional,
            ),
            drawcraft_scene::style::TextFamily::Monospace => (
                egui::FontFamily::Name("DrawCraft Monospace".into()),
                egui::FontFamily::Monospace,
            ),
            // The canvas editor uses the same script face as saved and exported text.
            drawcraft_scene::style::TextFamily::RougeScript => (
                egui::FontFamily::Name("DrawCraft Rouge Script".into()),
                egui::FontFamily::Proportional,
            ),
            // Use the same bundled display face as the saved, editable drawing.
            drawcraft_scene::style::TextFamily::Agbalumo => (
                egui::FontFamily::Name("DrawCraft Agbalumo".into()),
                egui::FontFamily::Proportional,
            ),
            drawcraft_scene::style::TextFamily::Chewy => (
                egui::FontFamily::Name("DrawCraft Chewy".into()),
                egui::FontFamily::Proportional,
            ),
            drawcraft_scene::style::TextFamily::Montez => (
                egui::FontFamily::Name("DrawCraft Montez".into()),
                egui::FontFamily::Proportional,
            ),
            drawcraft_scene::style::TextFamily::PlaywriteEs => (
                egui::FontFamily::Name("DrawCraft Playwrite ES".into()),
                egui::FontFamily::Proportional,
            ),
            drawcraft_scene::style::TextFamily::Inter => (
                egui::FontFamily::Proportional,
                egui::FontFamily::Proportional,
            ),
        };
        let family = if ui.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
            family
        } else {
            fallback
        };
        let font = FontId::new(view.length(self.format.text.size), family);
        if self.fallback_pending {
            ensure_native_fallbacks(ui, &font, &self.content, self.format.text);
            self.fallback_pending = false;
        }
        let ink = self.format.ink(color.to_srgba_unmultiplied(), 1.);
        let ink = Color32::from_rgba_unmultiplied(ink[0], ink[1], ink[2], ink[3]);
        // Auto text has unconstrained horizontal input; manually resized boxes wrap at their width.
        // Editing uses literal source so cursor and selection offsets are never replaced by math boxes.
        let measure = if drawcraft_render::contains_rendered_equations(
            &self.content,
            self.fixed_width,
            self.format.text,
        ) {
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
        // The widget ID is reused across sessions, but its undo history belongs to
        // the active draft only. Reset once on first paint, not on every frame.
        if self.rect.is_none() {
            egui::widgets::text_edit::TextEditState::default().store(ui.ctx(), id);
        }
        // The opening canvas click can clear egui focus at the end of that frame.
        // While editing is active, restore focus before processing the next keyboard event.
        // A disabled editor is visible behind a modal but cannot reclaim focus.
        if ui.is_enabled() && !ui.memory(|memory| memory.has_focus(id)) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        // Wrap the same native multiline input with completion; normal prose still uses
        // the existing widget, layout and commit path whenever no math command matches.
        let output = ui
            .scope_builder(
                egui::UiBuilder::new()
                    .max_rect(rect)
                    .layout(egui::Layout::centered_and_justified(
                        egui::Direction::TopDown,
                    )),
                |ui| {
                    self.autocomplete.show(
                        ui,
                        id,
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
                        color,
                    )
                },
            )
            .inner;
        let response = output.response.response;
        if response.changed() {
            self.fallback_pending = true;
            ui.ctx().request_repaint();
        }
        // Ordinary text shares its measured commit bounds. While editing LaTeX, the literal
        // source can be much wider than its rendered equation: follow the actual input widget
        // so the source stays inside the outline, then measure mathematical layout on commit.
        let bounds = if self.content.is_empty() {
            // The input widget has extra native padding; use a measured empty line
            // instead for the visible outline so the first character cannot shrink it.
            let (_, line_height) =
                drawcraft_render::measure_styled_text(" ", self.fixed_width, self.format.text);
            Rect::from_origin_size(
                display_origin,
                (
                    view.unproject(response.rect.max).x - view.unproject(response.rect.min).x,
                    line_height,
                ),
            )
        } else if drawcraft_render::contains_rendered_equations(
            &self.content,
            self.fixed_width,
            self.format.text,
        ) {
            Rect::from_points(
                view.unproject(response.rect.min),
                view.unproject(response.rect.max),
            )
        } else {
            self.measured_bounds() + (display_origin - self.origin)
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
            let _ = engine.execute_command(
                drawcraft_engine::DocumentCommand::EditText {
                    id: original.id,
                    text: self.content,
                    bounds,
                },
                &drawcraft_render::RenderTextMeasurer,
            );
        } else {
            let _ = engine.execute_command(
                drawcraft_engine::DocumentCommand::Text {
                    text: self.content,
                    bounds,
                },
                &drawcraft_render::RenderTextMeasurer,
            );
        }
    }
}

/// Borrow only needed system fallback faces from the saved-text renderer.
/// Native egui still owns caret/editing and complex-script shaping remains
/// a separate limitation; this fixes unavailable glyphs without bundling fonts.
pub(super) fn ensure_native_fallbacks(
    ui: &egui::Ui,
    font: &FontId,
    text: &str,
    format: drawcraft_scene::style::TextFormat,
) {
    let missing: String = ui.fonts_mut(|fonts| {
        text.chars()
            .filter(|c| !c.is_control() && !c.is_whitespace() && !fonts.has_glyph(font, *c))
            .collect()
    });
    if missing.is_empty() {
        return;
    }
    let families = ui.fonts(|fonts| {
        [
            egui::FontFamily::Proportional,
            egui::FontFamily::Monospace,
            egui::FontFamily::Name("DrawCraft Serif".into()),
            egui::FontFamily::Name("DrawCraft Monospace".into()),
            egui::FontFamily::Name("DrawCraft Rouge Script".into()),
            egui::FontFamily::Name("DrawCraft Agbalumo".into()),
            egui::FontFamily::Name("DrawCraft Chewy".into()),
            egui::FontFamily::Name("DrawCraft Montez".into()),
            egui::FontFamily::Name("DrawCraft Playwrite ES".into()),
        ]
        .into_iter()
        .filter(|family| fonts.definitions().families.contains_key(family))
        .map(|family| egui::InsertFontFamily {
            family,
            priority: egui::FontPriority::Lowest,
        })
        .collect::<Vec<_>>()
    });
    for face in drawcraft_render::resolve_native_fallback_faces(&missing, format) {
        let name = format!("DrawCraft fallback {}:{}", face.data.id(), face.index);
        // Context::add_font deduplicates the stable face ID and applies it on
        // a safe pass; existing named fonts and their priorities are retained.
        if !ui.fonts(|fonts| fonts.definitions().font_data.contains_key(&name)) {
            ui.ctx().add_font(egui::FontInsert {
                name,
                data: egui::FontData::from_blob(std::sync::Arc::new(face.data), face.index),
                families: families.clone(),
            });
            ui.ctx().request_repaint();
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

    /// Keep upright source editing anchored to the saved text's visible
    /// rotated origin; the committed text retains its original orientation.
    #[test]
    fn rotated_editor_starts_at_visible_origin_and_commits_in_place() {
        let ctx = egui::Context::default();
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        let content = "Editable text";
        let format = drawcraft_scene::ObjectStyle::default();
        let (w, h) = drawcraft_render::measure_styled_text(content, None, format.text);
        let shape = scene
            .add_text(
                content.into(),
                Rect::from_origin_size(Point::new(200., 200.), (w, h)),
            )
            .unwrap();
        scene.set_shape_angle(shape.id, std::f64::consts::FRAC_PI_2);
        let original = scene.shapes()[0];
        let anchor = transform::rotate_point(
            original.bounds.origin(),
            original.bounds.center(),
            original.angle,
        );
        let mut engine = Engine::default();
        engine.open_scene(scene).unwrap();
        let mut editor = TextEditor::existing(original, content, false).with_format(format);
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| editor.paint(ui, screen, Color32::BLACK),
        );
        output.textures_delta.clear();
        assert!(
            editor.selection_bounds.unwrap().origin().distance(anchor) < 1e-6,
            "editor should start at actual ink origin"
        );
        editor.content.push_str(" edited with a longer sentence");
        editor.commit(&mut engine);
        let edited = engine.scene().shapes()[0];
        assert_eq!(edited.angle, original.angle);
        let edited_anchor =
            transform::rotate_point(edited.bounds.origin(), edited.bounds.center(), edited.angle);
        assert!(edited_anchor.distance(anchor) < 1e-6);
        assert!(engine.undo());
        assert_eq!(engine.scene().shapes()[0], original);
    }

    /// Literal dollars are ordinary editable text, not a rendered equation
    /// whose source and committed bounds differ.
    #[test]
    fn literal_dollar_editor_uses_plain_text_bounds() {
        let ctx = egui::Context::default();
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        for text in ["Price $5", r"Escaped \$x\$", "$unmatched"] {
            let mut editor = TextEditor::new(Point::new(100., 100.));
            editor.content = text.into();
            let expected = editor.measured_bounds();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| editor.paint(ui, screen, Color32::BLACK),
            );
            out.textures_delta.clear();
            assert_eq!(editor.selection_bounds, Some(expected), "{text:?}");
        }
    }

    /// The native canvas editor can borrow installed fallback glyphs from
    /// the same font resolver that already paints saved Telugu text.
    #[test]
    fn native_editor_recovers_available_telugu_glyph() {
        // This regression exercises available system faces, not a requirement
        // that every Linux installation ship a specific optional script font.
        if drawcraft_render::resolve_native_fallback_faces("త", Default::default()).is_empty() {
            eprintln!("Telugu fallback unavailable on this test host");
            return;
        }
        let ctx = egui::Context::default();
        crate::configure_fonts(&ctx);
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut editor = TextEditor::new(Point::new(100., 100.));
        editor.content = "తెలుగు".into();
        for _ in 0..3 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| editor.paint(ui, screen, Color32::BLACK),
            );
            out.textures_delta.clear();
        }
        let mut has = false;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                has = ui.fonts_mut(|fonts| fonts.has_glyph(&FontId::proportional(20.), 'త'));
            },
        );
        out.textures_delta.clear();
        assert!(
            has,
            "installed Telugu glyph should be available to source editor"
        );
        // Newly typed/pasted content must discover missing faces too, rather
        // than requiring them to be present when opening an existing box.
        let fresh = egui::Context::default();
        crate::configure_fonts(&fresh);
        let mut new_editor = TextEditor::new(Point::new(100., 100.));
        for events in [
            vec![],
            vec![],
            vec![egui::Event::Text("తెలుగు".into())],
            vec![],
            vec![],
        ] {
            let mut out = fresh.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| new_editor.paint(ui, screen, Color32::BLACK),
            );
            out.textures_delta.clear();
        }
        assert!(new_editor.content.contains('త'));
        let mut available = false;
        let mut out = fresh.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| available = ui.fonts_mut(|fonts| fonts.has_glyph(&FontId::proportional(20.), 'త')),
        );
        out.textures_delta.clear();
        assert!(available);
    }

    /// Auto-width native text stays one line at the viewport edge, and its
    /// actual glyph layout follows canvas zoom rather than a fixed font size.
    #[test]
    fn auto_text_editor_keeps_width_policy_and_zoom_at_screen_edge() {
        let source = "This is sample text";
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        for zoom in [1., 0.35] {
            let ctx = egui::Context::default();
            crate::configure_fonts(&ctx);
            let view = crate::canvas_view::Camera {
                origin: Point::ZERO,
                zoom,
            }
            .view(screen);
            let mut editor = TextEditor::new(view.unproject(Pos2::new(760., 100.)));
            editor.content = source.into();
            let bounds = editor.measured_bounds();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    ..Default::default()
                },
                |ui| editor.paint(ui, view, Color32::BLACK),
            );
            out.textures_delta.clear();
            let galley = out
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.job.text == source => Some(&text.galley),
                    _ => None,
                })
                .expect("actual native editor text");
            assert_eq!(
                galley.rows.len(),
                1,
                "right edge must not force a soft wrap"
            );
            assert!((galley.job.sections[0].format.font_id.size - 20. * zoom).abs() < 0.001);
            assert_eq!(editor.selection_bounds, Some(bounds));
            let live = editor.rect.expect("native editor hit region");
            let screen_width = bounds.width() as f32 * zoom;
            let screen_height = bounds.height() as f32 * zoom;
            println!(
                "zoom {zoom}, native input {:?}, committed size {screen_width}×{screen_height}",
                live.size()
            );
            // Allow only the existing fixed-size outline/interaction padding,
            // not a font or input rectangle that ignores the camera zoom.
            assert!(
                live.width() <= screen_width + 20.,
                "native editor ignored width/zoom: {live:?}"
            );
            assert!(
                live.height() <= screen_height + 20.,
                "native editor ignored height/zoom: {live:?}"
            );
        }
    }

    /// A Serif edit must not silently use the proportional Inter family.
    #[test]
    fn serif_editor_uses_named_serif_family() {
        let ctx = egui::Context::default();
        crate::configure_fonts(&ctx);
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut editor = TextEditor::new(Point::new(100., 100.));
        editor.content = "Serif text".into();
        editor.format.text.family = drawcraft_scene::style::TextFamily::Serif;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                // Verify the primary desktop face uses the exact shared font
                // bytes and collection index, not merely a renamed sans family.
                let expected =
                    drawcraft_render::resolve_text_face(drawcraft_scene::style::TextFamily::Serif)
                        .expect("system Serif face on test host");
                ui.fonts(|fonts| {
                    let data = fonts
                        .definitions()
                        .font_data
                        .get("DrawCraft Serif")
                        .unwrap();
                    assert_eq!(data.index, expected.index);
                    assert_eq!(data.bytes(), expected.data.as_ref());
                });
                editor.paint(ui, screen, Color32::BLACK);
            },
        );
        let family = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.job.text == "Serif text" => t
                .galley
                .job
                .sections
                .first()
                .map(|r| r.format.font_id.family.clone()),
            _ => None,
        });
        out.textures_delta.clear();
        assert_eq!(
            family,
            Some(egui::FontFamily::Name("DrawCraft Serif".into()))
        );
    }

    /// A bundled display-font edit must not silently use proportional Inter.
    #[test]
    fn bundled_display_font_editor_uses_named_family() {
        use drawcraft_scene::style::TextFamily;
        for (family, name) in [
            (TextFamily::RougeScript, "DrawCraft Rouge Script"),
            (TextFamily::Agbalumo, "DrawCraft Agbalumo"),
            (TextFamily::Chewy, "DrawCraft Chewy"),
            (TextFamily::Montez, "DrawCraft Montez"),
            (TextFamily::PlaywriteEs, "DrawCraft Playwrite ES"),
        ] {
            let ctx = egui::Context::default();
            crate::configure_fonts(&ctx);
            let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
            let mut editor = TextEditor::new(Point::new(100., 100.));
            editor.content = "love you".into();
            editor.format.text.family = family;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    // Verify the primary desktop face uses the exact shared font
                    // bytes and collection index, not merely a renamed sans family.
                    let expected =
                        drawcraft_render::resolve_text_face(family).expect("bundled display face");
                    ui.fonts(|fonts| {
                        let data = fonts.definitions().font_data.get(name).unwrap();
                        assert_eq!(data.index, expected.index);
                        assert_eq!(data.bytes(), expected.data.as_ref());
                        // Greek/Cyrillic fallback must match the saved renderer.
                        let family = fonts
                            .definitions()
                            .families
                            .get(&egui::FontFamily::Name(name.into()))
                            .unwrap();
                        assert_eq!(&family[..2], &[name, "Inter Regular"]);
                    });
                    editor.paint(ui, screen, Color32::BLACK);
                },
            );
            let family = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.text == "love you" => t
                    .galley
                    .job
                    .sections
                    .first()
                    .map(|r| r.format.font_id.family.clone()),
                _ => None,
            });
            out.textures_delta.clear();
            assert_eq!(family, Some(egui::FontFamily::Name(name.into())));
        }
    }

    /// Typing the first character must not move the lower selection border upward.
    #[test]
    fn first_character_keeps_editor_line_height() {
        let ctx = egui::Context::default();
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut editor = TextEditor::new(Point::new(100., 100.));
        let mut frame = |events| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    editor.paint(ui, screen, Color32::BLACK);
                },
            );
            out.textures_delta.clear();
            editor.selection_bounds.unwrap().height()
        };
        let empty = frame(vec![]);
        let typed = frame(vec![egui::Event::Text("a".into())]);
        assert!(
            (empty - typed).abs() < 0.01,
            "empty {empty}, first character {typed}"
        );
    }

    /// Exercise the actual native input widget, not only the catalog's string matching.
    #[test]
    fn autocomplete_accept_escape_and_normal_prose() {
        let ctx = egui::Context::default();
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut editor = TextEditor::new(Point::new(100., 100.));
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    assert!(matches!(editor.action(ui, screen), EditAction::Continue));
                    editor.paint(ui, screen, Color32::BLACK);
                },
            );
            // Headless tests consume texture deltas without a GPU; the actual window uploads them.
            output.textures_delta.clear();
            (editor.content.clone(), editor.autocomplete.open)
        };
        frame(vec![]);
        assert_eq!(
            frame(vec![egui::Event::Paste(r"$\int".into())]),
            (r"$\int".into(), true)
        );
        let (content, open) = frame(vec![key(egui::Key::Enter)]);
        assert_eq!(content, r"$\int_{0}^{\pi}");
        assert!(!open);
        assert!(frame(vec![egui::Event::Text(r"\fr".into())]).1);
        let (content, open) = frame(vec![key(egui::Key::Escape)]);
        assert_eq!(content, r"$\int_{0}^{\pi}\fr");
        assert!(!open);
        // Closing the math delimiter restores ordinary editing, even when prose contains a slash.
        assert!(!frame(vec![egui::Event::Text(r"$ prose \int".into())]).1);
        assert!(frame(vec![key(egui::Key::Enter)]).0.ends_with('\n'));
    }

    /// Reproduce the tiny input box in the original screenshot: the actual popup must
    /// have the designed width, colors and readable previews independent of that box.
    #[test]
    fn autocomplete_panel_stays_full_width_and_mouse_selects() {
        let ctx = egui::Context::default();
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut editor = TextEditor::new(Point::new(100., 100.));
        let frame = |editor: &mut TextEditor, events: Vec<egui::Event>| {
            let mut popup_id = None;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    popup_id = Some(
                        ui.scope_id()
                            .with("canvas-text-edit")
                            .with("latex-suggestions"),
                    );
                    // A panel click must continue the edit instead of committing the math.
                    assert!(matches!(editor.action(ui, screen), EditAction::Continue));
                    editor.paint(ui, screen, super::super::Palette::new(false).text);
                },
            );
            output.textures_delta.clear();
            (output.shapes, popup_id.unwrap())
        };
        frame(&mut editor, vec![]);
        frame(&mut editor, vec![egui::Event::Paste(r"$\int".into())]);
        let (shapes, popup_id) = frame(&mut editor, vec![]);
        assert!(editor.autocomplete.open);
        let popup = ctx.memory(|m| m.area_rect(popup_id)).unwrap();
        // The approved draft width is 384 points even though the source box is much narrower.
        assert!((popup.width() - 384.).abs() <= 1., "{popup:?}");
        assert!(screen.contains_rect(popup), "{popup:?}");
        assert!(
            shapes.iter().any(|shape| match &shape.shape {
                egui::Shape::Rect(r) =>
                    r.fill == Color32::WHITE && (r.rect.width() - 384.).abs() < 1.,
                _ => false,
            }),
            "The first FigCraft layout uses the light DrawCraft panel background"
        );
        // Select the second (ordinary integral) row with a genuine press and release.
        let pos = popup.min + Vec2::new(130., 37. + 60. + 20.);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut editor, vec![egui::Event::PointerMoved(pos)]);
        frame(&mut editor, vec![button(true)]);
        frame(&mut editor, vec![button(false)]);
        assert_eq!(editor.content, r"$\int ");
        assert!(!editor.autocomplete.open);
    }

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

    /// Actual Parley/RaTeX metrics must scale plain text, standalone math and
    /// mixed content through the same desktop corner-resize path.
    #[test]
    fn corner_resize_scales_text_and_equations_with_actual_layout() {
        use super::super::{DrawCraft, Icon};
        use drawcraft_scene::transform::Corner;
        let screen = egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(1400., 900.));
        for text in ["DrawCraft text", r"$\frac{a}{b}$", r"Voltage $V=IR$"] {
            let ctx = egui::Context::default();
            let mut app = DrawCraft::default();
            let mut scene = drawcraft_scene::Scene::default();
            let format = drawcraft_scene::style::TextFormat::default();
            let (w, h) = drawcraft_render::measure_styled_text(text, None, format);
            let original = scene
                .add_text(
                    text.into(),
                    drawcraft_scene::Rect::new(100., 200., 100. + w, 200. + h),
                )
                .unwrap();
            app.shape_canvas.open_document(scene.clone()).unwrap();
            app.active = Icon::Select;
            let mut frame = eframe::Frame::_new_kittest();
            let mut run = |app: &mut DrawCraft, events: Vec<egui::Event>| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        focused: true,
                        events,
                        ..Default::default()
                    },
                    |ui| eframe::App::ui(app, ui, &mut frame),
                );
                out.textures_delta.clear();
            };
            let click = |pos, pressed| {
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };
            let view = app.shape_canvas.view(screen);
            let center = view.project(original.bounds.center());
            run(&mut app, vec![]);
            run(&mut app, click(center, true));
            run(&mut app, click(center, false));
            run(&mut app, vec![]);
            let corner = Corner::BottomRight;
            let handle = view.project(transform::corner_handle(original.bounds, corner));
            let target = handle + egui::vec2(w as f32, h as f32);
            run(&mut app, click(handle, true));
            run(&mut app, vec![egui::Event::PointerMoved(target)]);
            let current = app.shape_canvas.document_scene();
            assert!(
                (current.style(original.id).text.size - 40.).abs() < 0.01,
                "{text}"
            );
            assert!(!current.text_wraps(original.id));
            assert_eq!(current.text(original.id), Some(text));
            let new_bounds = current.shapes()[0].bounds;
            let (expected_w, expected_h) =
                drawcraft_render::measure_styled_text(text, None, current.style(original.id).text);
            assert!((new_bounds.width() - expected_w).abs() < 1e-5);
            assert!((new_bounds.height() - expected_h).abs() < 1e-5);
            assert_eq!(new_bounds.origin(), original.bounds.origin());
            run(&mut app, click(target, false));
            let after = app.shape_canvas.document_scene().clone();
            app.shape_canvas.history_action(false);
            assert_eq!(app.shape_canvas.document_scene(), &scene);
            app.shape_canvas.history_action(true);
            assert_eq!(app.shape_canvas.document_scene(), &after);
        }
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

#[cfg(test)]
mod stability_undo_tests {
    use super::*;

    /// A new edit session must not inherit the undo state of a previously edited object.
    #[test]
    fn fresh_editor_undo_does_not_import_previous_text() {
        let ctx = egui::Context::default();
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let mut scene = drawcraft_scene::Scene::default();
        let shape = scene
            .add_text("SecretFirst".into(), Rect::new(100., 100., 300., 140.))
            .unwrap();
        let frame = |editor: &mut TextEditor, time, events: Vec<egui::Event>| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(time),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| editor.paint(ui, screen, Color32::BLACK),
            );
            output.textures_delta.clear();
        };
        let mut first = TextEditor::existing(shape, "SecretFirst", false);
        frame(&mut first, 0., vec![]);
        frame(&mut first, 1., vec![egui::Event::Text(" changed".into())]);
        frame(&mut first, 2., vec![]);
        assert!(first.content.contains("SecretFirst"));
        let mut second = TextEditor::new(Point::new(400., 100.));
        frame(&mut second, 3., vec![]);
        frame(
            &mut second,
            4.,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        );
        assert!(
            second.content.is_empty(),
            "previous object's text leaked: {:?}",
            second.content
        );
    }
}

#[cfg(test)]
mod stability_caret_hit_tests {
    use super::super::canvas_view::Camera;
    use super::*;

    /// Low-zoom editor corner hit targets may overlap the glyph area, but a
    /// text-body click must remain a caret action rather than a resize.
    #[test]
    fn tiny_text_body_click_keeps_editing() {
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        for (zoom, text) in [(0.25, "Hi"), (0.1, ".")] {
            let ctx = egui::Context::default();
            let view = Camera {
                origin: Point::ZERO,
                zoom,
            }
            .view(screen);
            let mut editor = TextEditor::new(Point::new(100., 100.));
            editor.content = text.into();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    ..Default::default()
                },
                |ui| editor.paint(ui, view, Color32::BLACK),
            );
            out.textures_delta.clear();
            let pos = view.project(editor.selection_bounds.unwrap().center());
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
                    assert!(matches!(editor.action(ui, view), EditAction::Continue));
                },
            );
            out.textures_delta.clear();
        }
    }
}

#[cfg(test)]
mod stability_short_completion_tests {
    use super::*;

    #[test]
    fn tiny_viewport_does_not_open_header_only_completion() {
        let ctx = egui::Context::default();
        let screen = UiRect::from_min_size(Pos2::ZERO, Vec2::new(100., 50.));
        let mut editor = TextEditor::new(Point::new(10., 10.));
        editor.content = r"$\fr".into();
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                focused: true,
                ..Default::default()
            },
            |ui| editor.paint(ui, screen, Color32::BLACK),
        );
        out.textures_delta.clear();
        assert!(!editor.autocomplete.open);
    }
}
