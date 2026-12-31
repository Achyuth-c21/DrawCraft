//! UI-only hover menu for choosing a shape without expanding the existing toolbar.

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
}

impl Default for ShapePicker {
    fn default() -> Self {
        Self {
            // Preserve the original Rectangle toolbar slot when the app starts.
            chosen: Icon::Rectangle,
            // Do not display the menu until the pointer hovers over its button.
            open: false,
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
    /// Compute the visible popup area before canvas events are handled.
    pub(super) fn occupied_rect(
        &mut self,
        ui: &egui::Ui,
        anchor: Rect,
        toolbar: Rect,
    ) -> Option<Rect> {
        let screen = ui.max_rect();
        let width = MENU_WIDTH.min(screen.width());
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
        // The bridge prevents the menu disappearing when the mouse moves from the slot through its padding.
        let bridge = Rect::from_min_max(
            Pos2::new(anchor.left(), anchor.bottom()),
            Pos2::new(anchor.right(), menu.top()),
        );
        let hover = ui.input(|i| i.pointer.hover_pos());
        self.open = hover.is_some_and(|point| {
            anchor.contains(point)
                || (self.open && (menu.contains(point) || bridge.contains(point)))
        });
        // Only a visible popup is an occupied canvas area; a closed menu blocks nothing.
        self.open.then_some(menu)
    }

    /// Show the popup on hover, keep it open across the narrow gap to the popup, and close on selection.
    pub(super) fn show(
        &mut self,
        ui: &mut egui::Ui,
        anchor: Rect,
        toolbar: Rect,
        colors: Palette,
    ) -> Option<Icon> {
        // Reuse the same geometry as the canvas hit test; no invisible objects are drawn.
        let menu = self.occupied_rect(ui, anchor, toolbar)?;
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
                self.open = false;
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
