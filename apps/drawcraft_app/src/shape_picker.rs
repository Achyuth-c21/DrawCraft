//! UI-only shape menu for choosing a shape without expanding the existing toolbar.

use super::{GAP, Icon, PAD, Palette, paint_icon, panel};
use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Rect, Sense, StrokeKind, Vec2};

/// The three available shapes share one slot; the popup omits the shape already shown.
const SHAPES: [(Icon, &str); 3] = [
    (Icon::Rectangle, "Rectangle"),
    (Icon::Triangle, "Triangle"),
    (Icon::Circle, "Circle"),
];
// Reduce the menu width to fit its icon and longest label, without extra empty space.
const MENU_WIDTH: f32 = 128.;
const ROW_HEIGHT: f32 = 36.;

/// Remember the shape shown in the existing toolbar slot and whether its popup is open.
pub(super) struct ShapePicker {
    // Remember the displayed icon separately from the active Select or drawing tool.
    pub(super) chosen: Icon,
    // Track hover continuity while moving from the toolbar into the popup.
    open: bool,
    // Explicit keyboard or touch activation keeps the popup open without hover.
    explicit_open: bool,
    // Geometry computed once before canvas input; show paints only this menu.
    menu: Option<Rect>,
}

impl Default for ShapePicker {
    fn default() -> Self {
        Self {
            // Preserve the original Rectangle toolbar slot when the app starts.
            chosen: Icon::Rectangle,
            // Do not display the menu until hover or explicit activation.
            open: false,
            explicit_open: false,
            menu: None,
        }
    }
}

/// Identify tools that share the original Rectangle slot, not additional toolbar positions.
pub(super) fn is_shape(icon: Icon) -> bool {
    SHAPES.iter().any(|(candidate, _)| *candidate == icon)
}

/// Offer only the other shapes because the current shape already has a toolbar button.
/// Filtering before positioning the rows keeps the popup compact and leaves no empty row.
fn alternative_shapes(chosen: Icon) -> impl Iterator<Item = (Icon, &'static str)> {
    SHAPES.into_iter().filter(move |(icon, _)| *icon != chosen)
}

/// Label the slot with the currently chosen shape without changing existing shortcut behavior.
pub(super) fn shape_name(icon: Icon) -> &'static str {
    SHAPES
        .iter()
        .find(|(candidate, _)| *candidate == icon)
        .map_or("Rectangle", |(_, name)| *name)
}

impl ShapePicker {
    /// Dismiss the popup and release its occupied region together.
    pub(super) fn close(&mut self) {
        self.open = false;
        self.explicit_open = false;
        self.menu = None;
    }

    /// Compute the visible popup area before canvas events are handled.
    pub(super) fn occupied_rect(
        &mut self,
        ui: &egui::Ui,
        anchor: Rect,
        toolbar: Rect,
    ) -> Option<Rect> {
        let screen = ui.max_rect();
        // The approved label/icon rows need their full width. A compositor
        // can force a tiny viewport, but clipping controls is not a usable menu.
        if screen.width() < MENU_WIDTH {
            self.close();
            return None;
        }
        let width = MENU_WIDTH;
        let x = anchor
            .left()
            .clamp(screen.left(), (screen.right() - width).max(screen.left()));
        // Size the popup from its visible alternatives so the current shape takes no space.
        let row_count = alternative_shapes(self.chosen).count() as f32;
        let menu = Rect::from_min_size(
            Pos2::new(x, toolbar.bottom() + GAP),
            Vec2::new(
                width,
                2. * PAD + row_count * ROW_HEIGHT + (row_count - 1.).max(0.) * GAP,
            ),
        );
        // Keep the popup within the actual viewport and out of the separate
        // bottom toolbar. Normal-size windows retain the existing geometry.
        if !screen.contains_rect(menu)
            || super::bottom_panel_rects(screen)
                .iter()
                .any(|r| r.is_positive() && r.intersects(menu))
        {
            self.close();
            return None;
        }
        // The diagonal route to a wider menu also needs a bridge. Include it
        // in canvas hit exclusion without changing the visible menu geometry.
        let bridge = Rect::from_min_max(
            Pos2::new(anchor.left().min(menu.left()), anchor.bottom()),
            Pos2::new(anchor.right().max(menu.right()), menu.top()),
        );
        let slot = ui.scope_id().with("shape-slot");
        // A touchscreen loses its hover position as soon as a finger lifts.
        // Latch the same menu on a touch of its slot; the next touch can pick
        // a row, and the existing outside-press/Escape dismissal still applies.
        if ui.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event, egui::Event::Touch { phase: egui::TouchPhase::Start, pos, .. }
                        if anchor.contains(*pos)
                )
            })
        }) {
            self.explicit_open = true;
        }
        if ui.input(|i| {
            i.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Touch {
                        phase: egui::TouchPhase::Cancel,
                        ..
                    }
                )
            })
        }) {
            self.close();
            return None;
        }
        if ui.memory(|m| m.has_focus(slot))
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown))
        {
            // Keep the existing hover design: Down from the focused slot opens
            // the alternatives and focuses the first row without a new button.
            self.explicit_open = true;
            if let Some((icon, _)) = alternative_shapes(self.chosen).next() {
                ui.memory_mut(|m| m.request_focus(ui.scope_id().with(("shape-picker", icon))));
            }
        }
        if self.explicit_open
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.close();
            ui.memory_mut(|m| m.request_focus(slot));
            return None;
        }
        if self.explicit_open
            && ui.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !anchor.contains(p) && !menu.contains(p) && !bridge.contains(p)
                    })
            })
        {
            self.close();
        }
        let hover = ui.input(|i| i.pointer.hover_pos());
        self.open = self.explicit_open
            || hover.is_some_and(|point| {
                anchor.contains(point)
                    || (self.open && (menu.contains(point) || bridge.contains(point)))
            });
        self.menu = self.open.then_some(menu);
        // Cache the actual menu for painting; occupy the bridge only while open.
        self.menu.map(|menu| menu.union(bridge))
    }

    /// Paint the same popup for hover, keyboard or touch and close on selection.
    pub(super) fn show(&mut self, ui: &mut egui::Ui, colors: Palette) -> Option<Icon> {
        // Paint the exact menu already calculated for this frame's input exclusion.
        let menu = self.menu?;
        let width = menu.width();
        let alternatives = alternative_shapes(self.chosen);
        // Use the existing palette and floating-panel style; no toolbar position or size changes.
        let painter = ui.painter().clone();
        panel(&painter, menu, colors, 1.);
        // Enumerate the filtered choices so both rows occupy consecutive positions.
        for (index, (icon, label)) in alternatives.enumerate() {
            let row = Rect::from_min_size(
                menu.min + Vec2::new(PAD, PAD + index as f32 * (ROW_HEIGHT + GAP)),
                Vec2::new(width - 2. * PAD, ROW_HEIGHT),
            );
            let response = ui.interact(
                row,
                ui.scope_id().with(("shape-picker", icon)),
                Sense::click(),
            );
            // The row's painted label is also its accessible control name.
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label)
            });
            let fill = if response.hovered() {
                colors.active
            } else {
                colors.button
            };
            painter.rect(
                row,
                CornerRadius::same(8),
                fill,
                if response.has_focus() {
                    egui::Stroke::new(1., colors.active_border)
                } else {
                    egui::Stroke::NONE
                },
                StrokeKind::Inside,
            );
            paint_icon(
                &painter,
                Pos2::new(row.left() + 20., row.center().y),
                icon,
                0.85,
                colors.text,
            );
            painter.text(
                Pos2::new(row.left() + 38., row.center().y),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.),
                colors.text,
            );
            if response.clicked() {
                // Choosing a shape switches tools; only a subsequent canvas drag creates an object.
                self.chosen = icon;
                // Return explicit navigation focus to the stable slot after choosing.
                if self.explicit_open {
                    ui.memory_mut(|m| m.request_focus(ui.scope_id().with("shape-slot")));
                }
                self.close();
                return Some(icon);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The picker adds precisely the three requested shapes, sharing one toolbar slot.
    #[test]
    fn only_requested_shapes_share_slot() {
        assert_eq!(
            SHAPES.map(|(_, label)| label),
            ["Rectangle", "Triangle", "Circle"]
        );
        assert!(is_shape(Icon::Circle));
        assert!(!is_shape(Icon::Arrow));
    }

    /// Each displayed shape is absent from its own popup while both alternatives remain selectable.
    #[test]
    fn popup_omits_current_shape() {
        for (chosen, _) in SHAPES {
            let alternatives: Vec<_> = alternative_shapes(chosen).map(|(icon, _)| icon).collect();
            assert_eq!(alternatives.len(), 2);
            assert!(!alternatives.contains(&chosen));
            for (other, _) in SHAPES {
                assert_eq!(alternatives.contains(&other), other != chosen);
            }
        }
    }
}

#[cfg(test)]
mod stability_popup_navigation_tests {
    use super::*;
    /// A forced tiny viewport may not have room for the approved fixed-size
    /// popup. It must not create clipped rows or cover the bottom controls.
    #[test]
    fn shape_popup_requires_feasible_screen_space() {
        for (w, h, expected) in [
            (16., 600., false),
            (800., 120., false),
            (800., 200., false),
            (800., 400., true),
        ] {
            let ctx = egui::Context::default();
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h));
            let toolbar = Rect::from_min_size(Pos2::new(0., 20.), Vec2::new(w.min(500.), 60.));
            let anchor = Rect::from_min_size(
                Pos2::new((w * 0.25).min(200.), 26.),
                Vec2::new(w.min(48.) * 0.5, 48.),
            );
            let mut picker = ShapePicker::default();
            let mut open = false;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events: vec![egui::Event::PointerMoved(anchor.center())],
                    ..Default::default()
                },
                |ui| {
                    open = picker.occupied_rect(ui, anchor, toolbar).is_some();
                    picker.show(ui, Palette::new(false));
                },
            );
            out.textures_delta.clear();
            assert_eq!(open, expected, "{w}x{h}");
        }
    }

    /// Touch input has no hover between taps. Keep the same popup available
    /// after lifting the first finger, then select an actual alternative row.
    #[test]
    fn touch_tap_keeps_shape_alternatives_available() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let toolbar = Rect::from_min_size(Pos2::new(100., 20.), Vec2::new(500., 60.));
        let anchor = Rect::from_min_size(Pos2::new(200., 26.), Vec2::new(48., 48.));
        let mut picker = ShapePicker::default();
        let colors = Palette::new(false);
        let touch = |pos, phase| {
            let pressed = phase == egui::TouchPhase::Start;
            // Match the native integration: touch plus its primary pointer events.
            let mut events = vec![
                egui::Event::Touch {
                    device_id: egui::TouchDeviceId(1),
                    id: egui::TouchId(1),
                    phase,
                    pos,
                    force: None,
                },
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ];
            if !pressed {
                events.push(egui::Event::PointerGone);
            }
            events
        };
        let mut frame = |events| {
            let mut chosen = None;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    picker.occupied_rect(ui, anchor, toolbar);
                    super::super::button(
                        ui,
                        anchor,
                        picker.chosen,
                        "",
                        shape_name(picker.chosen),
                        (false, true),
                        colors,
                    );
                    chosen = picker.show(ui, colors);
                },
            );
            out.textures_delta.clear();
            (picker.open, chosen, picker.menu)
        };
        frame(vec![]);
        assert!(frame(touch(anchor.center(), egui::TouchPhase::Start)).0);
        let released = frame(touch(anchor.center(), egui::TouchPhase::End));
        assert!(
            released.0,
            "lifting the finger must not dismiss the alternatives"
        );
        assert!(frame(vec![]).0);
        let first_row = released.2.unwrap().min + Vec2::new(PAD + 20., PAD + ROW_HEIGHT * 0.5);
        assert!(frame(touch(first_row, egui::TouchPhase::Start)).0);
        assert_eq!(
            frame(touch(first_row, egui::TouchPhase::End)).1,
            Some(Icon::Triangle)
        );
        assert!(!frame(vec![]).0);
        // Outside taps and canceled touches dismiss rather than leaving a
        // permanently occupied invisible menu region.
        assert!(frame(touch(anchor.center(), egui::TouchPhase::Start)).0);
        assert!(frame(touch(anchor.center(), egui::TouchPhase::End)).0);
        let outside = Pos2::new(600., 300.);
        assert!(!frame(touch(outside, egui::TouchPhase::Start)).0);
        frame(touch(outside, egui::TouchPhase::End));
        assert!(frame(touch(anchor.center(), egui::TouchPhase::Start)).0);
        assert!(!frame(touch(anchor.center(), egui::TouchPhase::Cancel)).0);
    }

    #[test]
    fn diagonal_bridge_remains_open_and_blocks_canvas() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let toolbar = Rect::from_min_size(Pos2::new(100., 20.), Vec2::new(500., 60.));
        let anchor = Rect::from_min_size(Pos2::new(200., 26.), Vec2::new(48., 48.));
        let mut picker = ShapePicker::default();
        let bridge = Pos2::new(280., toolbar.bottom() + 2.);
        for point in [anchor.center(), bridge] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events: vec![egui::Event::PointerMoved(point)],
                    ..Default::default()
                },
                |ui| {
                    let occupied = picker.occupied_rect(ui, anchor, toolbar);
                    assert!(occupied.is_some());
                    if point == bridge {
                        assert!(occupied.unwrap().contains(bridge));
                    }
                },
            );
            out.textures_delta.clear();
        }
    }
}

#[cfg(test)]
mod stability_keyboard_popup_tests {
    use super::*;
    #[test]
    fn focused_slot_opens_and_closes_popup_without_hover() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(800., 600.));
        let toolbar = Rect::from_min_size(Pos2::new(100., 20.), Vec2::new(500., 60.));
        let anchor = Rect::from_min_size(Pos2::new(200., 26.), Vec2::new(48., 48.));
        let mut picker = ShapePicker::default();
        let colors = Palette::new(false);
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let mut frame = |events, request| {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    if request {
                        ui.memory_mut(|m| m.request_focus(ui.scope_id().with("shape-slot")));
                    }
                    picker.occupied_rect(ui, anchor, toolbar);
                    // Register the stable slot as the actual toolbar does.
                    super::super::button(
                        ui,
                        anchor,
                        picker.chosen,
                        "",
                        shape_name(picker.chosen),
                        (false, true),
                        colors,
                    );
                    picker.show(ui, colors);
                },
            );
            output.textures_delta.clear();
            picker.open
        };
        assert!(frame(vec![key(egui::Key::ArrowDown)], true));
        assert!(frame(vec![], false));
        assert!(!frame(vec![key(egui::Key::Escape)], false));
    }
}
