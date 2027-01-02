//! Object-specific controls using the approved floating-panel geometry.
use super::{Palette, canvas_view::View, color_picker::ColorPicker, panel};
use drawcraft_scene::{
    ObjectStyle, ShapeKind,
    style::{FillPattern, LineStyle, Roughness, TextAlign, TextFamily},
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

/// A stable snapshot of the selected object for rendering and command routing.
#[derive(Clone, Copy)]
pub(super) struct SelectedProperties {
    pub id: u64,
    pub kind: ShapeKind,
    pub style: ObjectStyle,
    pub table: Option<(usize, usize)>,
    // Screen-space extent of the selected object, including rotation and path handles.
    pub anchor: Rect,
}
/// Keep slider edits local until release so one gesture creates one history entry.
#[derive(Default)]
pub(super) struct PropertiesPanel {
    opacity: Option<(u64, u8)>,
    scroll: f32,
    selected: Option<u64>,
    // A single shared custom picker follows the active stroke or fill swatch.
    picker: Option<ColorPicker>,
    // A completed font-size step can reflow the selection under the pointer.
    // Retain the panel's screen position until that interaction ends.
    font_step_anchor: Option<(u64, View, Rect)>,
}

/// Full height follows the object-specific controls and preserves the approved width.
fn full_height(kind: ShapeKind) -> f32 {
    let rows = match kind {
        ShapeKind::Rectangle | ShapeKind::Triangle => 10,
        // Circles and stretched ellipses have no corners; omit one row.
        ShapeKind::Circle => 9,
        ShapeKind::Arrow | ShapeKind::Line => 6,
        ShapeKind::Pen => 4,
        ShapeKind::Table => 6,
        ShapeKind::Text => 6,
        ShapeKind::Image => 1,
    };
    54. + rows as f32 * 39.
}

/// Place beside the actual selection, preferring its right side, then left,
/// above or below when the viewport edges leave too little lateral space.
pub(super) fn bounds(title: Rect, screen: Rect, selection: SelectedProperties) -> Rect {
    floating_bounds(
        title,
        screen,
        selection.anchor,
        252.,
        full_height(selection.kind),
    )
}

/// Use the same safe viewport placement for both properties and contextual group controls.
pub(super) fn floating_bounds(
    title: Rect,
    screen: Rect,
    anchor: Rect,
    desired_width: f32,
    desired_height: f32,
) -> Rect {
    // Reserve the actual bottom controls when they exist. Extending the
    // rectangle below that boundary manufactured room by overlapping other UI.
    let [zoom, history] = super::bottom_panel_rects(screen);
    let bottom = if zoom.is_positive() {
        zoom.top().min(history.top()) - 12.
    } else {
        screen.bottom() - 12.
    };
    let safe = Rect::from_min_max(
        Pos2::new(screen.left() + 12., title.bottom() + 12.),
        Pos2::new(screen.right() - 12., bottom),
    );
    // Both contextual panels have fixed-width controls. Properties can
    // scroll its body, but it still needs its title and at least one row.
    if safe.width() < desired_width || safe.height() < desired_height.min(92.) {
        return Rect::NOTHING;
    }
    let width = desired_width;
    let height = desired_height.min(safe.height());
    let size = Vec2::new(width, height);
    let a = anchor;
    let gap = 16.;
    // Position range is the nonnegative space remaining after the panel.
    // Subtracting height from the absolute bottom introduced rounding error
    // at exact fit, occasionally making clamp's upper bound less than its lower.
    let max_position = safe.min + (safe.size() - size);
    let clamp_y = |y: f32| y.clamp(safe.top(), max_position.y);
    let clamp_x = |x: f32| x.clamp(safe.left(), max_position.x);
    let x_right = a.right() + gap;
    let x_left = a.left() - gap - width;
    let position = if x_right + width <= safe.right() && x_right >= safe.left() {
        Pos2::new(x_right, clamp_y(a.top()))
    } else if x_left >= safe.left() && x_left + width <= safe.right() {
        Pos2::new(x_left, clamp_y(a.top()))
    } else if a.bottom() + gap + height <= safe.bottom() {
        Pos2::new(clamp_x(a.center().x - width * 0.5), a.bottom() + gap)
    } else if a.top() - gap - height >= safe.top() {
        Pos2::new(clamp_x(a.center().x - width * 0.5), a.top() - gap - height)
    } else {
        // For a viewport-spanning selection, prefer whichever side has more free space.
        let right_space = safe.right() - a.right();
        let left_space = a.left() - safe.left();
        Pos2::new(
            if right_space >= left_space {
                safe.right() - width
            } else {
                safe.left()
            },
            clamp_y(a.top()),
        )
    };
    // At an exact fit, reconstructing max by addition can also round a
    // coordinate a fraction past the safe edge. Keep the real viewport edge.
    Rect::from_min_max(position, (position + size).min(safe.max))
}

/// A supported user action; desktop routing delegates to the shared engine.
pub(super) enum PropertyAction {
    Style(ObjectStyle),
    Dimensions(usize, usize),
}
impl PropertiesPanel {
    /// Use the same pinned rectangle for input exclusion and actual painting.
    /// Re-anchor when the pointer leaves the panel and its popups, selection changes, or the view moves.
    pub(super) fn panel_bounds(
        &mut self,
        title: Rect,
        view: View,
        selected: Option<SelectedProperties>,
        pointer: Option<Pos2>,
        popup_open: bool,
    ) -> Option<Rect> {
        if let Some((id, original, rect)) = self.font_step_anchor
            && selected.is_some_and(|p| p.id == id)
            && view.screen == original.screen
            && view.camera == original.camera
            // An owned popup can extend beyond the panel. Moving into it must not
            // relocate its trigger or the picker while choosing a value.
            && (popup_open || self.picker.is_some() || pointer.is_some_and(|p| rect.contains(p)))
        {
            return Some(rect);
        }
        self.font_step_anchor = None;
        selected.map(|p| bounds(title, view.screen, p))
    }

    /// Pin only successful stepper actions, rather than freezing normal panel placement.
    pub(super) fn remember_font_step(
        &mut self,
        selected: SelectedProperties,
        action: &PropertyAction,
        view: View,
        rect: Rect,
        pointer: Option<Pos2>,
    ) {
        if let PropertyAction::Style(style) = action
            && style.text.size != selected.style.text.size
            && pointer.is_some_and(|p| rect.contains(p))
        {
            self.font_step_anchor = Some((selected.id, view, rect));
        }
    }

    /// While open, the picker owns canvas input and text shortcuts.
    pub(super) fn picker_open(&self) -> bool {
        self.picker.is_some()
    }
    /// Discard transient controls when the selection disappears.
    pub(super) fn close_picker(&mut self) {
        self.picker = None;
    }

    /// Input routing uses the same foreground surface as the painted picker.
    pub(super) fn picker_contains(&self, properties: Rect, screen: Rect, point: Pos2) -> bool {
        self.picker
            .as_ref()
            .is_some_and(|picker| picker.bounds(properties, screen).contains(point))
    }

    /// A blank-canvas click completes a valid HEX draft before closing both
    /// panels. Invalid or canceled input leaves the saved style unchanged.
    pub(super) fn finish_picker(
        &mut self,
        mut style: ObjectStyle,
        cancel: bool,
    ) -> Option<ObjectStyle> {
        let mut picker = self.picker.take()?;
        if picker.finish_hex(cancel) {
            picker.apply_choice(&mut style);
            Some(style)
        } else {
            None
        }
    }

    /// The color/opacity drag is a render-only appearance, keyed to the
    /// current selection. Normal property commands still commit the final value.
    pub(super) fn preview_style(&self, selected: SelectedProperties) -> Option<(u64, ObjectStyle)> {
        if self.selected != Some(selected.id) {
            return None;
        }
        let mut style = selected.style;
        if let Some((_, opacity)) = self.opacity.filter(|(id, _)| *id == selected.id) {
            style.opacity = opacity;
        }
        if let Some(picker) = &self.picker {
            picker.preview_choice(&mut style);
        }
        (style != selected.style).then_some((selected.id, style))
    }

    /// Draw matching chrome, color swatches, widths, line styles and opacity.
    pub(super) fn paint(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        colors: Palette,
        selected: SelectedProperties,
    ) -> Option<PropertyAction> {
        panel(ui.painter(), rect, colors, 1.);
        let kind = match selected.kind {
            ShapeKind::Rectangle => "Square",
            ShapeKind::Triangle => "Triangle",
            ShapeKind::Circle => "Circle",
            ShapeKind::Line => "Line",
            ShapeKind::Arrow => "Arrow",
            ShapeKind::Pen => "Pen",
            ShapeKind::Text => "Text",
            ShapeKind::Image => "Image",
            ShapeKind::Table => "Table",
        };
        let left = rect.left() + 12.;
        label(
            ui,
            Pos2::new(left, rect.top() + 23.),
            "Properties",
            colors.text,
            15.,
        );
        ui.painter().text(
            Pos2::new(rect.right() - 12., rect.top() + 23.),
            Align2::RIGHT_CENTER,
            kind,
            FontId::proportional(11.),
            colors.secondary,
        );
        divider(ui, rect, rect.top() + 42., colors);
        // Short windows scroll the control body while the title and outer panel stay fixed.
        if self.selected != Some(selected.id) {
            self.selected = Some(selected.id);
            self.scroll = 0.;
            self.opacity = None;
            // A new selection must not inherit the previous object’s color draft.
            self.picker = None;
        }
        let max_scroll = (full_height(selected.kind) - rect.height()).max(0.);
        if ui.input(|i| i.pointer.hover_pos().is_some_and(|p| rect.contains(p))) {
            self.scroll =
                (self.scroll - ui.input(|i| i.smooth_scroll_delta.y)).clamp(0., max_scroll);
        } else {
            self.scroll = self.scroll.clamp(0., max_scroll);
        }
        let old_clip = ui.clip_rect();
        let body = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + 43.), rect.max);
        ui.set_clip_rect(old_clip.intersect(body));
        let mut y = rect.top() + 49. - self.scroll;
        let mut style = selected.style;
        let displayed = self
            .preview_style(selected)
            .map_or(style, |(_, style)| style);
        let mut action = None;
        let area = matches!(
            selected.kind,
            ShapeKind::Rectangle | ShapeKind::Triangle | ShapeKind::Circle
        );
        let stroke = !matches!(selected.kind, ShapeKind::Image);
        if stroke {
            label(ui, Pos2::new(left, y + 16.), "Stroke", colors.text, 12.);
            if let Some(c) = swatches(
                ui,
                rect,
                y,
                colors,
                displayed.stroke,
                false,
                &mut self.picker,
            ) {
                style.stroke = c;
            }
            y += 39.;
        }
        if area || selected.table.is_some() {
            label(ui, Pos2::new(left, y + 16.), "Fill", colors.text, 12.);
            if let Some(c) = swatches(ui, rect, y, colors, displayed.fill, true, &mut self.picker) {
                style.fill = c;
            }
            y += 39.;
        }
        if stroke && selected.kind != ShapeKind::Text {
            label(ui, Pos2::new(left, y + 16.), "Width", colors.text, 12.);
            for (i, w) in [1., 2., 4.].into_iter().enumerate() {
                let r = control_rect(rect, y, i, 3);
                if tile(
                    ui,
                    r,
                    colors,
                    style.width == w,
                    ("width", i),
                    &format!("{w} px stroke"),
                ) {
                    style.width = w;
                }
                ui.painter().line_segment(
                    [
                        r.center() - Vec2::new(11., 0.),
                        r.center() + Vec2::new(11., 0.),
                    ],
                    Stroke::new(w, colors.text),
                );
            }
            y += 39.;
        }
        if area
            || matches!(
                selected.kind,
                ShapeKind::Line | ShapeKind::Arrow | ShapeKind::Pen
            )
        {
            label(ui, Pos2::new(left, y + 16.), "Style", colors.text, 12.);
            for (i, line) in [LineStyle::Solid, LineStyle::Dashed, LineStyle::Dotted]
                .into_iter()
                .enumerate()
            {
                let r = control_rect(rect, y, i, 3);
                if tile(
                    ui,
                    r,
                    colors,
                    style.line == line,
                    ("line", i),
                    ["Solid", "Dashed", "Dotted"][i],
                ) {
                    style.line = line;
                }
                let p = r.center() - Vec2::new(11., 0.);
                match line {
                    LineStyle::Solid => {
                        ui.painter().line_segment(
                            [p, p + Vec2::new(22., 0.)],
                            Stroke::new(2., colors.text),
                        );
                    }
                    LineStyle::Dashed => {
                        for j in 0..3 {
                            let p = p + Vec2::new(j as f32 * 8., 0.);
                            ui.painter().line_segment(
                                [p, p + Vec2::new(5., 0.)],
                                Stroke::new(2., colors.text),
                            );
                        }
                    }
                    LineStyle::Dotted => {
                        for j in 0..5 {
                            ui.painter().circle_filled(
                                p + Vec2::new(j as f32 * 5., 0.),
                                1.,
                                colors.text,
                            );
                        }
                    }
                }
            }
            y += 39.;
        }
        // Only shapes with corners (and the existing line/arrow controls) need this row.
        if matches!(
            selected.kind,
            ShapeKind::Rectangle | ShapeKind::Triangle | ShapeKind::Line | ShapeKind::Arrow
        ) {
            label(ui, Pos2::new(left, y + 16.), "Corners", colors.text, 12.);
            for (i, rounded) in [false, true].into_iter().enumerate() {
                let r = control_rect(rect, y, i, 2);
                if tile(
                    ui,
                    r,
                    colors,
                    style.rounded == rounded,
                    ("corners", i),
                    ["Sharp", "Rounded"][i],
                ) {
                    style.rounded = rounded;
                }
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    if rounded { "Rounded" } else { "Sharp" },
                    FontId::proportional(11.),
                    colors.text,
                );
            }
            y += 39.;
        }
        // Sloppiness remains available to every previously supported shape, including circles.
        if area || matches!(selected.kind, ShapeKind::Line | ShapeKind::Arrow) {
            label(ui, Pos2::new(left, y + 16.), "Sloppiness", colors.text, 12.);
            for (i, rough) in [
                Roughness::Architect,
                Roughness::Artist,
                Roughness::Cartoonist,
            ]
            .into_iter()
            .enumerate()
            {
                let r = control_rect(rect, y, i, 3);
                if tile(
                    ui,
                    r,
                    colors,
                    style.roughness == rough,
                    ("rough", i),
                    ["Architect", "Artist", "Cartoonist"][i],
                ) {
                    style.roughness = rough;
                }
                let p = r.center() - Vec2::new(12., 0.);
                let amplitude = i as f32 * 2.;
                ui.painter().add(egui::Shape::line(
                    vec![
                        p,
                        p + Vec2::new(6., amplitude),
                        p + Vec2::new(12., -amplitude),
                        p + Vec2::new(18., amplitude),
                        p + Vec2::new(24., 0.),
                    ],
                    Stroke::new(1.5, colors.text),
                ));
            }
            y += 39.;
        }
        if area {
            label(
                ui,
                Pos2::new(left, y + 10.),
                "Fill pattern",
                colors.text,
                12.,
            );
            y += 20.;
            for (i, pattern) in [
                FillPattern::Hachure,
                FillPattern::Backslash,
                FillPattern::Crosshatch,
                FillPattern::Horizontal,
                FillPattern::Vertical,
                FillPattern::Solid,
            ]
            .into_iter()
            .enumerate()
            {
                let w = 74.;
                let r = Rect::from_min_size(
                    Pos2::new(left + (i % 3) as f32 * 77., y + (i / 3) as f32 * 34.),
                    Vec2::new(w, 30.),
                );
                if tile(
                    ui,
                    r,
                    colors,
                    style.pattern == pattern,
                    ("fill-pattern", i),
                    [
                        "Hachure",
                        "Backslash",
                        "Crosshatch",
                        "Horizontal",
                        "Vertical",
                        "Solid",
                    ][i],
                ) {
                    style.pattern = pattern;
                    if style.fill.is_none() {
                        style.fill = Some([180, 180, 180, 255]);
                        // The pattern just chose a real fill; the open empty-fill
                        // white draft no longer describes that target. Dismiss it
                        // just like a superseding preset, leaving Stroke alone.
                        if self.picker.as_ref().is_some_and(|p| p.targets(true)) {
                            self.picker = None;
                        }
                    }
                }
                let inner = r.shrink(8.);
                let pts = [
                    inner.left_top(),
                    inner.right_top(),
                    inner.right_bottom(),
                    inner.left_bottom(),
                ]
                .map(|p| drawcraft_scene::Point::new(f64::from(p.x), f64::from(p.y)));
                if pattern == FillPattern::Solid {
                    ui.painter().rect_filled(inner, 2., colors.secondary);
                } else {
                    for [a, b] in drawcraft_scene::style::hatch_segments(&pts, pattern) {
                        ui.painter().line_segment(
                            [
                                Pos2::new(a.x as f32, a.y as f32),
                                Pos2::new(b.x as f32, b.y as f32),
                            ],
                            Stroke::new(1., colors.secondary),
                        );
                    }
                }
            }
            y += 68.;
        }
        if selected.kind == ShapeKind::Text {
            label(ui, Pos2::new(left, y + 16.), "Font size", colors.text, 12.);
            if let Some(n) = step(ui, rect, y, colors, style.text.size, "font size", (8, 128)) {
                style.text.size = n as f32;
            }
            y += 39.;
            label(ui, Pos2::new(left, y + 16.), "Font style", colors.text, 12.);
            let r = control_rect(rect, y, 0, 1);
            font_family_selector(ui, r, colors, &mut style.text.family);
            y += 39.;
            label(ui, Pos2::new(left, y + 16.), "Alignment", colors.text, 12.);
            for (i, align) in [TextAlign::Left, TextAlign::Center, TextAlign::Right]
                .into_iter()
                .enumerate()
            {
                let r = control_rect(rect, y, i, 3);
                if tile(
                    ui,
                    r,
                    colors,
                    style.text.align == align,
                    ("align", i),
                    ["Left", "Center", "Right"][i],
                ) {
                    style.text.align = align;
                }
                for j in 0..4 {
                    let w = if j % 2 == 0 { 21. } else { 12. };
                    let x = match align {
                        TextAlign::Left => r.center().x - 11.,
                        TextAlign::Center => r.center().x - w / 2.,
                        TextAlign::Right => r.center().x + 11. - w,
                    };
                    let pos = Pos2::new(x, r.center().y - 7. + j as f32 * 5.);
                    ui.painter()
                        .line_segment([pos, pos + Vec2::new(w, 0.)], Stroke::new(1.5, colors.text));
                }
            }
            y += 39.;
            label(
                ui,
                Pos2::new(left, y + 16.),
                "Line spacing",
                colors.text,
                12.,
            );
            let spacing = style.text.spacing.unwrap_or(1.2);
            for (i, text) in ["−".to_owned(), format!("{spacing:.1}"), "+".to_owned()]
                .into_iter()
                .enumerate()
            {
                let r = control_rect(rect, y, i, 3);
                if tile(ui, r, colors, false, ("spacing", i), "Line spacing") {
                    if i == 0 {
                        style.text.spacing = Some((spacing - 0.1).max(0.8));
                    }
                    if i == 2 {
                        style.text.spacing = Some((spacing + 0.1).min(3.));
                    }
                }
                ui.painter().text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    text,
                    FontId::proportional(12.),
                    colors.text,
                );
            }
            y += 39.;
        }
        if let Some((rows, cols)) = selected.table {
            label(ui, Pos2::new(left, y + 16.), "Rows", colors.text, 12.);
            if let Some(n) = step(ui, rect, y, colors, rows as f32, "rows", (1, 50)) {
                action = Some(PropertyAction::Dimensions(n, cols));
            }
            y += 39.;
            label(ui, Pos2::new(left, y + 16.), "Columns", colors.text, 12.);
            if let Some(n) = step(ui, rect, y, colors, cols as f32, "columns", (1, 50)) {
                action = Some(PropertyAction::Dimensions(rows, n));
            }
            y += 39.;
        }
        // The approved revised design removes the footer divider before Opacity.
        label(ui, Pos2::new(left, y + 16.), "Opacity", colors.text, 12.);
        let mut opacity = self
            .opacity
            .filter(|(id, _)| *id == selected.id)
            .map_or(style.opacity, |(_, o)| o);
        let r = Rect::from_min_size(Pos2::new(rect.right() - 144., y), Vec2::new(132., 32.));
        // Show unfinished opacity through the render-only property preview.
        let response = opacity_slider(ui, r, &mut opacity);
        if response.changed() {
            self.opacity = Some((selected.id, opacity));
        }
        if response.drag_stopped() || (response.changed() && !response.dragged()) {
            style.opacity = opacity;
            self.opacity = None;
        } else if !response.dragged()
            && !response.is_pointer_button_down_on()
            && !response.changed()
        {
            // Focus loss/cancel must not leave an abandoned preview active.
            self.opacity = None;
        }
        // Restore the clip so the picker can render outside the properties panel.
        ui.set_clip_rect(old_clip);
        if let Some(picker) = &mut self.picker
            && !picker.paint(ui, rect, colors, &mut style)
        {
            self.picker = None;
        }
        if style != selected.style {
            action = Some(PropertyAction::Style(style));
        }
        action
    }
}

/// Reuse the approved panel text and divider tokens.
fn label(ui: &egui::Ui, pos: Pos2, text: &str, color: Color32, size: f32) {
    ui.painter().text(
        pos,
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(size),
        color,
    );
}
fn divider(ui: &egui::Ui, rect: Rect, y: f32, colors: Palette) {
    ui.painter().line_segment(
        [
            Pos2::new(rect.left() + 12., y),
            Pos2::new(rect.right() - 12., y),
        ],
        Stroke::new(1., colors.border),
    );
}
/// Divide the approved 132-point control column into evenly spaced buttons.
fn control_rect(rect: Rect, y: f32, index: usize, count: usize) -> Rect {
    let width = (132. - 3. * (count - 1) as f32) / count as f32;
    Rect::from_min_size(
        Pos2::new(rect.right() - 144. + index as f32 * (width + 3.), y),
        Vec2::new(width, 32.),
    )
}
fn tile(
    ui: &mut egui::Ui,
    r: Rect,
    colors: Palette,
    active: bool,
    id: impl std::hash::Hash + std::fmt::Debug,
    hint: &str,
) -> bool {
    let response = ui.interact(r, ui.scope_id().with(("properties", id)), Sense::click());
    // Painted property tiles are real keyboard-operable controls. Expose
    // their existing labels, selection and focus just like the toolbar.
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, hint)
    });
    ui.painter().rect(
        r,
        CornerRadius::same(8),
        if active || response.hovered() {
            colors.active
        } else {
            colors.button
        },
        if active || response.has_focus() {
            Stroke::new(1., colors.active_border)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );
    response.on_hover_text(hint).clicked()
}
fn swatches(
    ui: &mut egui::Ui,
    rect: Rect,
    y: f32,
    colors: Palette,
    current: Option<[u8; 4]>,
    fill: bool,
    picker: &mut Option<ColorPicker>,
) -> Option<Option<[u8; 4]>> {
    // Stable control IDs distinguish stroke and fill without another call argument.
    let id = if fill { "fill" } else { "stroke" };
    let blue = if fill {
        [191, 220, 255, 255]
    } else {
        [25, 113, 194, 255]
    };
    let red = if fill {
        [255, 203, 203, 255]
    } else {
        [224, 49, 49, 255]
    };
    let mut changed = None;
    for (i, value) in [None, Some(blue), Some(red)].into_iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(rect.right() - 144. + i as f32 * 34., y + 3.),
            Vec2::new(29., 26.),
        );
        if tile(
            ui,
            r,
            colors,
            current == value,
            (id, i),
            if i == 0 {
                if fill { "No fill" } else { "Theme ink" }
            } else if i == 1 {
                "Blue"
            } else {
                "Red"
            },
        ) {
            changed = Some(value);
            // A preset supersedes a picker for that same color channel.
            // An independent stroke/fill edit must not discard its other draft.
            if picker.as_ref().is_some_and(|p| p.targets(fill)) {
                *picker = None;
            }
        }
        let swatch = value
            .map(|c| Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]))
            .unwrap_or(if fill {
                Color32::TRANSPARENT
            } else {
                colors.text
            });
        let inner = r.shrink(5.);
        ui.painter().rect(
            inner,
            CornerRadius::same(4),
            swatch,
            Stroke::new(1., colors.border),
            StrokeKind::Inside,
        );
        if fill && value.is_none() {
            ui.painter().line_segment(
                [inner.left_bottom(), inner.right_top()],
                Stroke::new(1., colors.secondary),
            );
        }
    }
    let r = Rect::from_min_size(Pos2::new(rect.right() - 42., y + 3.), Vec2::new(30., 26.));
    let c = current.unwrap_or(if fill {
        [255, 255, 255, 255]
    } else {
        colors.text.to_srgba_unmultiplied()
    });
    // Use a matching custom swatch rather than egui's default native color editor.
    // Do not retain a screen-space anchor from the frame the swatch opened.
    // Scroll and contextual movement can move or hide the swatch.
    if picker.as_ref().is_some_and(|p| p.targets(fill)) {
        if ui.clip_rect().intersects(r) {
            if let Some(open) = picker.as_mut() {
                open.set_anchor(r);
            }
        } else {
            *picker = None;
        }
    }
    let active = picker.as_ref().is_some_and(|p| p.targets(fill));
    if custom_color_button(ui, r, colors, c, active, id).clicked() {
        *picker = if active {
            None
        } else {
            Some(ColorPicker::new(fill, r, c))
        };
    }
    changed
}
/// Fit the fourth swatch and reuse the reference's rounded active border.
fn custom_color_button(
    ui: &mut egui::Ui,
    r: Rect,
    colors: Palette,
    rgba: [u8; 4],
    active: bool,
    id: &str,
) -> egui::Response {
    let response = ui.interact(r, ui.scope_id().with(("custom-color", id)), Sense::click());
    // Stroke and Fill have separate names and focus targets even when their
    // displayed colors match; opening the picker is a native button action.
    let hint = if id == "fill" {
        "Custom fill color"
    } else {
        "Custom stroke color"
    };
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), active, hint)
    });
    ui.painter().rect(
        r,
        8.,
        if active || response.hovered() {
            colors.active
        } else {
            colors.button
        },
        if active || response.has_focus() {
            Stroke::new(1., colors.active_border)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );
    let [rr, g, b, a] = rgba;
    ui.painter().rect(
        r.shrink(5.),
        4.,
        Color32::from_rgba_unmultiplied(rr, g, b, a),
        Stroke::new(1., colors.border),
        StrokeKind::Inside,
    );
    response.on_hover_text(hint)
}

/// Fit both the slider rail and editable percent value in the existing control column.
fn opacity_slider(ui: &mut egui::Ui, r: Rect, opacity: &mut u8) -> egui::Response {
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(r.shrink(1.))
            .layout(egui::Layout::centered_and_justified(
                egui::Direction::TopDown,
            )),
        |ui| {
            // egui lays out the numeric value in addition to the rail. Reserve enough
            // room for 100% before assigning the remaining width to the slider.
            let spacing = ui.spacing_mut();
            spacing.interact_size.x = 48.;
            spacing.item_spacing.x = 4.;
            spacing.slider_width = r.width() - 2. - 48. - 4.;
            ui.add(egui::Slider::new(opacity, 0..=100).suffix("%"))
        },
    )
    .inner
}

// The approved FigCraft text-properties control is the same 132×32 rounded
// tile as the other controls, with a centered family name and no arrow.
// Keep egui's native popup lifecycle, focus and keyboard handling.
fn font_family_selector(ui: &mut egui::Ui, rect: Rect, colors: Palette, family: &mut TextFamily) {
    const FAMILIES: [TextFamily; 8] = [
        TextFamily::Inter,
        TextFamily::Serif,
        TextFamily::Monospace,
        TextFamily::RougeScript,
        TextFamily::Agbalumo,
        TextFamily::Chewy,
        TextFamily::Montez,
        TextFamily::PlaywriteEs,
    ];
    // Exhaustive naming avoids a runtime assertion if a font variant is added.
    let label = |family| match family {
        TextFamily::Inter => "Inter",
        TextFamily::Serif => "Serif",
        TextFamily::Monospace => "Monospace",
        TextFamily::RougeScript => "Rouge Script",
        TextFamily::Agbalumo => "Agbalumo",
        TextFamily::Chewy => "Chewy",
        TextFamily::Montez => "Montez",
        TextFamily::PlaywriteEs => "Playwrite ES",
    };
    let name = label(*family);
    let id = ui.scope_id().with(("properties", "font-family"));
    let response = ui.interact(rect, id, Sense::click());
    let popup_id = id.with("popup");
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    response.widget_info(|| {
        let mut info =
            egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), "Font style");
        info.current_text_value = Some(name.to_owned());
        info
    });
    ui.painter().rect(
        rect,
        8.,
        if open || response.hovered() {
            colors.active
        } else {
            colors.button
        },
        if open || response.has_focus() {
            Stroke::new(1., colors.active_border)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        name,
        FontId::proportional(12.),
        colors.text,
    );

    // Reuse the popup's native viewport placement and scroll its rows on a short
    // viewport. Its own memory ID keeps the existing canvas/shortcut gates intact.
    let max_height = (ui.ctx().content_rect().height() - 32.).clamp(32., 280.);
    let mut picked = false;
    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Popup::menu(&response)
        .id(popup_id)
        .width(rect.width())
        .frame(
            egui::Frame::popup(ui.style())
                .fill(colors.panel)
                .stroke(Stroke::new(1., colors.border))
                .corner_radius(8.)
                .inner_margin(4),
        )
        .show(|ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .show(ui, |ui| {
                    let width = rect.width() - 10.;
                    let visuals = &mut ui.visuals_mut().widgets;
                    for widget in [
                        &mut visuals.inactive,
                        &mut visuals.hovered,
                        &mut visuals.active,
                    ] {
                        widget.corner_radius = CornerRadius::same(8);
                        widget.fg_stroke.color = colors.text;
                    }
                    visuals.hovered.weak_bg_fill = colors.active;
                    visuals.active.weak_bg_fill = colors.active;
                    ui.visuals_mut().selection.bg_fill = colors.active;
                    ui.visuals_mut().selection.stroke = Stroke::new(1., colors.active_border);
                    for candidate in FAMILIES {
                        let row = egui::Button::selectable(
                            *family == candidate,
                            egui::RichText::new(label(candidate))
                                .size(12.)
                                .color(colors.text),
                        )
                        .corner_radius(8.);
                        if ui.add_sized(Vec2::new(width, 28.), row).clicked() {
                            *family = candidate;
                            picked = true;
                            ui.close();
                        }
                    }
                });
        });
    // Restore the trigger after choosing or cancelling with Escape, but
    // do not steal focus from an unrelated control clicked outside the menu.
    if (picked || (open && escape)) && !egui::Popup::is_id_open(ui.ctx(), popup_id) {
        response.request_focus();
    }
}

fn step(
    ui: &mut egui::Ui,
    rect: Rect,
    y: f32,
    colors: Palette,
    value: f32,
    id: &str,
    limits: (usize, usize),
) -> Option<usize> {
    let (min, max) = limits;
    let mut next = None;
    for (i, text) in [
        "−".to_owned(),
        (value.round() as usize).to_string(),
        "+".to_owned(),
    ]
    .into_iter()
    .enumerate()
    {
        let r = control_rect(rect, y, i, 3);
        if tile(ui, r, colors, false, (id, i), id) {
            // Corner scaling can produce fractional font sizes. Step toward the
            // next integer using the real value rather than its rounded display.
            // Integer table dimensions retain the same +/- one behavior.
            if i == 0 && value > min as f32 {
                next = Some((value.ceil() as usize - 1).max(min));
            }
            if i == 2 && value < max as f32 {
                next = Some((value.floor() as usize + 1).min(max));
            }
        }
        ui.painter().text(
            r.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(if i == 1 { 12. } else { 18. }),
            colors.text,
        );
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Fixed controls must fit or remain hidden; no overlap with bottom toolbar.
    #[test]
    fn contextual_panels_fit_forced_viewports() {
        for (width, height) in [(16., 16.), (800., 220.), (960., 600.), (500., 300.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height));
            let title = super::super::toolbar_layout(screen)[0];
            let anchor = Rect::from_center_size(screen.center(), Vec2::splat(20.));
            for (w, h) in [(252., 444.), (124., 60.)] {
                let r = floating_bounds(title, screen, anchor, w, h);
                if r == Rect::NOTHING {
                    continue;
                }
                assert!(
                    r.is_positive() && screen.contains_rect(r),
                    "{width}×{height}: {r:?}"
                );
                for bottom in super::super::bottom_panel_rects(screen) {
                    assert!(!r.intersects(bottom), "{r:?} overlaps {bottom:?}");
                }
            }
        }
    }

    /// Repeated presses at the original stepper coordinates must change the
    /// font size, even when the resulting text becomes wider or taller.
    #[test]
    fn font_size_stepper_stays_under_stationary_pointer() {
        use super::super::{DrawCraft, Icon};
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.));
        let mut app = DrawCraft::default();
        let mut scene = drawcraft_scene::Scene::default();
        let text = "The quick brown fox jumps over the lazy dog";
        let format = drawcraft_scene::style::TextFormat::default();
        let (w, h) = drawcraft_render::measure_styled_text(text, None, format);
        let object = scene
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
        let click = |pos: Pos2, pressed| {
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
        run(&mut app, vec![]);
        let center = Pos2::new(100. + w as f32 / 2., 200. + h as f32 / 2.);
        run(&mut app, click(center, true));
        run(&mut app, click(center, false));
        run(&mut app, vec![]);
        let selected = app.shape_canvas.selected_properties(screen).unwrap();
        assert_eq!(selected.id, object.id);
        let original = bounds(super::super::toolbar_layout(screen)[0], screen, selected);
        let row = original.top() + 49. + 39.;
        let plus = control_rect(original, row, 2, 3).center();
        let minus = control_rect(original, row, 0, 3).center();
        for offset in 1..=8 {
            run(&mut app, click(plus, true));
            run(&mut app, click(plus, false));
            run(&mut app, vec![]);
            assert_eq!(
                app.shape_canvas.document_scene().style(object.id).text.size,
                format.size + offset as f32,
                "stationary plus press {offset} missed its control"
            );
        }
        for offset in 1..=8 {
            run(&mut app, click(minus, true));
            run(&mut app, click(minus, false));
            run(&mut app, vec![]);
            assert_eq!(
                app.shape_canvas.document_scene().style(object.id).text.size,
                format.size + (8 - offset) as f32,
                "stationary minus press {offset} missed its control"
            );
        }
        app.shape_canvas.history_action(false);
        assert_eq!(
            app.shape_canvas.document_scene().style(object.id).text.size,
            format.size + 1.
        );
        app.shape_canvas.history_action(true);
        assert_eq!(
            app.shape_canvas.document_scene().style(object.id).text.size,
            format.size
        );
    }

    #[test]
    fn font_step_anchor_releases_on_pointer_exit_selection_and_view_changes() {
        let mut panel = PropertiesPanel::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.));
        let title = super::super::toolbar_layout(screen)[0];
        let view = View::from(screen);
        let selected = SelectedProperties {
            id: 1,
            kind: ShapeKind::Text,
            style: ObjectStyle::default(),
            table: None,
            anchor: Rect::from_min_size(Pos2::new(100., 200.), Vec2::new(180., 30.)),
        };
        let rect = bounds(title, screen, selected);
        let mut changed = selected;
        changed.anchor.max.x += 120.;
        let mut style = selected.style;
        style.text.size += 1.;
        let action = PropertyAction::Style(style);
        let pointer = Some(rect.center());
        // Both native font menus and the custom picker extend outside
        // the original panel. Preserve the pin until they are dismissed.
        let outside = Some(Pos2::new(10., 700.));
        panel.remember_font_step(selected, &action, view, rect, pointer);
        assert_eq!(
            panel.panel_bounds(title, view, Some(changed), outside, true),
            Some(rect)
        );
        panel.picker = Some(ColorPicker::new(false, rect, [0, 0, 0, 255]));
        assert_eq!(
            panel.panel_bounds(title, view, Some(changed), outside, false),
            Some(rect)
        );
        panel.close_picker();
        assert_eq!(
            panel.panel_bounds(title, view, Some(changed), outside, false),
            Some(bounds(title, screen, changed))
        );
        let mut moved_view = view;
        moved_view.camera.zoom = 2.;
        let mut resized_view = view;
        resized_view.screen.max.x -= 100.;
        let mut other = changed;
        other.id = 2;
        for (next_view, next_selected, next_pointer) in [
            (view, Some(changed), Some(Pos2::new(10., 700.))),
            (view, None, pointer),
            (view, Some(other), pointer),
            (moved_view, Some(changed), pointer),
            (resized_view, Some(changed), pointer),
        ] {
            panel.remember_font_step(selected, &action, view, rect, pointer);
            assert_eq!(
                panel.panel_bounds(title, view, Some(changed), pointer, false),
                Some(rect)
            );
            assert_eq!(
                panel.panel_bounds(title, next_view, next_selected, next_pointer, false),
                next_selected.map(|s| bounds(title, next_view.screen, s))
            );
            assert!(panel.font_step_anchor.is_none());
        }
    }

    #[test]
    fn stepper_reaches_fractional_font_limits_and_preserves_integer_steps() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let rect = Rect::from_min_size(Pos2::new(100., 100.), Vec2::new(252., 200.));
        for (value, limits, direction, expected) in [
            (8.4, (8, 128), 0, Some(8)),
            (127.6, (8, 128), 2, Some(128)),
            (8., (8, 128), 0, None),
            (128., (8, 128), 2, None),
            (20.4, (8, 128), 0, Some(20)),
            (20.6, (8, 128), 2, Some(21)),
            (3., (1, 50), 0, Some(2)),
            (3., (1, 50), 2, Some(4)),
        ] {
            let ctx = egui::Context::default();
            let pos = control_rect(rect, rect.top(), direction, 3).center();
            let run = |events| {
                let mut result = None;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        focused: true,
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        result = step(
                            ui,
                            rect,
                            rect.top(),
                            Palette::new(false),
                            value,
                            "test step",
                            limits,
                        );
                    },
                );
                output.textures_delta.clear();
                result
            };
            let click = |pressed| {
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
            run(vec![]);
            assert_eq!(run(click(true)), None);
            assert_eq!(run(click(false)), expected, "{value}, {direction}");
        }
    }

    /// Exercise the actual desktop frame: opening an owned popup after a
    /// step must not move the properties panel or dismiss Library.
    #[test]
    fn font_popup_keeps_step_anchor_and_library() {
        use super::super::{DrawCraft, Icon};
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1280., 800.));
        let mut app = DrawCraft::default();
        let mut scene = drawcraft_scene::Scene::default();
        let text = "The quick brown fox jumps over the lazy dog";
        let format = drawcraft_scene::style::TextFormat::default();
        let (w, h) = drawcraft_render::measure_styled_text(text, None, format);
        let object = scene
            .add_text(
                text.into(),
                drawcraft_scene::Rect::new(100., 200., 100. + w, 200. + h),
            )
            .unwrap();
        app.shape_canvas.open_document(scene).unwrap();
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
            out.shapes
        };
        let click = |pos: Pos2, pressed| {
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
        let center = Pos2::new(100. + w as f32 / 2., 200. + h as f32 / 2.);
        run(&mut app, vec![]);
        run(&mut app, click(center, true));
        run(&mut app, click(center, false));
        let title = super::super::toolbar_layout(screen)[0];
        let original = bounds(
            title,
            screen,
            app.shape_canvas.selected_properties(screen).unwrap(),
        );
        let plus = control_rect(original, original.top() + 88., 2, 3).center();
        for _ in 0..8 {
            run(&mut app, click(plus, true));
            run(&mut app, click(plus, false));
        }
        assert_eq!(
            app.shape_canvas.document_scene().style(object.id).text.size,
            format.size + 8.
        );
        assert_ne!(
            bounds(
                title,
                screen,
                app.shape_canvas.selected_properties(screen).unwrap()
            ),
            original
        );
        let selector = control_rect(original, original.top() + 127., 0, 1).center();
        run(&mut app, click(selector, true));
        run(&mut app, click(selector, false));
        let shapes = run(&mut app, vec![]);
        assert!(egui::Popup::is_any_open(&ctx));
        let row = shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Playwrite ES" => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("font row");
        assert!(!original.contains(row), "test must leave the panel");
        run(&mut app, vec![egui::Event::PointerMoved(row)]);
        assert_eq!(
            app.properties.font_step_anchor.map(|(_, _, r)| r),
            Some(original),
            "the open font popup must retain the original anchor"
        );
        // A click outside the popup must close just that popup, not Library.
        app.library.set_open(true);
        let blank = Pos2::new(20., 690.);
        run(&mut app, click(blank, true));
        assert!(
            app.library.open,
            "dismissing the font popup must not close Library"
        );
        run(&mut app, click(blank, false));
        assert!(!egui::Popup::is_any_open(&ctx));
        assert!(app.library.open);
        assert_eq!(
            app.shape_canvas.selected_properties(screen).unwrap().id,
            object.id
        );
    }

    #[test]
    fn font_selector_matches_tile_and_retains_native_popup_selection() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let rect = Rect::from_min_size(Pos2::new(100., 100.), Vec2::new(132., 32.));
        let palette = Palette::new(false);
        let mut family = TextFamily::Inter;
        let id = std::cell::Cell::new(egui::Id::NULL);
        let run = |family: &mut TextFamily, events: Vec<egui::Event>| {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    id.set(ui.scope_id().with(("properties", "font-family")));
                    font_family_selector(ui, rect, palette, family);
                },
            );
            out.textures_delta.clear();
            out.shapes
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
        let shapes = run(&mut family, vec![]);
        assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r)
            if r.rect == rect && r.fill == palette.button && r.corner_radius == CornerRadius::same(8))),
            "the selector must use the approved control geometry and palette");
        run(&mut family, click(rect.center(), true));
        run(&mut family, click(rect.center(), false));
        let shapes = run(&mut family, vec![]);
        assert!(egui::Popup::is_any_open(&ctx));
        let chewy = shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Chewy" => {
                    Some(t.visual_bounding_rect().center())
                }
                _ => None,
            })
            .expect("the native popup shows Chewy");
        run(&mut family, click(chewy, true));
        run(&mut family, click(chewy, false));
        run(&mut family, vec![]);
        assert_eq!(family, TextFamily::Chewy);
        assert!(!egui::Popup::is_any_open(&ctx));
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(id.get()),
            "selection restores trigger focus"
        );
        run(&mut family, click(rect.center(), true));
        run(&mut family, click(rect.center(), false));
        run(&mut family, vec![]);
        assert!(egui::Popup::is_any_open(&ctx));
        run(
            &mut family,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(!egui::Popup::is_any_open(&ctx));
        assert_eq!(family, TextFamily::Chewy);
        assert_ne!(id.get(), egui::Id::NULL);
        assert_eq!(
            ctx.memory(|m| m.focused()),
            Some(id.get()),
            "Escape returns focus to the trigger"
        );
    }

    /// The object-wide opacity rail must keep a held gesture render-only,
    /// including its initial pointer press, and emit one completed action.
    #[test]
    fn object_opacity_rail_previews_until_release() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let rect = Rect::from_min_size(Pos2::new(100., 100.), Vec2::new(252., 93.));
        let selected = SelectedProperties {
            id: 1,
            kind: ShapeKind::Image,
            style: ObjectStyle::default(),
            table: None,
            anchor: Rect::ZERO,
        };
        let mut panel = PropertiesPanel::default();
        let run = |panel: &mut PropertiesPanel, events: Vec<egui::Event>| {
            let mut action = None;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    action = panel.paint(ui, rect, Palette::new(false), selected);
                },
            );
            out.textures_delta.clear();
            action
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
        run(&mut panel, vec![]);
        run(&mut panel, vec![]);
        let start = Pos2::new(rect.right() - 120., rect.top() + 65.);
        let end = Pos2::new(rect.right() - 96., rect.top() + 65.);
        assert!(
            run(&mut panel, click(start, true)).is_none(),
            "press cannot create history"
        );
        assert!(
            run(&mut panel, vec![egui::Event::PointerMoved(end)]).is_none(),
            "drag cannot create history"
        );
        let (_, preview) = panel.preview_style(selected).expect("held opacity draft");
        assert!(preview.opacity < 100);
        match run(&mut panel, click(end, false)) {
            Some(PropertyAction::Style(style)) => assert_eq!(style.opacity, preview.opacity),
            _ => panic!("release must commit exactly once"),
        }
        assert!(panel.preview_style(selected).is_none());
    }

    /// A real held picker gesture changes visible object ink but not the scene;
    /// release creates one undo action through the usual property command.
    #[test]
    fn picker_drag_previews_selected_fill_and_commits_once() {
        use super::super::{DrawCraft, Icon};
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        let mut app = DrawCraft::default();
        let mut scene = drawcraft_scene::Scene::default();
        let object_bounds = drawcraft_scene::Rect::new(100., 150., 200., 250.);
        let object = scene
            .add_shape(ShapeKind::Rectangle, object_bounds)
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
            out.shapes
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
        let center = Pos2::new(150., 200.);
        run(&mut app, click(center, true));
        run(&mut app, click(center, false));
        app.properties.picker = Some(ColorPicker::new(
            true,
            Rect::from_min_size(Pos2::new(300., 80.), Vec2::splat(26.)),
            [255, 255, 255, 255],
        ));
        run(&mut app, vec![]);
        run(&mut app, vec![]);
        let selected = app.shape_canvas.selected_properties(screen).unwrap();
        let rect = bounds(super::super::toolbar_layout(screen)[0], screen, selected);
        let picker = app.properties.picker.as_ref().unwrap().bounds(rect, screen);
        let start = picker.min + Vec2::new(80., 135.);
        let end = picker.min + Vec2::new(160., 185.);
        run(&mut app, click(start, true));
        let shapes = run(&mut app, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(
            app.shape_canvas.document_scene(),
            &scene,
            "drag must remain render-only"
        );
        let (_, preview) = app
            .properties
            .preview_style(selected)
            .expect("active color draft");
        let fill = preview.fill.unwrap();
        let rgba = Color32::from_rgba_unmultiplied(fill[0], fill[1], fill[2], fill[3]);
        let ink = shapes.iter().position(|s| matches!(&s.shape, egui::Shape::Path(path)
            if path.fill == rgba && Rect::from_points(&path.points).contains(center)))
            .expect("selected rectangle must use the draft fill in the same input frame, before release");
        let panel_label = shapes
            .iter()
            .position(|s| {
                matches!(&s.shape, egui::Shape::Text(text)
            if text.galley.text() == "Properties")
            })
            .expect("properties label");
        assert!(
            ink < panel_label,
            "canvas ink must remain below the controls"
        );
        assert_eq!(app.shape_canvas.document_scene(), &scene);
        run(&mut app, click(end, false));
        assert_eq!(
            app.shape_canvas.document_scene().style(object.id).fill,
            Some(fill)
        );
        assert!(
            app.properties
                .preview_style(app.shape_canvas.selected_properties(screen).unwrap())
                .is_none()
        );
        let filled = app.shape_canvas.document_scene().clone();
        app.properties.close_picker();
        run(&mut app, vec![]);
        let selected = app.shape_canvas.selected_properties(screen).unwrap();
        let rect = bounds(super::super::toolbar_layout(screen)[0], screen, selected);
        // Rectangle has six ordinary rows followed by the two-row fill-pattern grid.
        let y = rect.top() + 49. + 6. * 39. + 88. + 16.;
        let start = Pos2::new(rect.right() - 120., y);
        let end = Pos2::new(rect.right() - 96., y);
        run(&mut app, click(start, true));
        let shapes = run(&mut app, vec![egui::Event::PointerMoved(end)]);
        let (_, preview) = app
            .properties
            .preview_style(selected)
            .expect("held opacity draft");
        assert!(preview.opacity < 100);
        let [r, g, b, a] = preview.background(1.).unwrap();
        let rgba = Color32::from_rgba_unmultiplied(r, g, b, a);
        assert!(
            shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Path(path)
            if path.fill == rgba && Rect::from_points(&path.points).contains(center))),
            "opacity must update selected ink in the same input frame"
        );
        assert_eq!(app.shape_canvas.document_scene(), &filled);
        run(&mut app, click(end, false));
        assert_eq!(
            app.shape_canvas.document_scene().style(object.id).opacity,
            preview.opacity
        );
        app.shape_canvas.history_action(false);
        assert_eq!(
            app.shape_canvas.document_scene(),
            &filled,
            "one undo restores opacity"
        );
        app.shape_canvas.history_action(false);
        assert_eq!(
            app.shape_canvas.document_scene(),
            &scene,
            "one undo must restore original empty fill"
        );
    }

    /// The documented single blank-canvas press dismisses both contextual
    /// panels without starting a drawing or changing the selected object's style.
    #[test]
    fn blank_canvas_press_dismisses_picker_and_selection() {
        use super::super::{DrawCraft, Icon};
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        let mut app = DrawCraft::default();
        let mut scene = drawcraft_scene::Scene::default();
        let object = scene
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(100., 150., 200., 250.),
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
        let click = |pos: Pos2, pressed: bool| {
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
        let pos = Pos2::new(150., 200.);
        run(&mut app, click(pos, true));
        run(&mut app, click(pos, false));
        assert_eq!(
            app.shape_canvas.selected_properties(screen).unwrap().id,
            object.id
        );
        app.properties.picker = Some(ColorPicker::new(
            false,
            Rect::from_min_size(Pos2::new(300., 80.), Vec2::splat(26.)),
            [0, 0, 0, 255],
        ));
        run(&mut app, click(Pos2::new(1150., 740.), true));
        assert!(!app.properties.picker_open());
        assert!(
            app.shape_canvas.selected_properties(screen).is_none(),
            "blank click must deselect immediately"
        );
        assert_eq!(app.shape_canvas.document_scene(), &scene);

        // The same blank click completes a valid HEX draft exactly once,
        // without leaving selection chrome or starting a canvas gesture.
        run(&mut app, click(Pos2::new(1150., 740.), false));
        run(&mut app, click(pos, true));
        run(&mut app, click(pos, false));
        app.properties.picker = Some(ColorPicker::new(
            false,
            Rect::from_min_size(Pos2::new(300., 80.), Vec2::splat(26.)),
            [0, 0, 0, 255],
        ));
        run(&mut app, vec![]);
        run(&mut app, vec![]);
        let selected = app.shape_canvas.selected_properties(screen).unwrap();
        let rect = bounds(super::super::toolbar_layout(screen)[0], screen, selected);
        let hex_pos = app
            .properties
            .picker
            .as_ref()
            .unwrap()
            .bounds(rect, screen)
            .min
            + Vec2::new(160., 72.);
        run(&mut app, click(hex_pos, true));
        run(&mut app, click(hex_pos, false));
        let command = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        run(
            &mut app,
            vec![
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: command,
                },
                egui::Event::Text("#00FF00".into()),
            ],
        );
        assert_eq!(
            app.shape_canvas.document_scene(),
            &scene,
            "typing remains a draft"
        );
        run(&mut app, click(Pos2::new(1150., 740.), true));
        assert!(!app.properties.picker_open());
        assert!(app.shape_canvas.selected_properties(screen).is_none());
        assert_eq!(
            app.shape_canvas.document_scene().style(object.id).stroke,
            Some([0, 255, 0, 255])
        );
        app.shape_canvas.history_action(false);
        assert_eq!(
            app.shape_canvas.document_scene(),
            &scene,
            "one undo restores the original style"
        );
    }

    /// Presets affect their own color target; a stroke preset cannot discard
    /// an unrelated fill picker draft, while a fill preset supersedes it.
    #[test]
    fn opposite_channel_preset_keeps_picker_open() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let rect = Rect::from_min_size(Pos2::new(100., 80.), Vec2::new(252., 444.));
        let mut picker = Some(ColorPicker::new(true, Rect::ZERO, [255, 255, 255, 255]));
        let run = |picker: &mut Option<ColorPicker>, events: Vec<egui::Event>| {
            let mut changed = (None, None);
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    changed.0 = swatches(ui, rect, 100., Palette::new(false), None, false, picker);
                    changed.1 = swatches(ui, rect, 139., Palette::new(false), None, true, picker);
                },
            );
            out.textures_delta.clear();
            changed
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
        let stroke = Pos2::new(rect.right() - 144. + 34. + 14.5, 116.);
        let fill = Pos2::new(stroke.x, 155.);
        run(&mut picker, vec![]);
        run(&mut picker, click(stroke, true));
        assert_eq!(
            run(&mut picker, click(stroke, false)).0,
            Some(Some([25, 113, 194, 255]))
        );
        assert!(
            picker.as_ref().is_some_and(|p| p.targets(true)),
            "stroke preset must retain fill picker"
        );
        run(&mut picker, click(fill, true));
        assert_eq!(
            run(&mut picker, click(fill, false)).1,
            Some(Some([191, 220, 255, 255]))
        );
        assert!(picker.is_none(), "same-target preset supersedes picker");
    }

    /// The custom picker is not an egui Popup; verify its own keyboard gate too.
    #[test]
    fn custom_picker_blocks_document_shortcut() {
        use super::super::DrawCraft;
        let ctx = egui::Context::default();
        let mut app = DrawCraft::default();
        let mut scene = drawcraft_scene::Scene::default();
        scene
            .add_shape(
                ShapeKind::Rectangle,
                drawcraft_scene::Rect::new(100., 100., 200., 200.),
            )
            .unwrap();
        app.shape_canvas.open_document(scene).unwrap();
        app.properties.picker = Some(ColorPicker::new(false, Rect::ZERO, [0, 0, 0, 255]));
        let event = egui::Event::Key {
            key: egui::Key::N,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                command: true,
                ctrl: true,
                ..Default::default()
            },
        };
        let mut out = ctx.run_ui(
            egui::RawInput {
                focused: true,
                events: vec![event],
                ..Default::default()
            },
            |ui| app.document_shortcuts(ui),
        );
        out.textures_delta.clear();
        assert!(app.modal.confirmation().is_none());
        assert!(!app.files.busy());
        assert!(app.properties.picker_open());
    }

    /// An explicit pattern selection that creates the first fill must not
    /// leave the previous unfilled object's white color draft active.
    #[test]
    fn fill_pattern_supersedes_open_empty_fill_picker() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1200., 800.));
        let rect = Rect::from_min_size(Pos2::new(500., 50.), Vec2::new(252., 444.));
        let mut properties = PropertiesPanel::default();
        let selected = SelectedProperties {
            id: 1,
            kind: ShapeKind::Rectangle,
            style: ObjectStyle::default(),
            table: None,
            anchor: rect,
        };
        properties.selected = Some(selected.id);
        properties.picker = Some(ColorPicker::new(
            true,
            Rect::from_min_size(
                Pos2::new(rect.right() - 42., rect.top() + 91.),
                Vec2::new(30., 26.),
            ),
            [255; 4],
        ));
        let frame = |properties: &mut PropertiesPanel, events| {
            let mut action = None;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| action = properties.paint(ui, rect, Palette::new(false), selected),
            );
            out.textures_delta.clear();
            action
        };
        frame(&mut properties, vec![]);
        assert!(properties.picker_open());
        // Six prior control rows, then the existing pattern label and first tile.
        let target = Pos2::new(rect.left() + 49., rect.top() + 49. + 6. * 39. + 20. + 15.);
        frame(
            &mut properties,
            vec![
                egui::Event::PointerMoved(target),
                egui::Event::PointerButton {
                    pos: target,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        let action = frame(
            &mut properties,
            vec![egui::Event::PointerButton {
                pos: target,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(
            matches!(action, Some(PropertyAction::Style(style)) if style.fill == Some([180,180,180,255]))
        );
        assert!(
            !properties.picker_open(),
            "the prior fill draft is now stale"
        );
    }

    /// Unselected property buttons need visible keyboard focus and a labeled
    /// activation event, not just a painted tile and hover tooltip.
    #[test]
    fn property_tile_keyboard_focus_and_label() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(80., 80.), Vec2::new(40., 32.));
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
                        ui.memory_mut(|m| {
                            m.request_focus(ui.scope_id().with(("properties", ("width", 0))))
                        });
                    }
                    activated = tile(ui, rect, palette, false, ("width", 0), "1 px stroke");
                },
            );
            let outlined = out.shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.rect==rect && r.stroke.color==palette.active_border && r.stroke.width>0.));
            let labeled = out.platform_output.events.iter().any(|event| {
                let info = event.widget_info();
                info.role == egui::Role::Button && info.label.as_deref() == Some("1 px stroke")
            });
            out.textures_delta.clear();
            (activated, outlined, labeled)
        };
        let (_, outlined, labeled) = frame(vec![], true);
        assert!(outlined, "focused tile needs a visible outline");
        assert!(labeled, "focused tile must report a labeled button");
        let (activated, _, labeled) = frame(
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            false,
        );
        assert!(activated && labeled);
    }

    #[test]
    fn native_color_and_opacity_widgets_fit_their_control_slots() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let panel = Rect::from_min_size(Pos2::new(400., 60.), Vec2::new(252., 444.));
        let input = egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            // Exercise the custom swatch and native opacity widget, including the widest displayed value.
            let color_slot = Rect::from_min_size(
                Pos2::new(panel.right() - 42., panel.top() + 52.),
                Vec2::new(30., 26.),
            );
            let color = [255, 0, 0, 255];
            for row in 0..2 {
                let color_slot = color_slot.translate(Vec2::new(0., row as f32 * 39.));
                // Each row uses its own stable custom swatch ID.
                let response = custom_color_button(
                    ui,
                    color_slot,
                    Palette::new(false),
                    color,
                    false,
                    if row == 0 { "stroke" } else { "fill" },
                );
                assert!(
                    color_slot.contains_rect(response.rect),
                    "{:?}",
                    response.rect
                );
            }
            let opacity_slot = control_rect(panel, panel.top() + 370., 0, 1);
            let mut opacity = 100;
            let response = opacity_slider(ui, opacity_slot, &mut opacity);
            assert!(
                opacity_slot.contains_rect(response.rect),
                "{:?}",
                response.rect
            );
        });
        // Headless layout checks intentionally skip uploading the font atlas.
        output.textures_delta.clear();
    }

    /// Check the rendered labels as well as the panel height, preserving the other controls.
    #[test]
    fn circle_panel_omits_corners_but_keeps_sloppiness() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        for kind in [ShapeKind::Circle, ShapeKind::Rectangle, ShapeKind::Triangle] {
            let ctx = egui::Context::default();
            let selected = SelectedProperties {
                id: 1,
                kind,
                style: Default::default(),
                table: None,
                anchor: Rect::from_min_size(Pos2::new(100., 80.), Vec2::new(180., 90.)),
            };
            let rect =
                Rect::from_min_size(Pos2::new(300., 60.), Vec2::new(252., full_height(kind)));
            let mut panel = PropertiesPanel::default();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    // A normal panel pass produces the same labels the desktop draws.
                    panel.paint(ui, rect, Palette::new(false), selected);
                },
            );
            let has_label = |label: &str| {
                output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label)
            })
            };
            assert_eq!(has_label("Corners"), kind != ShapeKind::Circle);
            assert!(has_label("Sloppiness") && has_label("Opacity"));
            // The test checks layout only; discard the unused font texture upload.
            output.textures_delta.clear();
        }
        assert_eq!(
            full_height(ShapeKind::Rectangle) - full_height(ShapeKind::Circle),
            39.
        );
    }

    #[test]
    fn floating_panel_tracks_selection_and_flips_at_window_edge() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1440., 900.));
        let title = Rect::from_min_size(Pos2::new(24., 24.), Vec2::new(252., 60.));
        let mut selected = SelectedProperties {
            id: 1,
            kind: ShapeKind::Rectangle,
            style: Default::default(),
            table: None,
            anchor: Rect::from_min_size(Pos2::new(500., 240.), Vec2::new(100., 100.)),
        };
        let first = bounds(title, screen, selected);
        assert!(first.left() > selected.anchor.right());
        selected.anchor = selected.anchor.translate(Vec2::new(100., 30.));
        let moved = bounds(title, screen, selected);
        assert_eq!(moved.min, first.min + Vec2::new(100., 30.));
        selected.anchor = selected.anchor.translate(Vec2::new(650., 0.));
        let flipped = bounds(title, screen, selected);
        assert!(flipped.right() < selected.anchor.left() && screen.contains_rect(flipped));
    }
}
