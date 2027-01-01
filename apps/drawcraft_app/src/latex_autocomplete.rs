//! DrawCraft's native LaTeX suggestion panel: real equation previews and editable commands.
use std::{collections::HashMap, ops::Range};

use super::{Palette, panel};
use drawcraft_math::completion::{self, Completion};
use eframe::egui::{
    self, Align2, Color32, FontId, Id, Key, Pos2, Rect, Sense, TextureHandle, Vec2,
    text::{CCursor, CCursorRange, CharIndex},
    widgets::text_edit::{TextEditOutput, TextEditState},
};

// Match the first FigCraft design, including its stable width and four visible results.
// The footer was intentionally removed; keyboard navigation remains available.
const WIDTH: f32 = 384.;
const ROW: f32 = 58.;
// The original FigCraft mockup spaces the 58-point rows two points apart.
const ROW_GAP: f32 = 2.;
const HEADER: f32 = 37.;
const PAD: f32 = 6.;
const VISIBLE: usize = 4;

/// A text editor owns its popup, query state, and preview textures, not the saved scene.
#[derive(Default)]
pub(super) struct Autocomplete {
    pub(super) open: bool,
    bounds: Option<Rect>,
    query: Option<(usize, String)>,
    dismissed: Option<(usize, String)>,
    selected: usize,
    previews: HashMap<(&'static str, Color32), Option<TextureHandle>>,
}

impl Autocomplete {
    /// A suggestion click must reach this control instead of committing canvas text.
    pub(super) fn contains(&self, pos: Pos2) -> bool {
        self.open && self.bounds.is_some_and(|rect| rect.contains(pos))
    }

    /// Keep the native input and its cursor, but explicitly paint DrawCraft's own popup.
    /// The default egui popup inherited its narrow text-box width and unrelated dark theme.
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        id: Id,
        edit: egui::TextEdit<'_>,
        ink: Color32,
    ) -> TextEditOutput {
        // The enclosing modal owns keyboard input; do not consume its Escape,
        // Tab or Enter through a previously open math popup.
        if !ui.is_enabled() {
            self.open = false;
            self.bounds = None;
            return edit.show(ui);
        }
        let ctx = ui.ctx().clone();
        // Consume only unmodified menu keys when the popup was open on the preceding frame.
        // Modified arrows, shortcuts, and ordinary prose continue through the native widget.
        let mut movement = 0isize;
        let mut accept = false;
        let mut dismiss = false;
        if self.open {
            ui.input_mut(|input| {
                input.events.retain(|event| {
                    let egui::Event::Key {
                        key,
                        modifiers,
                        pressed: true,
                        ..
                    } = event
                    else {
                        return true;
                    };
                    if !modifiers.is_none() {
                        return true;
                    }
                    match key {
                        Key::ArrowDown => movement += 1,
                        Key::ArrowUp => movement -= 1,
                        Key::Enter | Key::Tab => accept = true,
                        Key::Escape => dismiss = true,
                        _ => return true,
                    }
                    false
                })
            });
        }
        // A pointer over the menu should not surrender the text field's keyboard focus.
        let pointer_on_popup = ctx
            .pointer_interact_pos()
            .is_some_and(|pos| self.contains(pos));
        let surrender = ctx.options(|options| options.input_options.surrender_focus_on);
        if pointer_on_popup {
            ctx.options_mut(|options| {
                options.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never
            });
        }
        let filter = edit.get_event_filter();
        let edit = edit.event_filter(egui::EventFilter {
            tab: filter.tab || self.open,
            escape: filter.escape || self.open,
            ..filter
        });
        let (output, text) = edit.show_returning_text(ui);
        ctx.options_mut(|options| options.input_options.surrender_focus_on = surrender);

        // Detect the command at the actual character cursor. Selections are not replaced unexpectedly.
        self.open = false;
        self.bounds = None;
        let Some(cursor) = output
            .cursor_range
            .filter(|cursor| cursor.primary == cursor.secondary)
        else {
            return output;
        };
        let end = cursor.primary.index.0;
        let start = text
            .as_str()
            .chars()
            .take(end)
            .enumerate()
            .filter(|(_, c)| !c.is_ascii_alphabetic() && *c != '\\')
            .last()
            .map_or(0, |(i, _)| i + 1);
        let word: String = text
            .as_str()
            .chars()
            .skip(start)
            .take(end - start)
            .collect();
        let query = (start, word);
        if self.query.as_ref() != Some(&query) {
            self.selected = 0;
            self.dismissed = None;
        }
        self.query = Some(query.clone());
        if dismiss {
            self.dismissed = Some(query.clone());
        }
        if self.dismissed.as_ref() == Some(&query) {
            return output;
        }
        let results = completion::matches(text.as_str(), &query.1, start, end);
        if results.is_empty() || !output.response.response.has_focus() {
            return output;
        }
        self.selected =
            (self.selected as isize + movement).rem_euclid(results.len() as isize) as usize;

        // Place a fixed-width panel beside the actual caret; move above it only if the lower
        // viewport has insufficient space. The width never depends on a two-character input.
        let caret = output
            .galley
            .pos_from_cursor(cursor.primary)
            .translate(output.galley_pos.to_vec2());
        let screen = ctx.content_rect().shrink(8.);
        let width = WIDTH.min(screen.width().max(1.));
        let visible = results.len().min(VISIBLE) as f32;
        // Include the exact inter-row spacing, so four full results fit without clipping.
        let desired_height = HEADER + PAD + ROW * visible + ROW_GAP * (visible - 1.);
        let below = screen.bottom() - caret.bottom() - 5.;
        let above = caret.top() - screen.top() - 5.;
        let place_below = below >= desired_height || below >= above;
        let height = desired_height
            .min(if place_below { below } else { above })
            .max(1.);
        // A header without even one result is not a usable suggestion menu.
        // Keep ordinary editor input available until the viewport can fit a row.
        if height < HEADER + PAD + ROW {
            return output;
        }
        let x = caret
            .left()
            .clamp(screen.left(), (screen.right() - width).max(screen.left()));
        let y = if place_below {
            caret.bottom() + 5.
        } else {
            caret.top() - height - 5.
        };
        let bounds = Rect::from_min_size(
            Pos2::new(
                x,
                y.clamp(screen.top(), (screen.bottom() - height).max(screen.top())),
            ),
            Vec2::new(width, height),
        );

        let clicked = if accept {
            Some(self.selected)
        } else {
            self.paint_panel(ui, id, bounds, &results, movement != 0, ink)
        };
        if let Some(index) = clicked {
            // Replace only the command and leave preceding/following source intact.
            let mut caret = CCursor::new(CharIndex(start));
            text.delete_char_range(Range {
                start: CharIndex(start),
                end: CharIndex(end),
            });
            text.insert_text_at(&mut caret, &results[index].0, usize::MAX);
            let mut state = TextEditState::load(&ctx, id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::one(caret)));
            state.store(&ctx, id);
            ctx.memory_mut(|memory| memory.request_focus(id));
            ctx.request_repaint();
        } else {
            self.open = true;
            self.bounds = Some(bounds);
        }
        output
    }

    /// Draw the first FigCraft layout, with shared palette, border, typography and eight-point rows.
    fn paint_panel(
        &mut self,
        ui: &egui::Ui,
        id: Id,
        bounds: Rect,
        results: &[(String, Completion)],
        moved: bool,
        ink: Color32,
    ) -> Option<usize> {
        let ctx = ui.ctx().clone();
        let colors = Palette::new(ink.r() > 128);
        egui::Area::new(id.with("latex-suggestions"))
            .order(egui::Order::Foreground)
            .fixed_pos(bounds.min)
            .movable(false)
            .constrain(false)
            // A native Area fades by default, making the first frames translucent and hard to
            // read. The design is an immediate, opaque suggestion panel instead.
            .fade_in(false)
            .show(&ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(bounds.size(), Sense::hover());
                panel(ui.painter(), r, colors, 1.);
                ui.painter().text(
                    r.min + Vec2::new(14., 19.),
                    Align2::LEFT_CENTER,
                    "Suggestions",
                    FontId::proportional(12.),
                    colors.secondary,
                );
                let rows =
                    Rect::from_min_max(r.min + Vec2::new(PAD, HEADER), r.max - Vec2::splat(PAD));
                ui.scope_builder(egui::UiBuilder::new().max_rect(rows), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(rows));
                    ui.spacing_mut().item_spacing.y = ROW_GAP;
                    // Keep the scroll thumb consistent with the same local palette as the panel,
                    // without changing the global egui theme or any existing DrawCraft control.
                    ui.visuals_mut().widgets.inactive.bg_fill = colors.border;
                    ui.visuals_mut().widgets.hovered.bg_fill = colors.active;
                    ui.visuals_mut().widgets.active.bg_fill = colors.active_border;
                    egui::ScrollArea::vertical()
                        .id_salt("latex-rows")
                        .max_height(rows.height())
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let mut clicked = None;
                            for (index, (_, entry)) in results.iter().enumerate() {
                                let (row, response) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), ROW),
                                    Sense::click(),
                                );
                                // Keyboard and pointer use one selected index. Update hover before
                                // painting its highlight so the new row responds immediately.
                                if response.hovered() && ui.input(|input| input.pointer.is_moving())
                                {
                                    self.selected = index;
                                    ctx.request_repaint();
                                }
                                // Autocomplete keeps its existing editor-owned
                                // arrow/Enter navigation, but expose each row's
                                // real command and selected state to native accessibility.
                                response.widget_info(|| {
                                    egui::WidgetInfo::selected(
                                        egui::Role::Button,
                                        ui.is_enabled(),
                                        index == self.selected,
                                        format!("{}: {}", entry.label, entry.example),
                                    )
                                });
                                if index == self.selected {
                                    ui.painter().rect_filled(row, 8., colors.button);
                                    if moved {
                                        response.scroll_to_me(None);
                                    }
                                }
                                if response.clicked() {
                                    clicked = Some(index);
                                }
                                // Render only the visible rows, caching the true RaTeX equation preview.
                                if ui.is_rect_visible(row) {
                                    let texture = self
                                        .previews
                                        .entry((entry.example, colors.text))
                                        .or_insert_with(|| {
                                            let pixmap = drawcraft_render::math_preview(
                                                entry.example,
                                                colors.text.to_srgba_unmultiplied(),
                                            )?;
                                            let image = egui::ColorImage::from_rgba_premultiplied(
                                                [pixmap.width() as usize, pixmap.height() as usize],
                                                pixmap.data(),
                                            );
                                            Some(ctx.load_texture(
                                                entry.example,
                                                image,
                                                egui::TextureOptions::LINEAR,
                                            ))
                                        });
                                    if let Some(texture) = texture {
                                        let icon = Rect::from_center_size(
                                            row.left_center() + Vec2::new(37., 0.),
                                            Vec2::new(52., 32.),
                                        );
                                        ui.painter().image(
                                            texture.id(),
                                            icon,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1., 1.)),
                                            Color32::WHITE,
                                        );
                                    }
                                    // Preserve the design's two fixed text lines: long matrix
                                    // and piecewise templates are elided instead of spilling out.
                                    let x = row.left() + 86.;
                                    let available = (row.right() - x - 10.).max(1.);
                                    paint_line(
                                        ui,
                                        Pos2::new(x, row.top() + 17.),
                                        entry.label,
                                        FontId::proportional(13.),
                                        colors.text,
                                        available,
                                    );
                                    if paint_line(
                                        ui,
                                        Pos2::new(x, row.top() + 39.),
                                        entry.example,
                                        FontId::monospace(12.),
                                        colors.secondary,
                                        available,
                                    ) {
                                        // The full example remains discoverable via the native tooltip
                                        // and is always inserted unchanged when the row is selected.
                                        response.on_hover_text(entry.example);
                                    }
                                }
                            }
                            clicked
                        })
                        .inner
                })
                .inner
            })
            .inner
    }
}

/// Lay out one bounded line inside the row, returning whether the visual string was elided.
/// This affects only popup presentation, not the editable source inserted by a selection.
fn paint_line(
    ui: &egui::Ui,
    left_center: Pos2,
    text: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> bool {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.painter().layout_job(job);
    let elided = galley.elided;
    let pos = left_center - Vec2::new(0., galley.size().y / 2.);
    ui.painter().galley(pos, galley, color);
    elided
}
