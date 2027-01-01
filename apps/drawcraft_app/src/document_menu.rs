//! Hamburger menu from the approved FigCraft document (screen 1912, frame 2011).
use super::{Icon, Palette, document_files::FileAction, paint_icon, panel};
use eframe::egui::{self, Align2, CornerRadius, FontId, Pos2, Rect, Sense, Vec2};

/// Exact layout from the design, retaining the existing title panel's compact scale.
fn menu_rect(title: Rect, scale: f32) -> Rect {
    Rect::from_min_size(
        Pos2::new(title.left(), title.bottom() + 12. * scale),
        Vec2::new(190., 265.) * scale,
    )
}

/// Render the menu in a foreground layer with the original measured rows and icon offsets.
/// Only implemented commands are clickable; deferred features are visibly disabled.
pub(super) fn paint(
    ui: &egui::Ui,
    title: Rect,
    colors: Palette,
    scale: f32,
    open: &mut bool,
) -> Option<FileAction> {
    let rect = menu_rect(title, scale);
    // Dismiss on Escape or an outside press; the hamburger owns its own toggle.
    if ui.input(|i| {
        i.key_pressed(egui::Key::Escape)
            || (i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !rect.contains(p) && !title.contains(p)))
    }) {
        *open = false;
        return None;
    }
    let mut action = None;
    egui::Area::new(ui.scope_id().with("approved-file-menu"))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .movable(false)
        .show(ui.ctx(), |ui| {
            ui.set_min_size(rect.size());
            let rect = Rect::from_min_size(ui.min_rect().min, rect.size());
            panel(ui.painter(), rect, colors, scale);
            // Draw the original 178×36 button rows at their document coordinates.
            for (y, icon, label, command) in [
                (6., Icon::NewDrawing, "New drawing", Some(FileAction::New)),
                (47., Icon::OpenDrawing, "Open", Some(FileAction::Open)),
                (88., Icon::RecentDrawings, "Recent", None),
                (129., Icon::SaveDrawing, "Save", Some(FileAction::Save)),
                (176., Icon::Collaborate, "Collaborate", None),
                (223., Icon::Settings, "Settings", None),
            ] {
                let row = Rect::from_min_size(
                    rect.min + Vec2::new(6., y) * scale,
                    Vec2::new(178., 36.) * scale,
                );
                let enabled = command.is_some();
                let response = ui.interact(
                    row,
                    ui.scope_id().with(label),
                    if enabled {
                        Sense::click()
                    } else {
                        Sense::hover()
                    },
                );
                response
                    .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
                let text = if enabled {
                    colors.text
                } else {
                    colors.disabled
                };
                ui.painter().rect_filled(
                    row,
                    CornerRadius::same((8. * scale).round() as u8),
                    if enabled && response.hovered() {
                        colors.active
                    } else {
                        colors.button
                    },
                );
                // Keep the same palette and menu dimensions; only the
                // keyboard-focused row needs the existing focus border.
                if enabled && response.has_focus() {
                    ui.painter().rect_stroke(
                        row,
                        CornerRadius::same((8. * scale).round() as u8),
                        eframe::egui::Stroke::new(scale, colors.active_border),
                        eframe::egui::StrokeKind::Inside,
                    );
                }
                paint_icon(
                    ui.painter(),
                    row.min + Vec2::new(19., 18.) * scale,
                    icon,
                    scale,
                    text,
                );
                ui.painter().text(
                    row.min + Vec2::new(38., 18.) * scale,
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(14. * scale),
                    text,
                );
                if response.clicked() && enabled {
                    action = command;
                }
            }
            // Exact divider locations between the file, collaboration and settings groups.
            for y in [170., 217.] {
                ui.painter().rect_filled(
                    Rect::from_min_size(
                        rect.min + Vec2::new(6., y) * scale,
                        Vec2::new(178., 1.) * scale,
                    ),
                    0.,
                    colors.border,
                );
            }
        });
    if action.is_some() {
        *open = false;
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Preserve the approved menu gap, dimensions and alignment.
    #[test]
    fn approved_menu_geometry() {
        let title = Rect::from_min_size(Pos2::new(24., 24.), Vec2::new(252., 60.));
        assert_eq!(
            menu_rect(title, 1.),
            Rect::from_min_size(Pos2::new(24., 96.), Vec2::new(190., 265.))
        );
    }
}
