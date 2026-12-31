//! Approved contextual Group/Ungroup button; all document changes run in the engine.
use super::{Icon, Palette, icons::paint_icon, panel, properties};
use eframe::egui::{self, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind};

/// Match the approved FigCraft 124×60 panel, with the shared safe anchor placement.
pub(super) fn bounds(title: Rect, screen: Rect, anchor: Rect) -> Rect {
    properties::floating_bounds(title, screen, anchor, 124., 60.)
}

/// Keep the icon and actual measured label centered as a unit with an eight-point gap.
/// Both action states retain the same outer dimensions so the panel never jumps on toggle.
pub(super) fn paint(ui: &mut egui::Ui, rect: Rect, colors: Palette, grouped: bool) -> bool {
    panel(ui.painter(), rect, colors, 1.);
    let button = rect.shrink(6.);
    let (label, icon) = if grouped {
        ("Ungroup", Icon::Ungroup)
    } else {
        ("Group", Icon::Group)
    };
    let response = ui.interact(
        button,
        ui.scope_id().with("grouping-action"),
        Sense::click(),
    );
    // Group/Ungroup is a real labeled action, with visible keyboard focus.
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    ui.painter().rect(
        button,
        CornerRadius::same(8),
        if response.hovered() {
            colors.active
        } else {
            colors.button
        },
        if response.has_focus() {
            Stroke::new(1., colors.active_border)
        } else {
            Stroke::NONE
        },
        StrokeKind::Inside,
    );
    let font = FontId::proportional(13.);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, colors.text);
    let width = galley.size().x;
    let left = rect.center().x - (26. + 8. + width) * 0.5;
    // The approved mask uses a 26-point glyph inside the same 32-point texture family as the toolbar.
    paint_icon(
        ui.painter(),
        Pos2::new(left + 13., rect.center().y),
        icon,
        1.,
        colors.text,
    );
    ui.painter().galley(
        Pos2::new(left + 34., rect.center().y - galley.size().y * 0.5),
        galley,
        colors.text,
    );
    response.on_hover_text(label).clicked()
}
