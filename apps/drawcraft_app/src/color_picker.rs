//! DrawCraft's native, theme-aware color picker, based on Design/Color Picker.figcraft.
//! All controls operate in screen points; the shared engine stores only straight RGBA.
use super::{Palette, panel};
use drawcraft_scene::ObjectStyle;
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

/// The current target and draft keep partially typed HEX and intermediate drags local.
pub(super) struct ColorPicker {
    fill: bool,
    anchor: Rect,
    hsv: [f32; 3],
    alpha: u8,
    hex: String,
    // Track actual typing separately from the committed RGB (including no-fill white).
    hex_dirty: bool,
    // Only an unfinished pointer gesture previews color; typed HEX stays local.
    preview_active: bool,
}

impl ColorPicker {
    /// Start with the object's actual straight RGBA, including fully transparent colors.
    pub(super) fn new(fill: bool, anchor: Rect, rgba: [u8; 4]) -> Self {
        Self {
            fill,
            anchor,
            hsv: rgb_to_hsv([rgba[0], rgba[1], rgba[2]]),
            alpha: rgba[3],
            hex: format_hex(rgba),
            hex_dirty: false,
            preview_active: false,
        }
    }

    /// Keep a single picker open, positioned beside whichever swatch opened it.
    pub(super) fn targets(&self, fill: bool) -> bool {
        self.fill == fill
    }

    /// Follow the actual swatch during property panel scrolling or repositioning.
    pub(super) fn set_anchor(&mut self, anchor: Rect) {
        self.anchor = anchor;
    }

    /// Use the exact painted geometry for pre-frame canvas hit exclusion.
    pub(super) fn bounds(&self, properties: Rect, screen: Rect) -> Rect {
        picker_bounds(properties, self.anchor, screen)
    }

    /// Complete a valid pending HEX edit on Enter or focus loss; cancel
    /// leaves the previous RGB untouched. Canvas dismissal shares this path.
    pub(super) fn finish_hex(&mut self, cancel: bool) -> bool {
        let mut committed = false;
        if self.hex_dirty
            && !cancel
            && let Some(rgb) = parse_hex(&self.hex)
        {
            self.hsv = rgb_to_hsv(rgb);
            committed = true;
        }
        self.hex = format_hex(self.rgba());
        self.hex_dirty = false;
        committed
    }

    /// Apply a completed color to its original target, including explicit white.
    pub(super) fn apply_choice(&self, style: &mut ObjectStyle) {
        if self.fill {
            style.fill = Some(self.rgba());
        } else {
            style.stroke = Some(self.rgba());
        }
    }

    /// Expose the current drag color for drawing and swatches, without a saved edit.
    pub(super) fn preview_choice(&self, style: &mut ObjectStyle) {
        if self.preview_active {
            self.apply_choice(style);
        }
    }

    /// Paint the approved compact panel and commit only completed input gestures.
    /// Return false when the close button, Escape or an outside click dismisses it.
    pub(super) fn paint(
        &mut self,
        ui: &egui::Ui,
        properties: Rect,
        colors: Palette,
        style: &mut ObjectStyle,
    ) -> bool {
        let bounds = self.bounds(properties, ui.ctx().content_rect());
        // At normal native minimum height the fixed design fits. If a
        // compositor forces less space, do not expose clipped controls.
        if !bounds.is_positive() {
            return false;
        }
        let mut keep = true;
        let mut commit = false;
        // Read completion/cancel before the native text widget can consume the keys.
        let (enter, escape) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        // A foreground area keeps the controls above the canvas and the property panel.
        egui::Area::new(Id::unique("drawcraft-color-picker"))
            .order(egui::Order::Foreground)
            .fixed_pos(bounds.min)
            .movable(false)
            .show(ui.ctx(), |ui| {
                let (r, _) = ui.allocate_exact_size(bounds.size(), Sense::hover());
                panel(ui.painter(), r, colors, 1.);
                let at = |x: f32, y: f32| r.min + Vec2::new(x, y);
                let width = r.width() - 28.;
                let title = if self.fill {
                    "Fill color"
                } else {
                    "Stroke color"
                };
                ui.painter().text(
                    at(14., 23.),
                    Align2::LEFT_CENTER,
                    title,
                    FontId::proportional(15.),
                    colors.text,
                );
                let close = Rect::from_min_size(at(r.width() - 42., 9.), Vec2::splat(28.));
                let close_response =
                    ui.interact(close, Id::unique("color-picker-close"), Sense::click());
                // A visible icon alone does not provide a keyboard focus
                // border or accessible close action.
                close_response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        ui.is_enabled(),
                        "Close color picker",
                    )
                });
                ui.painter().rect_filled(close, 8., colors.button);
                if close_response.has_focus() {
                    ui.painter().rect_stroke(
                        close,
                        8.,
                        Stroke::new(1., colors.active_border),
                        StrokeKind::Inside,
                    );
                }
                for sign in [-1., 1.] {
                    ui.painter().line_segment(
                        [
                            close.center() + Vec2::new(-5., -5. * sign),
                            close.center() + Vec2::new(5., 5. * sign),
                        ],
                        Stroke::new(1.5, colors.text),
                    );
                }
                keep &= !close_response.on_hover_text("Close color picker").clicked();
                ui.painter().line_segment(
                    [at(14., 43.), at(r.width() - 14., 43.)],
                    Stroke::new(1., colors.border),
                );

                // Keep the single HEX field editable; invalid or partial values don't alter the color.
                let preview = Rect::from_min_size(at(14., 55.), Vec2::splat(34.));
                ui.painter().text(
                    at(58., 72.),
                    Align2::LEFT_CENTER,
                    "HEX",
                    FontId::proportional(12.),
                    colors.secondary,
                );
                let hex_rect = Rect::from_min_size(at(100., 55.), Vec2::new(r.width() - 114., 34.));
                ui.painter().rect(
                    hex_rect,
                    8.,
                    colors.button,
                    Stroke::new(1., colors.border),
                    StrokeKind::Inside,
                );
                let edit = ui.put(
                    hex_rect.shrink2(Vec2::new(8., 2.)),
                    egui::TextEdit::singleline(&mut self.hex)
                        .id(Id::unique("color-picker-hex"))
                        .font(FontId::proportional(13.))
                        .text_color(colors.text)
                        .frame(egui::Frame::NONE)
                        .char_limit(7)
                        .hint_text("#RRGGBB"),
                );
                // Valid intermediate text is still a draft. Completing the field
                // creates one property edit; Escape or an invalid value preserves RGB.
                self.hex_dirty |= edit.changed();
                if edit.lost_focus() || (enter && edit.has_focus()) {
                    commit |= self.finish_hex(escape);
                }

                // Track pointer and keyboard movement through the same normalized control geometry.
                let sv = Rect::from_min_size(at(14., 101.), Vec2::new(width, 148.));
                let hue = Rect::from_min_size(at(14., 260.), Vec2::new(width, 14.));
                let opacity = Rect::from_min_size(at(14., 309.), Vec2::new(width, 16.));
                let (sv_pos, sv_commit) = control(
                    ui,
                    sv,
                    "color-saturation-value",
                    "Saturation and brightness",
                    [self.hsv[1], 1. - self.hsv[2]],
                    true,
                );
                let (hue_pos, hue_commit) =
                    control(ui, hue, "color-hue", "Hue", [self.hsv[0], 0.5], false);
                let (alpha_pos, alpha_commit) = control(
                    ui,
                    opacity,
                    "color-alpha",
                    "Color opacity",
                    [self.alpha as f32 / 255., 0.5],
                    false,
                );
                if let Some([s, v]) = sv_pos {
                    self.hsv[1] = s;
                    self.hsv[2] = 1. - v;
                    self.hex = format_hex(self.rgba());
                    self.hex_dirty = false;
                }
                if let Some([h, _]) = hue_pos {
                    self.hsv[0] = h;
                    self.hex = format_hex(self.rgba());
                    self.hex_dirty = false;
                }
                if let Some([a, _]) = alpha_pos {
                    self.alpha = (a * 255.).round() as u8;
                }

                commit |= sv_commit || hue_commit || alpha_commit;
                // The selected object receives this temporary color while held;
                // the existing completed action still owns the sole undo step.
                self.preview_active =
                    (sv_pos.is_some() || hue_pos.is_some() || alpha_pos.is_some())
                        && !commit
                        && !escape;

                // Render lightweight colored meshes instead of repeatedly generating raster textures.
                gradient(ui, sv, 8., 16, 16, |x, y| opaque([self.hsv[0], x, 1. - y]));
                gradient(ui, hue, 7., 12, 2, |x, _| opaque([x, 1., 1.]));
                checkerboard(ui, opacity, colors);
                let [rr, gg, bb, _] = self.rgba();
                gradient(ui, opacity, 0., 1, 1, |x, _| {
                    Color32::from_rgba_unmultiplied(rr, gg, bb, (255. * x).round() as u8)
                });
                marker(
                    ui,
                    sv.left_top()
                        + Vec2::new(self.hsv[1] * sv.width(), (1. - self.hsv[2]) * sv.height()),
                    7.,
                    opaque(self.hsv),
                );
                marker(
                    ui,
                    Pos2::new(hue.left() + self.hsv[0] * hue.width(), hue.center().y),
                    9.,
                    opaque([self.hsv[0], 1., 1.]),
                );
                marker(
                    ui,
                    Pos2::new(
                        opacity.left() + self.alpha as f32 / 255. * opacity.width(),
                        opacity.center().y,
                    ),
                    10.,
                    opaque(self.hsv),
                );
                ui.painter().text(
                    at(14., 295.),
                    Align2::LEFT_CENTER,
                    "Opacity",
                    FontId::proportional(12.),
                    colors.text,
                );
                ui.painter().text(
                    at(r.width() - 14., 295.),
                    Align2::RIGHT_CENTER,
                    format!("{}%", (self.alpha as f32 * 100. / 255.).round() as u32),
                    FontId::proportional(12.),
                    colors.text,
                );
                checkerboard(ui, preview, colors);
                ui.painter().rect(
                    preview,
                    CornerRadius::same(8),
                    rgba_color(self.rgba()),
                    Stroke::new(1., colors.border),
                    StrokeKind::Inside,
                );
            });

        // Outside presses dismiss the picker without reaching a drawing underneath it.
        let outside = ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !bounds.contains(p) && !properties.contains(p))
        });
        keep &= !outside && !escape;
        // One completed drag or valid HEX edit uses the same engine style/history command.
        if commit {
            // A white preview is not an applied white fill: None and Some(white)
            // differ. Apply the completed choice; the shared style equality check
            // in properties/history already rejects actual no-op edits.
            self.apply_choice(style);
        }
        keep
    }

    /// Preserve RGB even at zero alpha, unlike a premultiplied display color.
    fn rgba(&self) -> [u8; 4] {
        let [r, g, b] = hsv_to_rgb(self.hsv);
        [r, g, b, self.alpha]
    }
}

/// Prefer the reference's 16-point gap and align to the active swatch, then flip/clamp.
fn picker_bounds(properties: Rect, anchor: Rect, screen: Rect) -> Rect {
    let safe = screen.shrink(8.);
    let width = 262.;
    let height = 341.;
    // The fixed HEX/gradient/opacity rows require their actual panel extent.
    // Do not manufacture a tiny or offscreen rectangle for these controls.
    if safe.width() < width || safe.height() < height {
        return Rect::NOTHING;
    }
    let right = properties.right() + 16.;
    let left = properties.left() - 16. - width;
    let y = anchor.top().clamp(safe.top(), safe.bottom() - height);
    let (x, y) = if right + width <= safe.right() {
        (right, y)
    } else if left >= safe.left() {
        (left, y)
    } else {
        // Try a nonoverlapping vertical placement before the existing
        // foreground overlap fallback on an unusually narrow screen.
        let x = (anchor.center().x - width / 2.).clamp(safe.left(), safe.right() - width);
        if properties.bottom() + 16. + height <= safe.bottom() {
            (x, properties.bottom() + 16.)
        } else if properties.top() - 16. - height >= safe.top() {
            (x, properties.top() - 16. - height)
        } else {
            (safe.right() - width, y)
        }
    };
    Rect::from_min_size(Pos2::new(x, y), Vec2::new(width, height))
}

/// Normalize a pointer drag and support arrows when a control has keyboard focus.
/// Changes are committed on release, a click or a keyboard step.
fn control(
    ui: &egui::Ui,
    r: Rect,
    id: &str,
    hint: &str,
    current: [f32; 2],
    vertical: bool,
) -> (Option<[f32; 2]>, bool) {
    let response = ui
        .interact(r, Id::unique(id), Sense::click_and_drag())
        .on_hover_text(hint);
    // These native hit areas already accept arrow keys. Give them labeled
    // slider semantics and an outer focus border which the later gradient
    // mesh cannot cover. The two-dimensional SV control reports both axes.
    response.widget_info(|| {
        let label = if vertical {
            format!("{hint}: brightness {}%", ((1. - current[1]) * 100.).round())
        } else {
            hint.to_owned()
        };
        egui::WidgetInfo::slider(ui.is_enabled(), f64::from(current[0] * 100.), label)
    });
    if response.has_focus() {
        ui.painter().rect_stroke(
            r,
            0.,
            Stroke::new(1., ui.visuals().selection.stroke.color),
            StrokeKind::Outside,
        );
    }
    let mut next = None;
    let mut commit = response.drag_stopped() || response.clicked();
    if (response.dragged() || response.is_pointer_button_down_on() || response.clicked())
        && let Some(p) = response.interact_pointer_pos()
    {
        next = Some([
            ((p.x - r.left()) / r.width()).clamp(0., 1.),
            if vertical {
                ((p.y - r.top()) / r.height()).clamp(0., 1.)
            } else {
                current[1]
            },
        ]);
    }
    if response.clicked() || response.drag_started() {
        response.request_focus();
    }
    if response.has_focus() {
        let (dx, dy) = ui.input_mut(|i| {
            let mut dx = 0.;
            let mut dy = 0.;
            for (key, delta) in [(egui::Key::ArrowLeft, -0.01), (egui::Key::ArrowRight, 0.01)] {
                if i.consume_key(egui::Modifiers::NONE, key) {
                    dx += delta;
                }
            }
            if vertical {
                for (key, delta) in [(egui::Key::ArrowUp, -0.01), (egui::Key::ArrowDown, 0.01)] {
                    if i.consume_key(egui::Modifiers::NONE, key) {
                        dy += delta;
                    }
                }
            }
            (dx, dy)
        });
        if dx != 0. || dy != 0. {
            next = Some([
                (current[0] + dx).clamp(0., 1.),
                (current[1] + dy).clamp(0., 1.),
            ]);
            commit = true;
        }
    }
    (next, commit)
}

/// A small vertex grid produces smooth gradients with rounded row ends and no texture upload.
fn gradient(
    ui: &egui::Ui,
    r: Rect,
    radius: f32,
    columns: usize,
    rows: usize,
    color: impl Fn(f32, f32) -> Color32,
) {
    // Uniform rows alone can turn the entire rounded hue cap into a
    // single diagonal. Add a few samples only in each existing corner,
    // keeping the lightweight vector mesh and approved radius.
    let mut positions = (0..=rows)
        .map(|j| j as f32 / rows as f32 * r.height())
        .collect::<Vec<_>>();
    if radius > 0. {
        for step in 1..=6 {
            let y = radius * step as f32 / 6.;
            positions.extend([y, r.height() - y]);
        }
        positions.sort_by(f32::total_cmp);
        positions.dedup_by(|a, b| (*a - *b).abs() < 0.001);
    }
    let mut mesh = egui::Mesh::default();
    for &py in &positions {
        let y = py / r.height();
        let dist = py.min(r.height() - py);
        let inset = if dist < radius {
            radius - (radius * radius - (radius - dist).powi(2)).max(0.).sqrt()
        } else {
            0.
        };
        for i in 0..=columns {
            let x = i as f32 / columns as f32;
            let px = inset + x * (r.width() - 2. * inset);
            // The pointer maps against the full rectangle, not the shortened
            // rounded row. Sample the same coordinate so marker and color agree.
            mesh.colored_vertex(r.min + Vec2::new(px, py), color(px / r.width(), y));
        }
    }
    for j in 0..positions.len() - 1 {
        for i in 0..columns {
            let a = (j * (columns + 1) + i) as u32;
            let b = a + columns as u32 + 1;
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// Show transparency against alternating theme-neutral squares.
fn checkerboard(ui: &egui::Ui, r: Rect, colors: Palette) {
    ui.painter().rect_filled(r, 0., colors.panel);
    let nx = (r.width() / 8.).ceil() as usize;
    let ny = (r.height() / 8.).ceil() as usize;
    // The squares share one color and texture: batch their exact clipped
    // rectangles instead of submitting a separate paint shape per tile.
    let mut mesh = egui::Mesh::default();
    for y in 0..ny {
        for x in 0..nx {
            if (x + y).is_multiple_of(2) {
                let tile = Rect::from_min_size(
                    r.min + Vec2::new(x as f32 * 8., y as f32 * 8.),
                    Vec2::splat(8.),
                );
                mesh.add_colored_rect(tile.intersect(r), colors.border);
            }
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}

/// A white outline makes the selected position visible even on a dark gradient.
fn marker(ui: &egui::Ui, p: Pos2, radius: f32, color: Color32) {
    ui.painter()
        .circle(p, radius, color, Stroke::new(1.5, Color32::WHITE));
}

/// Convert the straight sRGB channels to a conventional HSV color square.
fn rgb_to_hsv(rgb: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(|v| v as f32 / 255.);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d == 0. {
        0.
    } else if max == r {
        ((g - b) / d).rem_euclid(6.)
    } else if max == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    [h / 6., if max == 0. { 0. } else { d / max }, max]
}

/// Inverse HSV conversion uses straight bytes, keeping alpha independent.
fn hsv_to_rgb([h, s, v]: [f32; 3]) -> [u8; 3] {
    let h = h.rem_euclid(1.) * 6.;
    let c = v * s;
    let x = c * (1. - (h.rem_euclid(2.) - 1.).abs());
    let rgb = match h as u8 {
        0 => [c, x, 0.],
        1 => [x, c, 0.],
        2 => [0., c, x],
        3 => [0., x, c],
        4 => [x, 0., c],
        _ => [c, 0., x],
    };
    rgb.map(|n| ((n + v - c) * 255.).round() as u8)
}
/// Parse exactly six hexadecimal RGB digits; opacity is controlled separately.
fn parse_hex(input: &str) -> Option<[u8; 3]> {
    let input = input.strip_prefix('#').unwrap_or(input);
    if input.len() != 6 || !input.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    Some([
        u8::from_str_radix(&input[0..2], 16).ok()?,
        u8::from_str_radix(&input[2..4], 16).ok()?,
        u8::from_str_radix(&input[4..6], 16).ok()?,
    ])
}
/// Display the canonical six-digit field from the approved design.
fn format_hex([r, g, b, _]: [u8; 4]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}
/// Premultiply only for display, not for the scene's saved channels.
fn rgba_color([r, g, b, a]: [u8; 4]) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}
/// Render an opaque HSV color for the gradient and handle.
fn opaque(hsv: [f32; 3]) -> Color32 {
    let [r, g, b] = hsv_to_rgb(hsv);
    Color32::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Typing a complete HEX value is a draft until Enter/blur; Escape discards it.
    #[test]
    fn hex_edit_requires_completion() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100., 600.));
        let panel = Rect::from_min_size(Pos2::new(40., 80.), Vec2::new(252., 420.));
        let anchor = Rect::from_min_size(panel.min + Vec2::new(210., 52.), Vec2::new(30., 26.));
        let position = picker_bounds(panel, anchor, screen).min + Vec2::new(160., 72.);
        let original = [255, 0, 0, 255];
        let mut picker = ColorPicker::new(false, anchor, original);
        let mut style = ObjectStyle {
            stroke: Some(original),
            ..Default::default()
        };
        let command = egui::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        let key = |key, modifiers| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        };
        let click = |pressed| egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events, _modifiers| {
            let mut keep = true;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    keep = picker.paint(ui, panel, Palette::new(false), &mut style);
                },
            );
            out.textures_delta.clear();
            (style.stroke, keep, picker.hex.clone())
        };
        frame(vec![], egui::Modifiers::NONE);
        frame(vec![], egui::Modifiers::NONE);
        frame(
            vec![egui::Event::PointerMoved(position), click(true)],
            egui::Modifiers::NONE,
        );
        frame(vec![click(false)], egui::Modifiers::NONE);
        let typed = frame(
            vec![
                key(egui::Key::A, command),
                egui::Event::Paste("#00FF00".into()),
            ],
            command,
        );
        assert_eq!(typed.2, "#00FF00");
        assert_eq!(
            typed.0,
            Some(original),
            "typing is not a completed property edit"
        );
        let accepted = frame(
            vec![key(egui::Key::Enter, egui::Modifiers::NONE)],
            egui::Modifiers::NONE,
        );
        assert_eq!(accepted.0, Some([0, 255, 0, 255]));
        // Re-focus, type a second valid color, then cancel instead of committing it.
        frame(
            vec![egui::Event::PointerMoved(position), click(true)],
            egui::Modifiers::NONE,
        );
        frame(vec![click(false)], egui::Modifiers::NONE);
        let typed = frame(
            vec![
                key(egui::Key::A, command),
                egui::Event::Paste("#0000FF".into()),
            ],
            command,
        );
        assert_eq!(typed.2, "#0000FF");
        assert_eq!(typed.0, Some([0, 255, 0, 255]));
        let canceled = frame(
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
            egui::Modifiers::NONE,
        );
        assert_eq!(canceled.0, Some([0, 255, 0, 255]));
        assert!(!canceled.1);
    }

    /// The rounded hue bar must sample its circular corner rather than draw
    /// one diagonal edge, and colored vertices must use the pointer's real x.
    #[test]
    fn rounded_gradient_samples_corner_and_control_coordinates() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(20., 20.), Vec2::new(234., 14.));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            gradient(ui, rect, 7., 12, 2, |x, _| {
                Color32::from_rgb((x * 255.).round() as u8, 0, 0)
            });
        });
        let vertices = out.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Mesh(mesh) if mesh.vertices.iter().any(|v| v.pos == rect.center()) => {
                Some(&mesh.vertices)
            }
            _ => None,
        });
        let corner = vertices
            .and_then(|vertices| {
                vertices
                    .iter()
                    .filter(|v| (v.pos.y - (rect.top() + 3.5)).abs() < 0.001)
                    .min_by(|a, b| a.pos.x.total_cmp(&b.pos.x))
            })
            .copied();
        out.textures_delta.clear();
        let corner = corner.expect("rounded corner needs intermediate mesh rows");
        let expected_inset = 7. - (49_f32 - 3.5_f32.powi(2)).sqrt();
        assert!((corner.pos.x - rect.left() - expected_inset).abs() < 0.01);
        assert_eq!(
            corner.color.r(),
            (expected_inset / rect.width() * 255.).round() as u8
        );
    }

    /// A clipped checkerboard retains the exact theme colors and tile extents.
    #[test]
    fn checkerboard_batches_square_tiles() {
        let ctx = egui::Context::default();
        let rect = Rect::from_min_size(Pos2::new(20., 20.), Vec2::new(234., 16.));
        let colors = Palette::new(false);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            checkerboard(ui, rect, colors)
        });
        // This headless test inspects geometry, not the font texture upload.
        out.textures_delta.clear();
        let mut rectangles = 0;
        let mut meshes = 0;
        for shape in &out.shapes {
            match &shape.shape {
                egui::Shape::Rect(r) if r.fill == colors.border && rect.contains_rect(r.rect) => {
                    rectangles += 1
                }
                egui::Shape::Mesh(mesh)
                    if mesh.vertices.iter().any(|v| v.color == colors.border) =>
                {
                    meshes += 1;
                    assert_eq!(mesh.vertices.len(), 120);
                    assert_eq!(mesh.indices.len(), 180);
                    assert!(
                        mesh.vertices
                            .iter()
                            .all(|v| rect.contains(v.pos) && v.color == colors.border)
                    );
                    assert!(mesh.vertices.iter().any(|v| v.pos.x == rect.right()));
                }
                _ => {}
            }
        }
        assert_eq!(
            (rectangles, meshes),
            (0, 1),
            "checkerboard emitted {rectangles} individual tiles and {meshes} meshes"
        );
    }

    /// Exact RGB round trips and valid HEX, including fully transparent stored colors.
    #[test]
    fn color_values_round_trip() {
        for rgb in [
            [172, 163, 235],
            [0, 0, 0],
            [255, 255, 255],
            [0, 255, 47],
            [255, 1, 0],
            [17, 80, 240],
        ] {
            assert_eq!(hsv_to_rgb(rgb_to_hsv(rgb)), rgb);
            let [r, g, b] = rgb;
            let picker = ColorPicker::new(false, Rect::NOTHING, [r, g, b, 0]);
            assert_eq!(picker.rgba(), [r, g, b, 0]);
            assert_eq!(parse_hex(&picker.hex), Some(rgb));
        }
        assert_eq!(parse_hex("#F"), None);
        assert_eq!(parse_hex("zzzzzz"), None);
        assert_eq!(parse_hex("ééé"), None);
    }
    /// Exercise the original floating widget: hue, opacity and dismissal commit on release.
    #[test]
    fn pointer_controls_commit_selected_color() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100., 600.));
        let panel = Rect::from_min_size(Pos2::new(40., 80.), Vec2::new(252., 420.));
        let anchor = Rect::from_min_size(panel.min + Vec2::new(210., 52.), Vec2::new(30., 26.));
        let bounds = picker_bounds(panel, anchor, screen);
        let mut picker = ColorPicker::new(false, anchor, [255, 0, 0, 255]);
        let mut style = ObjectStyle {
            stroke: Some([255, 0, 0, 255]),
            ..Default::default()
        };
        let hue = bounds.min + Vec2::new(14. + 234. / 3., 267.);
        let alpha = bounds.min + Vec2::new(14. + 234. / 2., 317.);
        let outside = Pos2::new(1000., 500.);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        // A warm-up pass lets egui register the foreground area before hit-testing events.
        for (events, expected, keep) in [
            (vec![], [255, 0, 0, 255], true),
            (vec![], [255, 0, 0, 255], true),
            (
                vec![egui::Event::PointerMoved(hue), press(hue, true)],
                [255, 0, 0, 255],
                true,
            ),
            (vec![press(hue, false)], [0, 255, 0, 255], true),
            (
                vec![egui::Event::PointerMoved(alpha), press(alpha, true)],
                [0, 255, 0, 255],
                true,
            ),
            (vec![press(alpha, false)], [0, 255, 0, 128], true),
            (
                vec![egui::Event::PointerMoved(outside), press(outside, true)],
                [0, 255, 0, 128],
                false,
            ),
        ] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    assert_eq!(
                        picker.paint(ui, panel, Palette::new(false), &mut style),
                        keep
                    );
                },
            );
            output.textures_delta.clear();
            assert_eq!(style.stroke, Some(expected));
            assert!(style.fill.is_none());
        }
    }

    /// The reference spacing is retained when the panel fits and flips at a right edge.
    /// If the compositor forces an impossible surface, the fixed picker must
    /// not lay out negative controls or permanently clip the opacity row.
    #[test]
    fn picker_never_exceeds_forced_tiny_viewport() {
        for (width, height) in [(800., 320.), (16., 16.), (480., 500.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height));
            let panel = Rect::from_min_size(Pos2::new(12., 96.), Vec2::new(252., 250.));
            let anchor = Rect::from_min_size(panel.min + Vec2::new(210., 52.), Vec2::new(30., 26.));
            let r = picker_bounds(panel, anchor, screen);
            assert!(
                r == Rect::NOTHING || (r.is_positive() && screen.contains_rect(r)),
                "{width}×{height}: {r:?}"
            );
        }
    }

    #[test]
    fn popup_stays_in_view() {
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100., 600.));
        for x in [40., 800.] {
            let panel = Rect::from_min_size(Pos2::new(x, 80.), Vec2::new(252., 420.));
            let anchor = Rect::from_min_size(panel.min + Vec2::new(210., 52.), Vec2::new(30., 26.));
            let r = picker_bounds(panel, anchor, screen);
            assert!(screen.contains_rect(r));
            assert_eq!(r.width(), 262.);
            if x == 40. {
                assert_eq!(r.left() - panel.right(), 16.);
            } else {
                assert_eq!(panel.left() - r.right(), 16.);
            }
        }
    }
}

#[cfg(test)]
mod stability_color_tests {
    use super::*;

    /// The initial white preview for an absent fill is not an applied white fill.
    #[test]
    fn explicit_white_on_unfilled_shape_commits() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1100., 600.));
        let panel = Rect::from_min_size(Pos2::new(40., 80.), Vec2::new(252., 420.));
        let anchor = Rect::from_min_size(panel.min + Vec2::new(210., 52.), Vec2::new(30., 26.));
        let bounds = picker_bounds(panel, anchor, screen);
        let mut picker = ColorPicker::new(true, anchor, [255, 255, 255, 255]);
        let mut style = ObjectStyle::default();
        // Use the white corner of the saturation/value control.
        let pos = bounds.min + Vec2::new(14.01, 101.01);
        let mut frame = |events| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ui| {
                    picker.paint(ui, panel, Palette::new(false), &mut style);
                },
            );
            output.textures_delta.clear();
        };
        frame(vec![]);
        frame(vec![]);
        for pressed in [true, false] {
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert_eq!(style.fill, Some([255, 255, 255, 255]));
    }
}
