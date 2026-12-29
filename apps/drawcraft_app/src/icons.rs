//! Render the approved toolbar icons from antialiased coverage masks.
//! SVG sources and mask provenance are in `assets/icons/`.

use super::Icon;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

/// Paint an icon using its source coverage mask, tinted with the current theme color.
pub(super) fn paint_icon(
    p: &egui::Painter,
    center: Pos2,
    icon: Icon,
    ui_scale: f32,
    color: Color32,
) {
    if icon == Icon::Circle {
        // Circle shares the shape picker slot; keep its original circular vector silhouette.
        p.circle_stroke(center, 8.0 * ui_scale, Stroke::new(1.65 * ui_scale, color));
        return;
    }
    // Keep one cached texture per icon and pixel density. Color changes need no new upload.
    let scale = mask_density(p.ctx().pixels_per_point(), ui_scale);
    let id = egui::Id::unique(("drawcraft.toolbar.icon", icon, scale));
    let texture = p
        .ctx()
        .data_mut(|data| data.get_temp::<egui::TextureHandle>(id));
    let texture = texture.unwrap_or_else(|| {
        let size = 32 * scale;
        let mask = coverage(icon, scale);
        let pixels = mask
            .iter()
            .map(|&alpha| Color32::from_white_alpha(alpha))
            .collect();
        let image = egui::ColorImage::new([size, size], pixels);
        let texture = p.ctx().load_texture(
            format!("DrawCraft {icon:?} {scale}x"),
            image,
            egui::TextureOptions::LINEAR,
        );
        p.ctx()
            .data_mut(|data| data.insert_temp(id, texture.clone()));
        texture
    });
    // A 32-point target preserves the original approved icon dimensions and offsets.
    p.image(
        texture.id(),
        Rect::from_center_size(center, Vec2::splat(32.0 * ui_scale)),
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        color,
    );
}

/// Prefer the 2x mask whenever the physical icon exceeds its 32-pixel source size.
/// This avoids upscaling the 1x mask at fractional display scales such as 125% and 150%.
fn mask_density(pixels_per_point: f32, ui_scale: f32) -> usize {
    if pixels_per_point * ui_scale > 1.0 {
        2
    } else {
        1
    }
}

/// Select the matching prefiltered mask for the current screen scale.
fn coverage(icon: Icon, scale: usize) -> &'static [u8] {
    let pair: (&[u8], &[u8]) = match icon {
        // Approved source node 44: Menu icon.
        Icon::Menu => (
            include_bytes!("../../../assets/icons/mask/menu@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/menu@2x.alpha"),
        ),
        // Approved source node 5: Lock icon.
        Icon::Lock => (
            include_bytes!("../../../assets/icons/mask/lock@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/lock@2x.alpha"),
        ),
        // Approved source node 9: hand icon.
        Icon::Hand => (
            include_bytes!("../../../assets/icons/mask/hand@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/hand@2x.alpha"),
        ),
        // Approved source node 12: select icon.
        Icon::Select => (
            include_bytes!("../../../assets/icons/mask/select@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/select@2x.alpha"),
        ),
        // Approved source node 15: rectangle icon.
        Icon::Rectangle => (
            include_bytes!("../../../assets/icons/mask/rectangle@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/rectangle@2x.alpha"),
        ),
        // Approved source node 18: arrow icon.
        Icon::Arrow => (
            include_bytes!("../../../assets/icons/mask/arrow@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/arrow@2x.alpha"),
        ),
        // Approved source node 21: Line icon.
        Icon::Line => (
            include_bytes!("../../../assets/icons/mask/line@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/line@2x.alpha"),
        ),
        // Approved source node 24: pen icon.
        Icon::Pen => (
            include_bytes!("../../../assets/icons/mask/pen@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/pen@2x.alpha"),
        ),
        // Approved source node 27: Text icon.
        Icon::Text => (
            include_bytes!("../../../assets/icons/mask/text@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/text@2x.alpha"),
        ),
        // Approved source node 30: image icon.
        Icon::Image => (
            include_bytes!("../../../assets/icons/mask/image@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/image@2x.alpha"),
        ),
        // Approved source node 34: table icon.
        Icon::Table => (
            include_bytes!("../../../assets/icons/mask/table@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/table@2x.alpha"),
        ),
        // Approved source node 37: eraser icon.
        Icon::Eraser => (
            include_bytes!("../../../assets/icons/mask/eraser@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/eraser@2x.alpha"),
        ),
        // Approved source node 40: Laser icon.
        Icon::Laser => (
            include_bytes!("../../../assets/icons/mask/laser@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/laser@2x.alpha"),
        ),
        // Approved Library Trash option B: rounded bin and balanced lid.
        Icon::Trash => (
            include_bytes!("../../../assets/icons/mask/trash@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/trash@2x.alpha"),
        ),
        // Approved source node 50: Library icon.
        Icon::Library => (
            include_bytes!("../../../assets/icons/mask/library@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/library@2x.alpha"),
        ),
        // Approved source node 52: Export icon.
        Icon::Export => (
            include_bytes!("../../../assets/icons/mask/export@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/export@2x.alpha"),
        ),
        // Approved source node 59: Zoom out icon.
        Icon::Minus => (
            include_bytes!("../../../assets/icons/mask/minus@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/minus@2x.alpha"),
        ),
        // Approved source node 63: Zoom in icon.
        Icon::Plus => (
            include_bytes!("../../../assets/icons/mask/plus@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/plus@2x.alpha"),
        ),
        // Approved source node 66: Undo icon.
        Icon::Undo => (
            include_bytes!("../../../assets/icons/mask/undo@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/undo@2x.alpha"),
        ),
        // Approved source node 68: Redo icon.
        Icon::Redo => (
            include_bytes!("../../../assets/icons/mask/redo@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/redo@2x.alpha"),
        ),
        // Approved source node 56: Grid icon.
        Icon::Grid => (
            include_bytes!("../../../assets/icons/mask/grid@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/grid@2x.alpha"),
        ),
        // Approved source node 54: Moon icon.
        Icon::Moon => (
            include_bytes!("../../../assets/icons/mask/moon@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/moon@2x.alpha"),
        ),
        // Approved source node 1624: Sun icon.
        Icon::Sun => (
            include_bytes!("../../../assets/icons/mask/sun@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/sun@2x.alpha"),
        ),
        // New original geometric triangle artwork matches the approved icon stroke style.
        Icon::Triangle => (
            include_bytes!("../../../assets/icons/mask/triangle@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/triangle@2x.alpha"),
        ),
        // Approved menu design node 2013.
        Icon::NewDrawing => (
            include_bytes!("../../../assets/icons/mask/new-drawing@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/new-drawing@2x.alpha"),
        ),
        // Approved menu design node 2017.
        Icon::OpenDrawing => (
            include_bytes!("../../../assets/icons/mask/open-drawing@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/open-drawing@2x.alpha"),
        ),
        // Approved menu design node 2021.
        Icon::RecentDrawings => (
            include_bytes!("../../../assets/icons/mask/recent-drawings@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/recent-drawings@2x.alpha"),
        ),
        // Approved menu design node 2024.
        Icon::SaveDrawing => (
            include_bytes!("../../../assets/icons/mask/save-drawing@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/save-drawing@2x.alpha"),
        ),
        // Approved menu design node 2033.
        Icon::Collaborate => (
            include_bytes!("../../../assets/icons/mask/collaborate@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/collaborate@2x.alpha"),
        ),
        // Approved menu design node 2037.
        Icon::Settings => (
            include_bytes!("../../../assets/icons/mask/settings@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/settings@2x.alpha"),
        ),
        // The two approved grouping glyphs differ only at the central diagonal gap.
        Icon::Group => (
            include_bytes!("../../../assets/icons/mask/group@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/group@2x.alpha"),
        ),
        Icon::Ungroup => (
            include_bytes!("../../../assets/icons/mask/ungroup@1x.alpha"),
            include_bytes!("../../../assets/icons/mask/ungroup@2x.alpha"),
        ),
        Icon::Circle => (&[], &[]),
    };
    if scale == 2 { pair.1 } else { pair.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The native and compact icon sizes choose suitable masks at fractional DPI.
    #[test]
    fn fractional_dpi_uses_high_resolution_mask() {
        assert_eq!(mask_density(1.0, 1.0), 1);
        assert_eq!(mask_density(1.25, 1.0), 2);
        assert_eq!(mask_density(1.5, 1.0), 2);
        assert_eq!(mask_density(2.0, 1.0), 2);
        assert_eq!(mask_density(1.25, 0.8), 1);
        assert_eq!(mask_density(1.5, 0.8), 2);
    }
}
